use crate::contour::{min_dist_to_contours, point_in_contours, ContourSet};
use crate::types::{is_detail_tag, MeshOptions};
use image::RgbaImage;
use rigflow_core::Tag;

/// Returns a density multiplier in `[0.4..1.5]` based on the semantic `Tag`.
/// Facial features (eyes, brows, mouth, nose) get denser meshes for smooth deformation;
/// large static/cloth areas get sparser meshes.
fn density_factor(tag: Tag) -> f32 {
    if is_detail_tag(tag) {
        1.4
    } else if matches!(
        tag,
        Tag::Face | Tag::FrontHair | Tag::BackHair | Tag::Ears | Tag::Headwear | Tag::Eyewear
    ) {
        1.0
    } else {
        0.65
    }
}

/// Generates adaptive interior points inside `contours` while respecting the layer's
/// vertex budget (`options.budget_for_tag(tag) - contour_vertex_count`).
pub fn generate_interior_points(
    contours: &ContourSet,
    rgba: &RgbaImage,
    tag: Tag,
    contour_vertex_count: usize,
    options: &MeshOptions,
) -> Vec<[f32; 2]> {
    let budget = options.budget_for_tag(tag);
    if contour_vertex_count >= budget || contours.loops.is_empty() {
        return Vec::new();
    }
    let max_interior = budget - contour_vertex_count;

    let w = rgba.width() as f32;
    let h = rgba.height() as f32;
    let max_dim = w.max(h).max(1.0);

    // Base spacing scaled by layer size and tag density.
    let factor = density_factor(tag);
    let base_spacing = (max_dim / (14.0 * factor)).clamp(6.0, 48.0);
    let min_boundary_clearance = (base_spacing * 0.42).clamp(2.0, 14.0);

    let mut candidates = sample_hex_grid(
        contours,
        rgba,
        options.alpha_threshold,
        base_spacing,
        min_boundary_clearance,
    );

    // If too many candidates, increase spacing or uniformly subsample to fit budget.
    if candidates.len() > max_interior {
        let step = candidates.len() as f32 / max_interior as f32;
        let mut subsampled = Vec::with_capacity(max_interior);
        let mut acc = 0.0f32;
        for pt in candidates {
            if acc <= 0.0 {
                subsampled.push(pt);
                acc += step;
            }
            acc -= 1.0;
            if subsampled.len() >= max_interior {
                break;
            }
        }
        candidates = subsampled;
    }

    candidates
}

fn sample_hex_grid(
    contours: &ContourSet,
    rgba: &RgbaImage,
    alpha_threshold: u8,
    spacing: f32,
    min_clearance: f32,
) -> Vec<[f32; 2]> {
    let w = rgba.width();
    let h = rgba.height();
    let row_step = spacing * 0.8660254; // sqrt(3)/2 for hexagonal packing

    let mut points = Vec::new();
    let mut row = 0usize;
    let mut y = spacing * 0.5;
    while y < h as f32 - 1.0 {
        let x_offset = if row % 2 == 1 { spacing * 0.5 } else { 0.0 };
        let mut x = spacing * 0.5 + x_offset;
        while x < w as f32 - 1.0 {
            let px = (x.floor() as u32).min(w - 1);
            let py = (y.floor() as u32).min(h - 1);
            if rgba.get_pixel(px, py)[3] >= alpha_threshold {
                let p = [x, y];
                if point_in_contours(p, contours)
                    && min_dist_to_contours(p, contours) >= min_clearance
                {
                    points.push(p);
                }
            }
            x += spacing;
        }
        y += row_step;
        row += 1;
    }
    points
}
