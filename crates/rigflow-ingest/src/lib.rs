pub mod classify;
pub mod contact_sheet;
pub mod split;

use crate::classify::classify_layer;
use crate::contact_sheet::render_contact_sheet;
use crate::split::split_layer_lr;
use image::{imageops, RgbaImage};
use psd::Psd;
use rigflow_core::{
    bundle::BUNDLE_VERSION, BundleSource, IngestConfig, LayerBundle, LayerEntry, Side, Tag,
};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IngestError {
    #[error("failed to read file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse PSD: {0}")]
    PsdParse(String),
    #[error("failed to write image: {0}")]
    Image(#[from] image::ImageError),
    #[error("failed to serialize bundle.json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid RGBA buffer length {actual}, expected {expected}")]
    InvalidRgbaLength { actual: usize, expected: usize },
}

#[derive(Debug, Clone)]
pub struct IngestOptions {
    pub config: IngestConfig,
    /// Generate a debug `contact_sheet.png` in the output directory.
    pub write_contact_sheet: bool,
    /// Include hidden PSD layers (default: `false`, skips hidden layers).
    pub include_hidden: bool,
}

impl Default for IngestOptions {
    fn default() -> Self {
        Self {
            config: IngestConfig::default(),
            write_contact_sheet: true,
            include_hidden: false,
        }
    }
}

struct RawLayer {
    original_name: String,
    tag: Tag,
    side: Option<Side>,
    rgba: RgbaImage,
}

/// Ingests a PSD file from disk into `out_dir`, writing `bundle.json`, `layers/*.png`,
/// and optionally `contact_sheet.png`.
pub fn ingest_psd(
    psd_path: &Path,
    out_dir: &Path,
    options: &IngestOptions,
) -> Result<LayerBundle, IngestError> {
    let bytes = fs::read(psd_path)?;
    let file_name = psd_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "input.psd".to_string());
    ingest_psd_bytes(&bytes, &file_name, out_dir, options)
}

