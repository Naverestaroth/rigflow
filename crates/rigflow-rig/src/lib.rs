pub mod geometry;

use geometry::{detect_geometry, RigGeometry};
use rigflow_core::{
    BindingTarget, KeyformValue, LayerBundle, LayerEntry, NodeKind, Param, ParamBinding, RigIR,
    RigNode, Side, SimplePhysicsConfig, Tag, Transform,
};
use rigflow_export::{build_static_rig, ExportError};
use rigflow_mesh::LayerMesh;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RigError {
    #[error("export structure error: {0}")]
    Export(#[from] ExportError),
}

/// Tunable amplitudes for rule-based auto-rigging.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigConfig {
    pub head_yaw_px: f32,
    pub head_pitch_px: f32,
    pub head_roll_deg: f32,
    pub eye_gaze_scale: f32,
    pub brow_move_px: f32,
    pub mouth_open_px: f32,
    pub breath_scale: f32,
    pub enable_physics: bool,
}

impl Default for RigConfig {
    fn default() -> Self {
        Self {
            head_yaw_px: 28.0,
            head_pitch_px: 20.0,
            head_roll_deg: 12.0,
            eye_gaze_scale: 0.45,
            brow_move_px: 12.0,
            mouth_open_px: 14.0,
            breath_scale: 0.025,
            enable_physics: true,
        }
    }
}

