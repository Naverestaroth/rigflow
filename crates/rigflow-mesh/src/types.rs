use rigflow_core::Tag;
use serde::{Deserialize, Serialize};

/// Current schema version for `meshes.json`.
pub const MESH_BUNDLE_VERSION: u32 = 1;

/// Configuration options for mesh generation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshOptions {
    /// Minimum alpha value `[0..=255]` considered inside the shape. Defaults to `8`.
    pub alpha_threshold: u8,
    /// Douglas-Peucker simplification tolerance as a fraction of `max(width, height)`.
    /// Defaults to `0.008`.
    pub simplify_tolerance_ratio: f32,
    /// Target maximum vertex count for small/detailed layers (eyes, brows, mouth, nose).
    pub vertex_budget_small: usize,
    /// Target maximum vertex count for large layers (face, hair, body).
    pub vertex_budget_large: usize,
    /// Whether to write debug wireframe overlay PNGs.
    pub write_wireframe: bool,
}

impl Default for MeshOptions {
    fn default() -> Self {
        Self {
            alpha_threshold: 8,
            simplify_tolerance_ratio: 0.008,
            vertex_budget_small: 300,
            vertex_budget_large: 900,
            write_wireframe: true,
        }
    }
}

impl MeshOptions {
    /// Returns the vertex budget appropriate for the given semantic tag.
    pub fn budget_for_tag(&self, tag: Tag) -> usize {
        if is_detail_tag(tag) {
            self.vertex_budget_small
        } else {
            self.vertex_budget_large
        }
    }
}

/// Returns `true` for small/high-detail facial feature tags.
pub fn is_detail_tag(tag: Tag) -> bool {
    matches!(
        tag,
        Tag::Irides | Tag::Eyewhite | Tag::Eyelash | Tag::Eyebrow | Tag::Mouth | Tag::Nose
    )
}

/// Quality metrics computed for a generated triangle mesh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshQuality {
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub min_angle_deg: f32,
    pub max_angle_deg: f32,
    pub degenerate_count: usize,
    pub within_budget: bool,
}

/// Generated 2D triangle mesh for a single layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerMesh {
    pub layer_id: String,
    pub tag: Tag,
    pub width: u32,
    pub height: u32,
    /// Vertex positions in layer-local pixel coordinates `[0..width, 0..height]`.
    pub vertices: Vec<[f32; 2]>,
    /// Normalized texture coordinates `[0.0..1.0]`.
    pub uvs: Vec<[f32; 2]>,
    /// Counter-clockwise triangle indices (length is a multiple of 3).
    pub indices: Vec<u32>,
    pub quality: MeshQuality,
}

/// Entry in `meshes.json` referencing a per-layer mesh file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerMeshEntry {
    pub layer_id: String,
    pub tag: Tag,
    pub mesh_file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wireframe_file: Option<String>,
    pub quality: MeshQuality,
}

/// Manifest written to `meshes.json` by `rigflow mesh`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshBundle {
    pub version: u32,
    pub source_bundle: String,
    pub layers: Vec<LayerMeshEntry>,
}