/// Ingests raw PSD bytes into `out_dir`.
pub fn ingest_psd_bytes(
    bytes: &[u8],
    file_name: &str,
    out_dir: &Path,
    options: &IngestOptions,
) -> Result<LayerBundle, IngestError> {
    let psd = Psd::from_bytes(bytes).map_err(|e| IngestError::PsdParse(e.to_string()))?;
    let width = psd.width();
    let height = psd.height();
    let expected_len = (width as usize) * (height as usize) * 4;
    let alpha_threshold = options.config.alpha_threshold();
    let min_component_area = options.config.min_component_area();

    // 1. Extract visible, non-skipped layers in bottom-to-top draw order.
    // `psd::Psd::layers()` returns layers top-to-bottom (UI order), so we iterate in reverse.
    let mut raw_layers: Vec<RawLayer> = Vec::new();
    let mut seethrough_matches = 0usize;

    for layer in psd.layers().iter().rev() {
        // Note: `psd` 0.3.x checks `flags & (1 << 1) != 0` for `visible()`, which is inverted
        // relative to the Adobe PSD spec where bit 1 = 1 means hidden and 0 means visible.
        let is_hidden = layer.visible();
        if !options.include_hidden && is_hidden {
            continue;
        }
        let cls = classify_layer(layer.name(), &options.config);
        if cls.skip {
            continue;
        }
        let rgba_vec = layer.rgba();
        if rgba_vec.len() != expected_len {
            return Err(IngestError::InvalidRgbaLength {
                actual: rgba_vec.len(),
                expected: expected_len,
            });
        }
        let rgba = RgbaImage::from_raw(width, height, rgba_vec).ok_or(
            IngestError::InvalidRgbaLength {
                actual: expected_len,
                expected: expected_len,
            },
        )?;

        if cls.matched_seethrough {
            seethrough_matches += 1;
        }

        raw_layers.push(RawLayer {
            original_name: layer.name().to_string(),
            tag: cls.tag,
            side: cls.side,
            rgba,
        });
    }

    // 2. Estimate face horizontal midline for L/R splitting (fallback: canvas center).
    let face_mid_x = raw_layers
        .iter()
        .find(|l| l.tag == Tag::Face)
        .and_then(|l| tight_bbox(&l.rgba, alpha_threshold))
        .map(|(bbox, _)| (bbox[0] as f32 + bbox[2] as f32) * 0.5)
        .unwrap_or_else(|| (width as f32) * 0.5);

    // 3. Prepare output directories.
    let layers_dir = out_dir.join("layers");
    fs::create_dir_all(&layers_dir)?;

    // 4. Split paired layers, crop to tight bbox, save PNGs, and build LayerEntries.
    let mut entries: Vec<LayerEntry> = Vec::new();
    let mut contact_items: Vec<(LayerEntry, RgbaImage)> = Vec::new();
    let mut id_counts: HashMap<String, usize> = HashMap::new();
    let mut head_box: Option<[u32; 4]> = None;

    for raw in raw_layers {
        let sub_parts: Vec<(Option<Side>, RgbaImage)> =
            if raw.tag.needs_lr_split() && raw.side.is_none() {
                let parts = split_layer_lr(&raw.rgba, face_mid_x, alpha_threshold, min_component_area);
                if parts.is_empty() {
                    Vec::new()
                } else {
                    parts
                        .into_iter()
                        .map(|p| (Some(p.side), p.image))
                        .collect()
                }
            } else {
                vec![(raw.side, raw.rgba)]
            };

        for (side, full_img) in sub_parts {
            let Some((bbox, visible_area)) = tight_bbox(&full_img, alpha_threshold) else {
                continue;
            };

            let crop_w = bbox[2] - bbox[0];
            let crop_h = bbox[3] - bbox[1];
            let cropped = imageops::crop_imm(&full_img, bbox[0], bbox[1], crop_w, crop_h).to_image();

            let draw_order = entries.len();
            let base_id = make_base_id(raw.tag, &raw.original_name, side);
            let unique_id = deduplicate_id(base_id, &mut id_counts);

            let rel_path = format!("layers/{draw_order:02}_{unique_id}.png");
            cropped.save(out_dir.join(&rel_path))?;

            if raw.tag.is_head_region() {
                head_box = Some(match head_box {
                    Some(hb) => [
                        hb[0].min(bbox[0]),
                        hb[1].min(bbox[1]),
                        hb[2].max(bbox[2]),
                        hb[3].max(bbox[3]),
                    ],
                    None => bbox,
                });
            }

            let entry = LayerEntry {
                id: unique_id,
                original_name: raw.original_name.clone(),
                tag: raw.tag,
                side,
                file: rel_path,
                bbox,
                draw_order,
                depth_mean: None,
                visible_area,
            };

            if options.write_contact_sheet {
                contact_items.push((entry.clone(), cropped));
            }
            entries.push(entry);
        }
    }

    let source_kind = if seethrough_matches >= 2 {
        "see-through-v3"
    } else {
        "artist-psd"
    };

    let bundle = LayerBundle {
        version: BUNDLE_VERSION,
        source: BundleSource {
            kind: source_kind.to_string(),
            file: file_name.to_string(),
            size: [width, height],
        },
        head_box,
        layers: entries,
    };

    let json = serde_json::to_string_pretty(&bundle)?;
    fs::write(out_dir.join("bundle.json"), json)?;

    if options.write_contact_sheet {
        let refs: Vec<(&LayerEntry, RgbaImage)> = contact_items
            .into_iter()
            .map(|(e, img)| {
                let entry_ref = bundle
                    .layers
                    .iter()
                    .find(|l| l.id == e.id)
                    .expect("entry exists");
                (entry_ref, img)
            })
            .collect();
        let sheet = render_contact_sheet(&refs);
        sheet.save(out_dir.join("contact_sheet.png"))?;
    }

    Ok(bundle)
}

/// Computes tight `[x0, y0, x1, y1]` (exclusive `x1, y1`) and visible pixel count.
pub fn tight_bbox(img: &RgbaImage, alpha_threshold: u8) -> Option<([u32; 4], u64)> {
    let (w, h) = img.dimensions();
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut count = 0u64;

    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y)[3] >= alpha_threshold {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                count += 1;
            }
        }
    }

    if count == 0 {
        None
    } else {
        Some(([min_x, min_y, max_x + 1, max_y + 1], count))
    }
}

