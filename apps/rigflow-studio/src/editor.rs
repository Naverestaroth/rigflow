use rigflow_core::{KeyformValue, RigIR};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Manual correction overrides applied in Rigflow Studio (Fase 8).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EditorOverrides {
    /// Multiplier per parameter name (e.g. `{"Head:: Yaw-Pitch": 0.8}`).
    #[serde(default)]
    pub param_amplitudes: HashMap<String, f32>,
    /// Nodes disabled by the user in the studio.
    #[serde(default)]
    pub disabled_nodes: Vec<String>,
}

impl EditorOverrides {
    pub fn apply_to_rig(&self, rig: &mut RigIR) {
        for param in &mut rig.params {
            if let Some(&scale) = self.param_amplitudes.get(&param.name) {
                for binding in &mut param.bindings {
                    for val in binding.values.iter_mut().flatten() {
                        match val {
                            KeyformValue::Scalar(s) => *s *= scale,
                            KeyformValue::Deform(pts) => {
                                for p in pts.iter_mut() {
                                    p[0] *= scale;
                                    p[1] *= scale;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
