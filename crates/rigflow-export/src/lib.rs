pub mod inp;
pub mod payload;

use inp::write_inp;
use payload::to_inochi_payload;
use rigflow_core::{
    LayerBundle, LayerEntry, MaskBinding, MaskMode, MeshData, NodeKind, PuppetMeta, RigIR,
    RigNode, Side, Tag, Transform,
};
use rigflow_mesh::LayerMesh;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use thiserror::Error;

pub use inp::{parse_inp_summary, InpSummary};

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("missing mesh for layer `{0}`")]
    MissingMesh(String),
    #[error("invalid .inp/.inx container: {0}")]
    InvalidInp(String),
}

/// Builds a static `RigIR` hierarchy from a `LayerBundle` and its generated `LayerMesh`es.
pub fn build_static_rig(
    bundle: &LayerBundle,
    meshes: &[LayerMesh],
    bundle_dir: Option<&Path>,
) -> Result<RigIR, ExportError> {
    let mesh_map: HashMap<&str, &LayerMesh> =
        meshes.iter().map(|m| (m.layer_id.as_str(), m)).collect();

    let mut next_uuid = 1u32;
    let mut alloc_uuid = || {
        let id = next_uuid;
        next_uuid += 1;
        id
    };

    let canvas_w = bundle.source.size[0] as f32;
    let canvas_h = bundle.source.size[1] as f32;
    let center_x = canvas_w * 0.5;
    let center_y = canvas_h * 0.5;

    let mut textures = Vec::with_capacity(bundle.layers.len());
    let mut eyewhite_uuids: HashMap<Option<Side>, u32> = HashMap::new();

    // First pass: assign UUIDs to eyewhite layers so irides can reference them as masks.
    let mut layer_uuids: Vec<u32> = Vec::with_capacity(bundle.layers.len());
    for layer in &bundle.layers {
        let uuid = alloc_uuid();
        if layer.tag == Tag::Eyewhite {
            eyewhite_uuids.insert(layer.side, uuid);
        }
        layer_uuids.push(uuid);
    }

    let mut body_children = Vec::new();
    let mut neck_children = Vec::new();
    let mut hair_back_children = Vec::new();
    let mut face_children = Vec::new();
    let mut eye_l_children = Vec::new();
    let mut eye_r_children = Vec::new();
    let mut brow_l_children = Vec::new();
    let mut brow_r_children = Vec::new();
    let mut mouth_children = Vec::new();
    let mut hair_front_children = Vec::new();
    let mut head_misc_children = Vec::new();

    let total_layers = bundle.layers.len().max(1) as f32;

    for (idx, layer) in bundle.layers.iter().enumerate() {
        let mesh = mesh_map
            .get(layer.id.as_str())
            .ok_or_else(|| ExportError::MissingMesh(layer.id.clone()))?;

        let tex_id = textures.len();
        let tex_path = match bundle_dir {
            Some(dir) => dir.join(&layer.file).to_string_lossy().into_owned(),
            None => layer.file.clone(),
        };
        textures.push(tex_path);

        let part_node = build_part_node(
            layer_uuids[idx],
            layer,
            mesh,
            tex_id,
            center_x,
            center_y,
            total_layers,
            &eyewhite_uuids,
        );

        match layer.tag {
            Tag::BackHair => hair_back_children.push(part_node),
            Tag::FrontHair => hair_front_children.push(part_node),
            Tag::Face | Tag::Nose => face_children.push(part_node),
            Tag::Eyewhite | Tag::Irides | Tag::Eyelash => match layer.side {
                Some(Side::R) => eye_r_children.push(part_node),
                _ => eye_l_children.push(part_node),
            },
            Tag::Eyebrow => match layer.side {
                Some(Side::R) => brow_r_children.push(part_node),
                _ => brow_l_children.push(part_node),
            },
            Tag::Mouth => mouth_children.push(part_node),
            Tag::Ears | Tag::Earwear | Tag::Headwear | Tag::Eyewear => {
                head_misc_children.push(part_node)
            }
            Tag::Neck | Tag::Neckwear => neck_children.push(part_node),
            _ => body_children.push(part_node),
        }
    }

    let make_group = |uuid: u32, name: &str, children: Vec<RigNode>| RigNode {
        uuid,
        name: name.to_string(),
        enabled: true,
        transform: Transform::default(),
        zsort: 0.0,
        kind: NodeKind::Node,
        children,
    };

    let mut head_children = Vec::new();
    head_children.push(make_group(alloc_uuid(), "HairBack", hair_back_children));
    head_children.push(make_group(alloc_uuid(), "Face", face_children));
    head_children.push(make_group(alloc_uuid(), "Eye_L", eye_l_children));
    head_children.push(make_group(alloc_uuid(), "Eye_R", eye_r_children));
    head_children.push(make_group(alloc_uuid(), "Brow_L", brow_l_children));
    head_children.push(make_group(alloc_uuid(), "Brow_R", brow_r_children));
    head_children.push(make_group(alloc_uuid(), "Mouth", mouth_children));
    head_children.extend(head_misc_children);
    head_children.push(make_group(alloc_uuid(), "HairFront", hair_front_children));

    let head_node = make_group(alloc_uuid(), "Head", head_children);
    neck_children.push(head_node);
    let neck_node = make_group(alloc_uuid(), "Neck", neck_children);
    body_children.push(neck_node);
    let body_node = make_group(alloc_uuid(), "Body", body_children);

    let root = RigNode {
        uuid: 0,
        name: "Root".to_string(),
        enabled: true,
        transform: Transform::default(),
        zsort: 0.0,
        kind: NodeKind::Node,
        children: vec![body_node],
    };

    Ok(RigIR {
        meta: PuppetMeta {
            name: bundle
                .source
                .file
                .trim_end_matches(".psd")
                .trim_end_matches(".png")
                .to_string(),
            version: "1.0.0".to_string(),
            author: "Rigflow".to_string(),
            canvas_size: bundle.source.size,
        },
        root,
        params: Vec::new(),
        textures,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_part_node(
    uuid: u32,
    layer: &LayerEntry,
    mesh: &LayerMesh,
    tex_id: usize,
    center_x: f32,
    center_y: f32,
    total_layers: f32,
    eyewhite_uuids: &HashMap<Option<Side>, u32>,
) -> RigNode {
    // Convert layer-local coordinates to puppet canvas-centered coordinates.
    let bx = layer.bbox[0] as f32;
    let by = layer.bbox[1] as f32;
    let lw = (layer.bbox[2] - layer.bbox[0]) as f32;
    let lh = (layer.bbox[3] - layer.bbox[1]) as f32;
    let local_cx = bx + lw * 0.5 - center_x;
    let local_cy = by + lh * 0.5 - center_y;

    let verts: Vec<[f32; 2]> = mesh
        .vertices
        .iter()
        .map(|&[vx, vy]| [vx - lw * 0.5, vy - lh * 0.5])
        .collect();
    let indices: Vec<u16> = mesh.indices.iter().map(|&i| i as u16).collect();

    // Inochi2D zsort: smaller/more negative = further in front.
    let zsort = -(layer.draw_order as f32 / total_layers);

    let mut masks = Vec::new();
    if layer.tag == Tag::Irides {
        if let Some(&mask_uuid) = eyewhite_uuids
            .get(&layer.side)
            .or_else(|| eyewhite_uuids.get(&None))
        {
            masks.push(MaskBinding {
                source_uuid: mask_uuid,
                mode: MaskMode::Mask,
            });
        }
    }

    RigNode {
        uuid,
        name: layer.id.clone(),
        enabled: true,
        transform: Transform {
            translation: [local_cx, local_cy, 0.0],
            ..Transform::default()
        },
        zsort,
        kind: NodeKind::Part {
            texture_id: tex_id,
            texture_file: Some(layer.file.clone()),
            mesh: MeshData {
                verts,
                uvs: mesh.uvs.clone(),
                indices,
                origin: [0.0, 0.0],
            },
            opacity: 1.0,
            zsort,
            masks,
        },
        children: Vec::new(),
    }
}

/// Exports a `RigIR` to an `.inx` / `.inp` file (and optionally writes unpacked `payload.json` + `textures/`).
pub fn export_rig_to_inx(
    rig: &RigIR,
    out_inx: &Path,
    dump_dir: Option<&Path>,
) -> Result<(), ExportError> {
    let payload_val = to_inochi_payload(rig);
    let payload_bytes = serde_json::to_vec_pretty(&payload_val)?;

    let mut tex_blobs = Vec::with_capacity(rig.textures.len());
    for tex_path in &rig.textures {
        tex_blobs.push(fs::read(tex_path)?);
    }

    if let Some(dir) = dump_dir {
        let tex_dir = dir.join("textures");
        fs::create_dir_all(&tex_dir)?;
        fs::write(dir.join("payload.json"), &payload_bytes)?;
        for (i, blob) in tex_blobs.iter().enumerate() {
            fs::write(tex_dir.join(format!("{i:03}.png")), blob)?;
        }
    }

    if let Some(parent) = out_inx.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let file = File::create(out_inx)?;
    let mut writer = BufWriter::new(file);
    write_inp(&mut writer, &payload_bytes, &tex_blobs)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use rigflow_core::BundleSource;
    use rigflow_mesh::{generate_layer_mesh, MeshOptions};
    use std::io::Cursor;

    #[test]
    fn test_static_rig_export_round_trip() {
        let mut face_img = RgbaImage::new(64, 64);
        for y in 8..56 {
            for x in 8..56 {
                face_img.put_pixel(x, y, Rgba([255, 220, 200, 255]));
            }
        }
        let mut eye_img = RgbaImage::new(16, 16);
        for y in 2..14 {
            for x in 2..14 {
                eye_img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let mut iris_img = RgbaImage::new(10, 10);
        for y in 1..9 {
            for x in 1..9 {
                iris_img.put_pixel(x, y, Rgba([60, 120, 220, 255]));
            }
        }

        let opts = MeshOptions::default();
        let m_face = generate_layer_mesh(&face_img, "face", Tag::Face, &opts).unwrap();
        let m_eye = generate_layer_mesh(&eye_img, "eyewhite_L", Tag::Eyewhite, &opts).unwrap();
        let m_iris = generate_layer_mesh(&iris_img, "irides_L", Tag::Irides, &opts).unwrap();

        let bundle = LayerBundle {
            version: 1,
            source: BundleSource {
                kind: "see-through-v3".to_string(),
                file: "test.psd".to_string(),
                size: [128, 128],
            },
            head_box: Some([16, 16, 112, 112]),
            layers: vec![
                LayerEntry {
                    id: "face".to_string(),
                    original_name: "face".to_string(),
                    tag: Tag::Face,
                    side: None,
                    file: "layers/00_face.png".to_string(),
                    bbox: [32, 32, 96, 96],
                    draw_order: 0,
                    depth_mean: None,
                    visible_area: 2304,
                },
                LayerEntry {
                    id: "eyewhite_L".to_string(),
                    original_name: "eyewhite".to_string(),
                    tag: Tag::Eyewhite,
                    side: Some(Side::L),
                    file: "layers/01_eyewhite_L.png".to_string(),
                    bbox: [40, 48, 56, 64],
                    draw_order: 1,
                    depth_mean: None,
                    visible_area: 144,
                },
                LayerEntry {
                    id: "irides_L".to_string(),
                    original_name: "irides".to_string(),
                    tag: Tag::Irides,
                    side: Some(Side::L),
                    file: "layers/02_irides_L.png".to_string(),
                    bbox: [43, 51, 53, 61],
                    draw_order: 2,
                    depth_mean: None,
                    visible_area: 64,
                },
            ],
        };

        let rig = build_static_rig(&bundle, &[m_face, m_eye, m_iris], None).unwrap();
        let payload_bytes = serde_json::to_vec(&to_inochi_payload(&rig)).unwrap();
        let dummy_pngs = vec![vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9]];

        let mut buf = Vec::new();
        write_inp(&mut buf, &payload_bytes, &dummy_pngs).unwrap();

        let summary = parse_inp_summary(&mut Cursor::new(&buf)).unwrap();
        assert_eq!(summary.puppet_name, "test");
        assert_eq!(summary.node_count, rig.node_count());
        assert_eq!(summary.part_count, 3);
        assert_eq!(summary.texture_count, 3);
    }
}