fn make_base_id(tag: Tag, original_name: &str, side: Option<Side>) -> String {
    let stem = if tag != Tag::Unknown {
        tag.as_str().to_string()
    } else {
        sanitize_id(original_name)
    };
    match side {
        Some(s) => format!("{stem}_{s}"),
        None => stem,
    }
}

fn sanitize_id(name: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = out.trim_end_matches('_');
    if trimmed.is_empty() {
        "layer".to_string()
    } else {
        trimmed.to_string()
    }
}

fn deduplicate_id(base: String, counts: &mut HashMap<String, usize>) -> String {
    let entry = counts.entry(base.clone()).or_insert(0);
    *entry += 1;
    if *entry == 1 {
        base
    } else {
        format!("{base}_{}", *entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// Builds a minimal valid Adobe PSD v1 binary with uncompressed RGBA layers.
    fn build_test_psd(width: u32, height: u32, layers: &[(&str, RgbaImage)]) -> Vec<u8> {
        let mut buf = Vec::new();
        // 1. File Header (26 bytes)
        buf.extend_from_slice(b"8BPS");
        buf.extend_from_slice(&1u16.to_be_bytes()); // version 1
        buf.extend_from_slice(&[0u8; 6]); // reserved
        buf.extend_from_slice(&4u16.to_be_bytes()); // 4 channels (RGBA)
        buf.extend_from_slice(&height.to_be_bytes());
        buf.extend_from_slice(&width.to_be_bytes());
        buf.extend_from_slice(&8u16.to_be_bytes()); // 8 bits per channel
        buf.extend_from_slice(&3u16.to_be_bytes()); // RGB color mode

        // 2. Color Mode Data Section (empty)
        buf.extend_from_slice(&0u32.to_be_bytes());
        // 3. Image Resources Section (empty)
        buf.extend_from_slice(&0u32.to_be_bytes());

        // 4. Layer and Mask Information Section
        let mut layer_info = Vec::new();
        layer_info.extend_from_slice(&(layers.len() as i16).to_be_bytes());

        let mut channel_blobs: Vec<Vec<u8>> = Vec::new();
        for (name, img) in layers {
            // Bounds: top, left, bottom, right
            layer_info.extend_from_slice(&0u32.to_be_bytes());
            layer_info.extend_from_slice(&0u32.to_be_bytes());
            layer_info.extend_from_slice(&height.to_be_bytes());
            layer_info.extend_from_slice(&width.to_be_bytes());

            // 4 channels: R(0), G(1), B(2), A(-1)
            layer_info.extend_from_slice(&4u16.to_be_bytes());
            let chan_data_len = 2 + (width * height); // 2-byte compression(0) + raw bytes
            for ch_id in [0i16, 1i16, 2i16, -1i16] {
                layer_info.extend_from_slice(&ch_id.to_be_bytes());
                layer_info.extend_from_slice(&chan_data_len.to_be_bytes());
            }

            layer_info.extend_from_slice(b"8BIM");
            layer_info.extend_from_slice(b"norm");
            layer_info.push(255); // opacity
            layer_info.push(0); // clipping
            layer_info.push(0); // flags (visible)
            layer_info.push(0); // filler

            // Extra data field: mask(4) + blending ranges(4) + pascal name padded to 4 bytes
            let name_bytes = name.as_bytes();
            let mut pascal = Vec::new();
            pascal.push(name_bytes.len() as u8);
            pascal.extend_from_slice(name_bytes);
            while pascal.len() % 4 != 0 {
                pascal.push(0);
            }
            let extra_len = (4 + 4 + pascal.len()) as u32;
            layer_info.extend_from_slice(&extra_len.to_be_bytes());
            layer_info.extend_from_slice(&0u32.to_be_bytes()); // layer mask data len
            layer_info.extend_from_slice(&0u32.to_be_bytes()); // blending ranges len
            layer_info.extend_from_slice(&pascal);

            // Prepare uncompressed planar channel data
            let mut blob = Vec::new();
            for ch_idx in [0usize, 1, 2, 3] {
                blob.extend_from_slice(&0u16.to_be_bytes()); // raw compression
                for y in 0..height {
                    for x in 0..width {
                        blob.push(img.get_pixel(x, y)[ch_idx]);
                    }
                }
            }
            channel_blobs.push(blob);
        }

        for blob in channel_blobs {
            layer_info.extend_from_slice(&blob);
        }
        if layer_info.len() % 2 != 0 {
            layer_info.push(0);
        }

        let mut layer_and_mask = Vec::new();
        layer_and_mask.extend_from_slice(&(layer_info.len() as u32).to_be_bytes());
        layer_and_mask.extend_from_slice(&layer_info);
        layer_and_mask.extend_from_slice(&0u32.to_be_bytes()); // global layer mask info len

        buf.extend_from_slice(&(layer_and_mask.len() as u32).to_be_bytes());
        buf.extend_from_slice(&layer_and_mask);

        // 5. Merged Image Data Section (uncompressed planar RGBA)
        buf.extend_from_slice(&0u16.to_be_bytes()); // raw compression
        buf.resize(buf.len() + (width * height * 4) as usize, 0);
        buf
    }

    fn rect_img(w: u32, h: u32, x0: u32, y0: u32, x1: u32, y1: u32, color: Rgba<u8>) -> RgbaImage {
        let mut img = RgbaImage::new(w, h);
        for y in y0..y1 {
            for x in x0..x1 {
                img.put_pixel(x, y, color);
            }
        }
        img
    }

    #[test]
    fn end_to_end_psd_ingest_splits_eyes_and_writes_outputs() {
        let w = 128;
        let h = 128;

        let back_hair = rect_img(w, h, 24, 10, 104, 118, Rgba([60, 40, 90, 255]));
        let face = rect_img(w, h, 34, 24, 94, 96, Rgba([255, 224, 200, 255]));

        // Combined eyewhite layer with both left and right eyes
        let mut eyewhite = RgbaImage::new(w, h);
        for y in 46..56 {
            for x in 42..56 {
                eyewhite.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
            for x in 72..86 {
                eyewhite.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let mouth = rect_img(w, h, 56, 74, 72, 82, Rgba([220, 100, 110, 255]));
        let empty = RgbaImage::new(w, h);

        let psd_bytes = build_test_psd(
            w,
            h,
            &[
                ("back hair", back_hair),
                ("face", face),
                ("eyewhite", eyewhite),
                ("mouth", mouth),
                ("empty_layer", empty),
            ],
        );

        let tmp = std::env::temp_dir().join("rigflow_ingest_test_e2e");
        let _ = fs::remove_dir_all(&tmp);

        let bundle =
            ingest_psd_bytes(&psd_bytes, "char.psd", &tmp, &IngestOptions::default()).unwrap();

        assert_eq!(bundle.version, 1);
        assert_eq!(bundle.source.kind, "see-through-v3");
        assert_eq!(bundle.source.size, [128, 128]);
        // 4 non-empty input layers, eyewhite split into 2 -> 5 output layers
        assert_eq!(bundle.layers.len(), 5);
        assert_eq!(bundle.layers[0].id, "back_hair");
        assert_eq!(bundle.layers[1].id, "face");
        assert_eq!(bundle.layers[2].id, "eyewhite_L");
        assert_eq!(bundle.layers[2].side, Some(Side::Left));
        assert_eq!(bundle.layers[2].bbox, [42, 46, 56, 56]);
        assert_eq!(bundle.layers[3].id, "eyewhite_R");
        assert_eq!(bundle.layers[3].side, Some(Side::Right));
        assert_eq!(bundle.layers[3].bbox, [72, 46, 86, 56]);
        assert_eq!(bundle.layers[4].id, "mouth");
        assert_eq!(bundle.head_box, Some([34, 24, 94, 96]));

        assert!(tmp.join("bundle.json").exists());
        assert!(tmp.join("contact_sheet.png").exists());
        for layer in &bundle.layers {
            assert!(tmp.join(&layer.file).exists());
        }

        let _ = fs::remove_dir_all(&tmp);
    }
}