/// Builds a complete animated `RigIR` (v0.1 rule-based MVP) from a `LayerBundle` and `LayerMesh`es.
pub fn auto_rig(
    bundle: &LayerBundle,
    meshes: &[LayerMesh],
    bundle_dir: Option<&Path>,
    config: &RigConfig,
) -> Result<RigIR, RigError> {
    let mut rig = build_static_rig(bundle, meshes, bundle_dir)?;
    let geom = detect_geometry(bundle);

    let layer_map: HashMap<&str, &LayerEntry> =
        bundle.layers.iter().map(|l| (l.id.as_str(), l)).collect();

    let mut uuid_by_name: HashMap<String, u32> = HashMap::new();
    let mut max_uuid = 0u32;
    collect_uuids(&rig.root, &mut uuid_by_name, &mut max_uuid);
    let mut next_uuid = max_uuid + 1;
    let mut alloc_uuid = || {
        let id = next_uuid;
        next_uuid += 1;
        id
    };

    let mut params = Vec::new();

    // 1. Head:: Yaw-Pitch (2D, 3x3 grid) with depth-based parallax.
    params.push(build_head_yaw_pitch(
        alloc_uuid(),
        &rig.root,
        &layer_map,
        &geom,
        config,
    ));

    // 2. Head:: Roll (1D) around neck pivot.
    if let Some(&head_uuid) = uuid_by_name.get("Head") {
        let roll_rad = config.head_roll_deg.to_radians();
        params.push(make_1d_param(
            alloc_uuid(),
            "Head:: Roll",
            [-1.0, 1.0],
            0.0,
            vec![ParamBinding {
                node_uuid: head_uuid,
                target: BindingTarget::TransformRZ,
                values: vec![
                    Some(KeyformValue::Scalar(-roll_rad)),
                    Some(KeyformValue::Scalar(0.0)),
                    Some(KeyformValue::Scalar(roll_rad)),
                ],
                is_set: vec![true, true, true],
            }],
        ));
    }

    // 3. Eye:: Left/Right:: Blink (1D [0..1])
    for side in [Side::L, Side::R] {
        let label = if side == Side::L { "Left" } else { "Right" };
        let mut bindings = Vec::new();
        for layer in &bundle.layers {
            if layer.side == Some(side)
                && matches!(layer.tag, Tag::Eyewhite | Tag::Irides | Tag::Eyelash)
            {
                if let Some(&uuid) = uuid_by_name.get(&layer.id) {
                    let target_sy = if layer.tag == Tag::Eyelash { 0.35 } else { 0.05 };
                    bindings.push(ParamBinding {
                        node_uuid: uuid,
                        target: BindingTarget::TransformSY,
                        values: vec![
                            Some(KeyformValue::Scalar(1.0)),
                            Some(KeyformValue::Scalar(target_sy)),
                        ],
                        is_set: vec![true, true],
                    });
                }
            }
        }
        if !bindings.is_empty() {
            params.push(Param {
                uuid: alloc_uuid(),
                name: format!("Eye:: {label}:: Blink"),
                is_vec2: false,
                min: [0.0, 0.0],
                max: [1.0, 0.0],
                defaults: [0.0, 0.0],
                axis_points: [vec![0.0, 1.0], vec![0.0]],
                bindings,
            });
        }
    }

    // 4. Eye:: Gaze (2D [-1..1]^2)
    let mut gaze_bindings = Vec::new();
    for layer in &bundle.layers {
        if layer.tag == Tag::Irides {
            if let Some(&uuid) = uuid_by_name.get(&layer.id) {
                let eye_geom = match layer.side {
                    Some(Side::R) => geom.eye_r.as_ref(),
                    _ => geom.eye_l.as_ref(),
                };
                let (rx, ry) = eye_geom
                    .map(|e| (e.radius[0] * config.eye_gaze_scale, e.radius[1] * config.eye_gaze_scale))
                    .unwrap_or((8.0, 6.0));
                gaze_bindings.push(make_2d_translate_binding(uuid, BindingTarget::TransformTX, rx, 0.0));
                gaze_bindings.push(make_2d_translate_binding(uuid, BindingTarget::TransformTY, 0.0, ry));
            }
        }
    }
    if !gaze_bindings.is_empty() {
        params.push(Param {
            uuid: alloc_uuid(),
            name: "Eye:: Gaze".to_string(),
            is_vec2: true,
            min: [-1.0, -1.0],
            max: [1.0, 1.0],
            defaults: [0.0, 0.0],
            axis_points: [vec![-1.0, 0.0, 1.0], vec![-1.0, 0.0, 1.0]],
            bindings: gaze_bindings,
        });
    }

    // 5. Brow:: Left/Right:: Y (1D [-1..1])
    for side in [Side::L, Side::R] {
        let label = if side == Side::L { "Left" } else { "Right" };
        let mut bindings = Vec::new();
        for layer in &bundle.layers {
            if layer.tag == Tag::Eyebrow && layer.side == Some(side) {
                if let Some(&uuid) = uuid_by_name.get(&layer.id) {
                    bindings.push(ParamBinding {
                        node_uuid: uuid,
                        target: BindingTarget::TransformTY,
                        values: vec![
                            Some(KeyformValue::Scalar(config.brow_move_px)),
                            Some(KeyformValue::Scalar(0.0)),
                            Some(KeyformValue::Scalar(-config.brow_move_px)),
                        ],
                        is_set: vec![true, true, true],
                    });
                }
            }
        }
        if !bindings.is_empty() {
            params.push(make_1d_param(
                alloc_uuid(),
                &format!("Brow:: {label}:: Y"),
                [-1.0, 1.0],
                0.0,
                bindings,
            ));
        }
    }

    // 6. Mouth:: Open (1D [0..1]) & Mouth:: Form (1D [-1..1])
    let mut mouth_open_bindings = Vec::new();
    let mut mouth_form_bindings = Vec::new();
    for layer in &bundle.layers {
        if layer.tag == Tag::Mouth {
            if let Some(&uuid) = uuid_by_name.get(&layer.id) {
                mouth_open_bindings.push(ParamBinding {
                    node_uuid: uuid,
                    target: BindingTarget::TransformSY,
                    values: vec![
                        Some(KeyformValue::Scalar(1.0)),
                        Some(KeyformValue::Scalar(1.45)),
                    ],
                    is_set: vec![true, true],
                });
                mouth_form_bindings.push(ParamBinding {
                    node_uuid: uuid,
                    target: BindingTarget::TransformSX,
                    values: vec![
                        Some(KeyformValue::Scalar(0.88)),
                        Some(KeyformValue::Scalar(1.0)),
                        Some(KeyformValue::Scalar(1.12)),
                    ],
                    is_set: vec![true, true, true],
                });
            }
        }
    }
    if !mouth_open_bindings.is_empty() {
        params.push(Param {
            uuid: alloc_uuid(),
            name: "Mouth:: Open".to_string(),
            is_vec2: false,
            min: [0.0, 0.0],
            max: [1.0, 0.0],
            defaults: [0.0, 0.0],
            axis_points: [vec![0.0, 1.0], vec![0.0]],
            bindings: mouth_open_bindings,
        });
        params.push(make_1d_param(
            alloc_uuid(),
            "Mouth:: Form",
            [-1.0, 1.0],
            0.0,
            mouth_form_bindings,
        ));
    }

    // 7. Body:: Breath (1D [0..1]) & Body:: Roll (1D [-1..1])
    if let Some(&body_uuid) = uuid_by_name.get("Body") {
        params.push(Param {
            uuid: alloc_uuid(),
            name: "Body:: Breath".to_string(),
            is_vec2: false,
            min: [0.0, 0.0],
            max: [1.0, 0.0],
            defaults: [0.0, 0.0],
            axis_points: [vec![0.0, 1.0], vec![0.0]],
            bindings: vec![
                ParamBinding {
                    node_uuid: body_uuid,
                    target: BindingTarget::TransformSY,
                    values: vec![
                        Some(KeyformValue::Scalar(1.0)),
                        Some(KeyformValue::Scalar(1.0 + config.breath_scale)),
                    ],
                    is_set: vec![true, true],
                },
                ParamBinding {
                    node_uuid: body_uuid,
                    target: BindingTarget::TransformTY,
                    values: vec![
                        Some(KeyformValue::Scalar(0.0)),
                        Some(KeyformValue::Scalar(-4.0)),
                    ],
                    is_set: vec![true, true],
                },
            ],
        });
    }

    // 8. Hair / Tail / Wings SimplePhysics
    if config.enable_physics {
        let hair_param_uuid = alloc_uuid();
        let mut hair_bindings = Vec::new();
        for layer in &bundle.layers {
            if matches!(
                layer.tag,
                Tag::FrontHair | Tag::BackHair | Tag::Tail | Tag::Wings
            ) {
                if let Some(&uuid) = uuid_by_name.get(&layer.id) {
                    hair_bindings.push(ParamBinding {
                        node_uuid: uuid,
                        target: BindingTarget::TransformRZ,
                        values: vec![
                            Some(KeyformValue::Scalar(-0.08)),
                            Some(KeyformValue::Scalar(0.0)),
                            Some(KeyformValue::Scalar(0.08)),
                        ],
                        is_set: vec![true, true, true],
                    });
                }
            }
        }
        if !hair_bindings.is_empty() {
            params.push(make_1d_param(
                hair_param_uuid,
                "Physics:: Hair",
                [-1.0, 1.0],
                0.0,
                hair_bindings,
            ));

            let phys_node = RigNode {
                uuid: alloc_uuid(),
                name: "HairPhysics".to_string(),
                enabled: true,
                transform: Transform::default(),
                zsort: 0.0,
                kind: NodeKind::SimplePhysics {
                    config: SimplePhysicsConfig {
                        param_uuid: hair_param_uuid,
                        model_type: "Pendulum".to_string(),
                        map_mode: "AngleLength".to_string(),
                        gravity: 1.0,
                        length: 120.0,
                        frequency: 1.2,
                        angle_damping: 0.5,
                        length_damping: 0.5,
                        output_scale: [1.0, 1.0],
                        local_only: false,
                    },
                },
                children: Vec::new(),
            };
            attach_to_node(&mut rig.root, "Head", phys_node);
        }
    }

    rig.params = params;
    Ok(rig)
}

