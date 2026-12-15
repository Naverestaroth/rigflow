use serde::{Deserialize, Serialize};

/// 2D/3D transform attached to a `RigNode`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub translation: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 2],
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            translation: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0],
        }
    }
}

/// Masking mode for Inochi2D `Part` nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskMode {
    Mask,
    Dodge,
}

/// Reference to a masking source `Part` node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaskBinding {
    pub source_uuid: u32,
    pub mode: MaskMode,
}

/// Triangle mesh geometry in Inochi2D puppet coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshData {
    /// Vertex positions `[x, y]` relative to the node's local origin.
    pub verts: Vec<[f32; 2]>,
    /// Normalized texture coordinates `[u, v]` in `[0.0..1.0]`.
    pub uvs: Vec<[f32; 2]>,
    /// Triangle indices (length is a multiple of 3).
    pub indices: Vec<u16>,
    /// Mesh origin offset `[x, y]`.
    pub origin: [f32; 2],
}

/// Pendulum physics parameters for `SimplePhysics` nodes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimplePhysicsConfig {
    pub param_uuid: u32,
    pub model_type: String,
    pub map_mode: String,
    pub gravity: f32,
    pub length: f32,
    pub frequency: f32,
    pub angle_damping: f32,
    pub length_damping: f32,
    pub output_scale: [f32; 2],
    pub local_only: bool,
}

/// Kind-specific payload of a `RigNode`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NodeKind {
    Node,
    Composite {
        opacity: f32,
        zsort: f32,
    },
    Part {
        texture_id: usize,
        /// Optional path to source PNG texture (used when exporting from a bundle).
        #[serde(skip_serializing_if = "Option::is_none")]
        texture_file: Option<String>,
        mesh: MeshData,
        opacity: f32,
        zsort: f32,
        #[serde(default)]
        masks: Vec<MaskBinding>,
    },
    SimplePhysics {
        config: SimplePhysicsConfig,
    },
}

/// A single node in the `RigIR` hierarchy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigNode {
    pub uuid: u32,
    pub name: String,
    pub enabled: bool,
    pub transform: Transform,
    pub zsort: f32,
    #[serde(flatten)]
    pub kind: NodeKind,
    #[serde(default)]
    pub children: Vec<RigNode>,
}

/// Target property driven by a `ParamBinding`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BindingTarget {
    Deform,
    TransformTX,
    TransformTY,
    TransformTZ,
    TransformRX,
    TransformRY,
    TransformRZ,
    TransformSX,
    TransformSY,
    Opacity,
}

impl BindingTarget {
    pub fn as_inochi_str(&self) -> &'static str {
        match self {
            BindingTarget::Deform => "deform",
            BindingTarget::TransformTX => "transform.t.x",
            BindingTarget::TransformTY => "transform.t.y",
            BindingTarget::TransformTZ => "transform.t.z",
            BindingTarget::TransformRX => "transform.r.x",
            BindingTarget::TransformRY => "transform.r.y",
            BindingTarget::TransformRZ => "transform.r.z",
            BindingTarget::TransformSX => "transform.s.x",
            BindingTarget::TransformSY => "transform.s.y",
            BindingTarget::Opacity => "opacity",
        }
    }
}

/// Values stored for a single keyframe coordinate in a parameter grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum KeyformValue {
    Scalar(f32),
    Deform(Vec<[f32; 2]>),
}

/// A binding from a `Param` to a single target property on a `RigNode`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParamBinding {
    pub node_uuid: u32,
    pub target: BindingTarget,
    /// Flattened row-major grid matching `axis_points` (`x_len * y_len` entries).
    pub values: Vec<Option<KeyformValue>>,
    pub is_set: Vec<bool>,
}

/// An animation/tracking parameter (1D or 2D).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub uuid: u32,
    pub name: String,
    pub is_vec2: bool,
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub defaults: [f32; 2],
    /// Keyframe coordinates along X and Y axes.
    pub axis_points: [Vec<f32>; 2],
    #[serde(default)]
    pub bindings: Vec<ParamBinding>,
}

/// Puppet-level metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PuppetMeta {
    pub name: String,
    pub version: String,
    pub author: String,
    pub canvas_size: [u32; 2],
}

/// Complete internal rig representation (`RigIR`), close to Inochi2D's puppet model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigIR {
    pub meta: PuppetMeta,
    pub root: RigNode,
    #[serde(default)]
    pub params: Vec<Param>,
    /// Ordered list of texture PNG paths (indexed by `Part::texture_id`).
    #[serde(default)]
    pub textures: Vec<String>,
}

impl RigIR {
    /// Counts all nodes in the tree (including root).
    pub fn node_count(&self) -> usize {
        fn count_rec(node: &RigNode) -> usize {
            1 + node.children.iter().map(count_rec).sum::<usize>()
        }
        count_rec(&self.root)
    }

    /// Counts all `Part` nodes in the tree.
    pub fn part_count(&self) -> usize {
        fn count_rec(node: &RigNode) -> usize {
            let self_part = usize::from(matches!(node.kind, NodeKind::Part { .. }));
            self_part + node.children.iter().map(count_rec).sum::<usize>()
        }
        count_rec(&self.root)
    }
}
