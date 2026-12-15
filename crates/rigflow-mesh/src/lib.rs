pub mod cdt;
pub mod contour;
pub mod interior;
pub mod quality;
pub mod types;
pub mod wireframe;

use crate::cdt::constrained_delaunay;
use crate::contour::{extract_contours, simplify_contours};
use crate::interior::generate_interior_points;
use crate::quality::compute_quality;
use crate::wireframe::render_wireframe_overlay;
use image::RgbaImage;
use rigflow_core::{LayerBundle, Tag};
use std::fs;
use std::path::Path;
use thiserror::Error;

pub use types::{
    LayerMesh, LayerMeshEntry, MeshBundle, MeshOptions, MeshQuality, MESH_BUNDLE_VERSION,
};

#[derive(Debug, Error)]
pub enum MeshError {
    #[error("failed to read or write file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to load or save image: {0}")]
    Image(#[from] image::ImageError),
    #[error("failed to parse or serialize JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("layer `{0}` produced an empty contour")]
    EmptyContour(String),
}

/// Generates a 2D constrained Delaunay triangle mesh for a single RGBA layer image.
pub fn generate_layer_mesh(
    rgba: &RgbaImage,
    layer_id: &str,
    tag: Tag,
    options: &MeshOptions,
) -> Result<LayerMesh, MeshError> {
    let w = rgba.width();
    let h = rgba.height();
    let raw_contours = extract_contours(rgba, options.alpha_threshold);
    let contours = simplify_contours(&raw_contours, w, h, options.simplify_tolerance_ratio);

    if contours.loops.is_empty() {
        return Err(MeshError::EmptyContour(layer_id.to_string()));
    }

    let contour_verts: usize = contours.loops.iter().map(|l| l.points.len()).sum();
    let interior = generate_interior_points(&contours, rgba, tag, contour_verts, options);
    let (vertices, indices) = constrained_delaunay(&contours, &interior);

    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let uvs = vertices
        .iter()
        .map(|&[x, y]| [(x / wf).clamp(0.0, 1.0), (y / hf).clamp(0.0, 1.0)])
        .collect();

    let budget = options.budget_for_tag(tag);
    let quality = compute_quality(&vertices, &indices, budget);

    Ok(LayerMesh {
        layer_id: layer_id.to_string(),
        tag,
        width: w,
        height: h,
        vertices,
        uvs,
        indices,
        quality,
    })
}

/// Loads `bundle.json` from `bundle_dir`, generates a mesh for every layer, and writes
/// `meshes.json`, `meshes/<layer_id>.json`, and optional `wireframes/<layer_id>.png` to `out_dir`.
pub fn mesh_bundle(
    bundle_dir: &Path,
    out_dir: &Path,
    options: &MeshOptions,
) -> Result<MeshBundle, MeshError> {
    let bundle_path = bundle_dir.join("bundle.json");
    let raw_bundle = fs::read_to_string(&bundle_path)?;
    let bundle: LayerBundle = serde_json::from_str(&raw_bundle)?;

    let meshes_dir = out_dir.join("meshes");
    fs::create_dir_all(&meshes_dir)?;
    let wireframes_dir = out_dir.join("wireframes");
    if options.write_wireframe {
        fs::create_dir_all(&wireframes_dir)?;
    }

    let mut entries = Vec::with_capacity(bundle.layers.len());
    for layer in &bundle.layers {
        let img_path = bundle_dir.join(&layer.file);
        let rgba = image::open(&img_path)?.to_rgba8();
        let mesh = generate_layer_mesh(&rgba, &layer.id, layer.tag, options)?;

        let mesh_rel = format!("meshes/{}.json", layer.id);
        fs::write(
            out_dir.join(&mesh_rel),
            serde_json::to_string_pretty(&mesh)?,
        )?;

        let wireframe_file = if options.write_wireframe {
            let wf = render_wireframe_overlay(&rgba, &mesh);
            let wf_rel = format!("wireframes/{}.png", layer.id);
            wf.save(out_dir.join(&wf_rel))?;
            Some(wf_rel)
        } else {
            None
        };

        entries.push(LayerMeshEntry {
            layer_id: layer.id.clone(),
            tag: layer.tag,
            mesh_file: mesh_rel,
            wireframe_file,
            quality: mesh.quality,
        });
    }

    let manifest = MeshBundle {
        version: MESH_BUNDLE_VERSION,
        source_bundle: bundle_path.to_string_lossy().into_owned(),
        layers: entries,
    };
    fs::write(
        out_dir.join("meshes.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;

    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn make_circle_image(size: u32, cx: f32, cy: f32, r: f32) -> RgbaImage {
        let mut img = RgbaImage::new(size, size);
        for y in 0..size {
            for x in 0..size {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                if dx * dx + dy * dy <= r * r {
                    img.put_pixel(x, y, Rgba([200, 120, 180, 255]));
                }
            }
        }
        img
    }

    fn make_donut_image(size: u32, cx: f32, cy: f32, r_outer: f32, r_inner: f32) -> RgbaImage {
        let mut img = RgbaImage::new(size, size);
        for y in 0..size {
            for x in 0..size {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d2 = dx * dx + dy * dy;
                if d2 <= r_outer * r_outer && d2 >= r_inner * r_inner {
                    img.put_pixel(x, y, Rgba([100, 180, 240, 255]));
                }
            }
        }
        img
    }

    fn make_l_shape_image(size: u32) -> RgbaImage {
        let mut img = RgbaImage::new(size, size);
        for y in 12..(size - 12) {
            for x in 12..(size - 12) {
                let in_vertical = x < size / 2;
                let in_horizontal = y >= size / 2;
                if in_vertical || in_horizontal {
                    img.put_pixel(x, y, Rgba([220, 200, 90, 255]));
                }
            }
        }
        img
    }

    fn assert_all_triangles_inside_alpha(img: &RgbaImage, mesh: &LayerMesh, threshold: u8) {
        for tri in mesh.indices.chunks_exact(3) {
            let a = mesh.vertices[tri[0] as usize];
            let b = mesh.vertices[tri[1] as usize];
            let c = mesh.vertices[tri[2] as usize];
            let cx = ((a[0] + b[0] + c[0]) / 3.0).clamp(0.0, (img.width() - 1) as f32) as u32;
            let cy = ((a[1] + b[1] + c[1]) / 3.0).clamp(0.0, (img.height() - 1) as f32) as u32;
            assert!(
                img.get_pixel(cx, cy)[3] >= threshold,
                "triangle centroid ({cx}, {cy}) fell outside alpha mask"
            );
        }
    }

    #[test]
    fn test_circle_mesh() {
        let img = make_circle_image(128, 64.0, 64.0, 44.0);
        let opts = MeshOptions::default();
        let mesh = generate_layer_mesh(&img, "circle", Tag::Irides, &opts).unwrap();

        assert!(mesh.quality.triangle_count > 10);
        assert!(mesh.quality.within_budget);
        assert_eq!(mesh.quality.degenerate_count, 0);
        assert_all_triangles_inside_alpha(&img, &mesh, opts.alpha_threshold);
    }

    #[test]
    fn test_donut_mesh_preserves_hole() {
        let img = make_donut_image(128, 64.0, 64.0, 48.0, 20.0);
        let opts = MeshOptions::default();
        let mesh = generate_layer_mesh(&img, "donut", Tag::Eyewear, &opts).unwrap();

        assert!(mesh.quality.triangle_count > 12);
        assert_eq!(mesh.quality.degenerate_count, 0);
        assert_all_triangles_inside_alpha(&img, &mesh, opts.alpha_threshold);

        // Verify no triangle centroid lies in the center hole (64, 64).
        for tri in mesh.indices.chunks_exact(3) {
            let a = mesh.vertices[tri[0] as usize];
            let b = mesh.vertices[tri[1] as usize];
            let c = mesh.vertices[tri[2] as usize];
            let cx = (a[0] + b[0] + c[0]) / 3.0 - 64.0;
            let cy = (a[1] + b[1] + c[1]) / 3.0 - 64.0;
            assert!(
                cx * cx + cy * cy > 15.0 * 15.0,
                "triangle centroid leaked into donut hole"
            );
        }
    }

    #[test]
    fn test_l_shape_concave_mesh() {
        let img = make_l_shape_image(128);
        let opts = MeshOptions::default();
        let mesh = generate_layer_mesh(&img, "l_shape", Tag::Topwear, &opts).unwrap();

        assert!(mesh.quality.triangle_count > 8);
        assert!(mesh.quality.within_budget);
        assert_eq!(mesh.quality.degenerate_count, 0);
        assert_all_triangles_inside_alpha(&img, &mesh, opts.alpha_threshold);

        // Concave upper-right quadrant (x=96, y=32) must not be covered by any triangle.
        for tri in mesh.indices.chunks_exact(3) {
            let a = mesh.vertices[tri[0] as usize];
            let b = mesh.vertices[tri[1] as usize];
            let c = mesh.vertices[tri[2] as usize];
            let cx = (a[0] + b[0] + c[0]) / 3.0;
            let cy = (a[1] + b[1] + c[1]) / 3.0;
            assert!(
                !(cx > 70.0 && cy < 58.0),
                "triangle bridged across L-shape concavity at ({cx}, {cy})"
            );
        }
    }
}