fn build_head_yaw_pitch(
    param_uuid: u32,
    root: &RigNode,
    layer_map: &HashMap<&str, &LayerEntry>,
    _geom: &RigGeometry,
    config: &RigConfig,
) -> Param {
    let mut bindings = Vec::new();
    let mut head_parts = Vec::new();
    if let Some(head) = find_node(root, "Head") {
        collect_part_nodes(head, &mut head_parts);
    }

    for (uuid, name) in head_parts {
        let parallax = layer_map
            .get(name.as_str())
            .map(|l| tag_parallax(l.tag, l.depth_mean))
            .unwrap_or(1.0);
        let dx = config.head_yaw_px * parallax;
        let dy = config.head_pitch_px * parallax;
        bindings.push(make_2d_translate_binding(uuid, BindingTarget::TransformTX, dx, 0.0));
        bindings.push(make_2d_translate_binding(uuid, BindingTarget::TransformTY, 0.0, dy));
    }

    Param {
        uuid: param_uuid,
        name: "Head:: Yaw-Pitch".to_string(),
        is_vec2: true,
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        defaults: [0.0, 0.0],
        axis_points: [vec![-1.0, 0.0, 1.0], vec![-1.0, 0.0, 1.0]],
        bindings,
    }
}

fn tag_parallax(tag: Tag, depth_mean: Option<f32>) -> f32 {
    if let Some(d) = depth_mean {
        return (1.0 - d * 1.4).clamp(-0.6, 1.5);
    }
    match tag {
        Tag::BackHair => -0.45,
        Tag::Ears | Tag::Earwear => -0.25,
        Tag::Face => 0.4,
        Tag::Eyewhite | Tag::Irides | Tag::Eyelash | Tag::Eyebrow => 0.75,
        Tag::Nose => 1.0,
        Tag::Mouth => 0.85,
        Tag::FrontHair | Tag::Headwear | Tag::Eyewear => 1.25,
        _ => 0.5,
    }
}

