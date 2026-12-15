use rigflow_core::{KeyformValue, MaskMode, NodeKind, Param, RigIR, RigNode};
use serde_json::{json, Value};

/// Converts a `RigIR` into the Inochi2D `payload.json` JSON structure.
pub fn to_inochi_payload(rig: &RigIR) -> Value {
    let nodes = node_to_json(&rig.root);
    let params: Vec<Value> = rig.params.iter().map(param_to_json).collect();

    json!({
        "meta": {
            "name": rig.meta.name,
            "version": rig.meta.version,
            "rigger": "Rigflow",
            "artist": rig.meta.author,
            "rights": null,
            "copyright": null,
            "licenseURL": null,
            "contact": null,
            "reference": null,
            "thumbnailId": 4294967295u32,
            "preservePixels": false
        },
        "physics": {
            "pixelsPerMeter": 1000.0,
            "gravity": 9.8
        },
        "nodes": nodes,
        "param": params,
        "automation": []
    })
}

fn node_to_json(node: &RigNode) -> Value {
    let mut obj = json!({
        "uuid": node.uuid,
        "name": node.name,
        "enabled": node.enabled,
        "zsort": node.zsort,
        "transform": {
            "trans": node.transform.translation,
            "rot": node.transform.rotation,
            "scale": node.transform.scale,
            "lockToRoot": false
        },
        "lockToRoot": false,
        "children": node.children.iter().map(node_to_json).collect::<Vec<_>>()
    });

    let map = obj.as_object_mut().expect("object");
    match &node.kind {
        NodeKind::Node => {
            map.insert("type".to_string(), json!("Node"));
        }
        NodeKind::Composite { opacity, zsort } => {
            map.insert("type".to_string(), json!("Composite"));
            map.insert("opacity".to_string(), json!(opacity));
            map.insert("zsort".to_string(), json!(zsort));
            map.insert("blend_mode".to_string(), json!("Normal"));
            map.insert("tint".to_string(), json!([1.0, 1.0, 1.0]));
            map.insert("screenTint".to_string(), json!([0.0, 0.0, 0.0]));
            map.insert("mask_threshold".to_string(), json!(0.5));
            map.insert("propagate_meshgroup".to_string(), json!(false));
        }
        NodeKind::Part {
            texture_id,
            mesh,
            opacity,
            zsort,
            masks,
            ..
        } => {
            map.insert("type".to_string(), json!("Part"));
            map.insert("textures".to_string(), json!([texture_id, 4294967295u32, 4294967295u32]));
            map.insert("opacity".to_string(), json!(opacity));
            map.insert("zsort".to_string(), json!(zsort));
            map.insert("blend_mode".to_string(), json!("Normal"));
            map.insert("tint".to_string(), json!([1.0, 1.0, 1.0]));
            map.insert("screenTint".to_string(), json!([0.0, 0.0, 0.0]));
            map.insert("mask_threshold".to_string(), json!(0.5));
            map.insert(
                "mesh".to_string(),
                json!({
                    "verts": mesh.verts.iter().flatten().copied().collect::<Vec<f32>>(),
                    "uvs": mesh.uvs.iter().flatten().copied().collect::<Vec<f32>>(),
                    "indices": mesh.indices,
                    "origin": mesh.origin
                }),
            );
            if !masks.is_empty() {
                let masks_json: Vec<Value> = masks
                    .iter()
                    .map(|m| {
                        json!({
                            "source": m.source_uuid,
                            "mode": match m.mode {
                                MaskMode::Mask => "Mask",
                                MaskMode::Dodge => "DodgeMask",
                            }
                        })
                    })
                    .collect();
                map.insert("masks".to_string(), json!(masks_json));
                map.insert("mask_threshold".to_string(), json!(0.5));
            }
        }
        NodeKind::SimplePhysics { config } => {
            map.insert("type".to_string(), json!("SimplePhysics"));
            map.insert("param".to_string(), json!(config.param_uuid));
            map.insert("model_type".to_string(), json!(config.model_type));
            map.insert("map_mode".to_string(), json!(config.map_mode));
            map.insert("gravity".to_string(), json!(config.gravity));
            map.insert("length".to_string(), json!(config.length));
            map.insert("frequency".to_string(), json!(config.frequency));
            map.insert("angle_damping".to_string(), json!(config.angle_damping));
            map.insert("length_damping".to_string(), json!(config.length_damping));
            map.insert("output_scale".to_string(), json!(config.output_scale));
            map.insert("local_only".to_string(), json!(config.local_only));
        }
    }

    obj
}

fn param_to_json(param: &Param) -> Value {
    let bindings: Vec<Value> = param
        .bindings
        .iter()
        .map(|b| {
            let values: Vec<Value> = b
                .values
                .iter()
                .map(|v| match v {
                    Some(KeyformValue::Scalar(s)) => json!(s),
                    Some(KeyformValue::Deform(pts)) => json!(pts),
                    None => json!(null),
                })
                .collect();
            json!({
                "node": b.node_uuid,
                "param_name": b.target.as_inochi_str(),
                "values": values,
                "isSet": b.is_set,
                "interpolate_mode": "Linear"
            })
        })
        .collect();

    json!({
        "uuid": param.uuid,
        "name": param.name,
        "is_vec2": param.is_vec2,
        "min": param.min,
        "max": param.max,
        "defaults": param.defaults,
        "axis_points": param.axis_points,
        "bindings": bindings
    })
}
