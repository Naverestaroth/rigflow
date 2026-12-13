use crate::tag::{Side, Tag};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Current schema version for `bundle.json`.
pub const BUNDLE_VERSION: u32 = 1;

/// Metadata about the source document from which a `LayerBundle` was ingested.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleSource {
    /// Detected source flavor, e.g. `"see-through-v3"` or `"artist-psd"`.
    pub kind: String,
    /// Original file name.
    pub file: String,
    /// Canvas `[width, height]` in pixels.
    pub size: [u32; 2],
}

/// A single extracted RGBA layer inside a `LayerBundle`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerEntry {
    /// Unique sanitized identifier, e.g. `"eyewhite_L"`.
    pub id: String,
    /// Original layer name from the PSD.
    pub original_name: String,
    /// Assigned semantic tag.
    pub tag: Tag,
    /// Optional lateral side (`"L"` or `"R"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
    /// Relative path to the cropped RGBA PNG inside the bundle directory.
    pub file: String,
    /// Tight bounding box in canvas coordinates: `[x0, y0, x1, y1]` (x1/y1 exclusive).
    pub bbox: [u32; 4],
    /// Bottom-to-top draw order index (0 = backmost).
    pub draw_order: usize,
    /// Optional normalized mean depth (populated when depth map is available).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth_mean: Option<f32>,
    /// Number of visible pixels (`alpha >= threshold`).
    pub visible_area: u64,
}

/// Top-level manifest written to `bundle.json` by `rigflow ingest`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerBundle {
    pub version: u32,
    pub source: BundleSource,
    /// Estimated head bounding box `[x0, y0, x1, y1]` in canvas coordinates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_box: Option<[u32; 4]>,
    pub layers: Vec<LayerEntry>,
}

/// Per-layer manual override in `IngestConfig`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerOverride {
    pub tag: Tag,
    #[serde(default)]
    pub side: Option<Side>,
    /// If true, skip this layer completely during ingestion.
    #[serde(default)]
    pub skip: bool,
}

/// Optional JSON configuration to customize PSD ingestion and layer mapping.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestConfig {
    /// Minimum alpha value `[0..=255]` considered visible. Defaults to `8`.
    #[serde(default)]
    pub alpha_threshold: Option<u8>,
    /// Minimum connected-component pixel count kept during L/R split. Defaults to `16`.
    #[serde(default)]
    pub min_component_area: Option<u64>,
    /// Explicit mapping from PSD layer name (case-insensitive) to tag/side/skip.
    #[serde(default)]
    pub overrides: HashMap<String, LayerOverride>,
}

impl IngestConfig {
    pub fn alpha_threshold(&self) -> u8 {
        self.alpha_threshold.unwrap_or(8)
    }

    pub fn min_component_area(&self) -> u64 {
        self.min_component_area.unwrap_or(16)
    }

    /// Case-insensitive lookup for a layer override.
    pub fn find_override(&self, layer_name: &str) -> Option<&LayerOverride> {
        if let Some(ov) = self.overrides.get(layer_name) {
            return Some(ov);
        }
        let lower = layer_name.trim().to_lowercase();
        self.overrides
            .iter()
            .find(|(k, _)| k.trim().to_lowercase() == lower)
            .map(|(_, v)| v)
    }
}