fn make_1d_param(
    uuid: u32,
    name: &str,
    range: [f32; 2],
    default: f32,
    bindings: Vec<ParamBinding>,
) -> Param {
    Param {
        uuid,
        name: name.to_string(),
        is_vec2: false,
        min: [range[0], 0.0],
        max: [range[1], 0.0],
        defaults: [default, 0.0],
        axis_points: [vec![range[0], default, range[1]], vec![0.0]],
        bindings,
    }
}

fn make_2d_translate_binding(
    node_uuid: u32,
    target: BindingTarget,
    amp_x: f32,
    amp_y: f32,
) -> ParamBinding {
    let mut values = Vec::with_capacity(9);
    let mut is_set = Vec::with_capacity(9);
    for &y in &[-1.0f32, 0.0, 1.0] {
        for &x in &[-1.0f32, 0.0, 1.0] {
            let v = if target == BindingTarget::TransformTX {
                x * amp_x
            } else {
                y * amp_y
            };
            values.push(Some(KeyformValue::Scalar(v)));
            is_set.push(true);
        }
    }
    ParamBinding {
        node_uuid,
        target,
        values,
        is_set,
    }
}

fn collect_uuids(node: &RigNode, map: &mut HashMap<String, u32>, max_uuid: &mut u32) {
    *max_uuid = (*max_uuid).max(node.uuid);
    map.insert(node.name.clone(), node.uuid);
    for ch in &node.children {
        collect_uuids(ch, map, max_uuid);
    }
}

fn find_node<'a>(node: &'a RigNode, name: &str) -> Option<&'a RigNode> {
    if node.name == name {
        return Some(node);
    }
    for ch in &node.children {
        if let Some(found) = find_node(ch, name) {
            return Some(found);
        }
    }
    None
}

fn collect_part_nodes(node: &RigNode, out: &mut Vec<(u32, String)>) {
    if matches!(node.kind, NodeKind::Part { .. }) {
        out.push((node.uuid, node.name.clone()));
    }
    for ch in &node.children {
        collect_part_nodes(ch, out);
    }
}

fn attach_to_node(node: &mut RigNode, target_name: &str, child: RigNode) -> bool {
    if node.name == target_name {
        node.children.push(child);
        return true;
    }
    for ch in &mut node.children {
        if attach_to_node(ch, target_name, child.clone()) {
            return true;
        }
    }
    false
}
