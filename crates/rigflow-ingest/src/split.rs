use image::RgbaImage;
use rigflow_core::Side;
use std::collections::VecDeque;

/// Result of splitting a full-canvas RGBA layer into left and/or right masks.
#[derive(Debug)]
pub struct SplitPart {
    pub side: Side,
    pub image: RgbaImage,
}

/// Splits a paired layer (e.g. `eyewhite`, `irides`, `eyelash`, `eyebrow`) into Left (`x < mid_x`)
/// and Right (`x >= mid_x`) parts using 4-connected components.
///
/// - Connected components with fewer than `min_component_area` pixels are treated as noise and dropped.
/// - Each surviving component is assigned to `Side::Left` or `Side::Right` based on its horizontal
///   centroid relative to `mid_x`.
/// - Returns 0, 1, or 2 `SplitPart`s (only non-empty sides are returned).
pub fn split_layer_lr(
    img: &RgbaImage,
    mid_x: f32,
    alpha_threshold: u8,
    min_component_area: u64,
) -> Vec<SplitPart> {
    let (w, h) = img.dimensions();
    let total = (w as usize) * (h as usize);
    let mut visited = vec![false; total];
    let mut left_pixels: Vec<(u32, u32)> = Vec::new();
    let mut right_pixels: Vec<(u32, u32)> = Vec::new();
    let mut queue: VecDeque<(u32, u32)> = VecDeque::new();

    for y in 0..h {
        for x in 0..w {
            let idx = (y as usize) * (w as usize) + (x as usize);
            if visited[idx] || img.get_pixel(x, y)[3] < alpha_threshold {
                continue;
            }

            visited[idx] = true;
            queue.push_back((x, y));
            let mut comp_pixels = Vec::new();
            let mut sum_x: u64 = 0;

            while let Some((cx, cy)) = queue.pop_front() {
                comp_pixels.push((cx, cy));
                sum_x += cx as u64;

                let neighbors = [
                    cx.checked_sub(1).map(|nx| (nx, cy)),
                    (cx + 1 < w).then_some((cx + 1, cy)),
                    cy.checked_sub(1).map(|ny| (cx, ny)),
                    (cy + 1 < h).then_some((cx, cy + 1)),
                ];
                for n in neighbors.into_iter().flatten() {
                    let nidx = (n.1 as usize) * (w as usize) + (n.0 as usize);
                    if !visited[nidx] && img.get_pixel(n.0, n.1)[3] >= alpha_threshold {
                        visited[nidx] = true;
                        queue.push_back(n);
                    }
                }
            }

            if (comp_pixels.len() as u64) < min_component_area {
                continue;
            }

            let centroid_x = (sum_x as f32) / (comp_pixels.len() as f32);
            if centroid_x < mid_x {
                left_pixels.extend(comp_pixels);
            } else {
                right_pixels.extend(comp_pixels);
            }
        }
    }

    let mut out = Vec::new();
    if !left_pixels.is_empty() {
        let mut left_img = RgbaImage::new(w, h);
        for (x, y) in left_pixels {
            left_img.put_pixel(x, y, *img.get_pixel(x, y));
        }
        out.push(SplitPart {
            side: Side::Left,
            image: left_img,
        });
    }
    if !right_pixels.is_empty() {
        let mut right_img = RgbaImage::new(w, h);
        for (x, y) in right_pixels {
            right_img.put_pixel(x, y, *img.get_pixel(x, y));
        }
        out.push(SplitPart {
            side: Side::Right,
            image: right_img,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn splits_two_eyes_across_midline() {
        let mut img = RgbaImage::new(100, 50);
        // Left eye blob at x=15..25, y=20..30 (100 px)
        for y in 20..30 {
            for x in 15..25 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        // Right eye blob at x=75..85, y=20..30 (100 px)
        for y in 20..30 {
            for x in 75..85 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        // Tiny 2-pixel noise speck
        img.put_pixel(50, 2, Rgba([255, 0, 0, 255]));
        img.put_pixel(51, 2, Rgba([255, 0, 0, 255]));

        let parts = split_layer_lr(&img, 50.0, 8, 16);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].side, Side::Left);
        assert_eq!(parts[1].side, Side::Right);
        assert_eq!(parts[0].image.get_pixel(20, 25)[3], 255);
        assert_eq!(parts[0].image.get_pixel(80, 25)[3], 0);
        assert_eq!(parts[1].image.get_pixel(80, 25)[3], 255);
        assert_eq!(parts[1].image.get_pixel(20, 25)[3], 0);
    }
}
