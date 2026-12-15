use image::RgbaImage;
use std::collections::HashMap;

/// A closed 2D polygon loop (vertices in `[0..width, 0..height]` pixel coordinates).
#[derive(Debug, Clone, PartialEq)]
pub struct ContourLoop {
    pub points: Vec<[f32; 2]>,
    pub is_hole: bool,
}

/// Extracted and simplified contours for a layer.
#[derive(Debug, Clone, Default)]
pub struct ContourSet {
    pub loops: Vec<ContourLoop>,
}

/// Quantized half-pixel coordinate key `(x * 2, y * 2)` for exact endpoint stitching.
type GridKey = (i32, i32);

#[inline]
fn to_key(p: [f32; 2]) -> GridKey {
    ((p[0] * 2.0).round() as i32, (p[1] * 2.0).round() as i32)
}

/// Extracts closed alpha contours using Marching Squares on a 1px-padded binary alpha grid,
/// supporting multiple disconnected islands and interior holes.
pub fn extract_contours(rgba: &RgbaImage, alpha_threshold: u8) -> ContourSet {
    let w = rgba.width() as i32;
    let h = rgba.height() as i32;
    if w == 0 || h == 0 {
        return ContourSet::default();
    }

    // Pad by 1 pixel on all sides so shapes touching the image border always close cleanly.
    // Padded grid dimensions: (w + 2) x (h + 2), where padded (px, py) corresponds to
    // image pixel (px - 1, py - 1).
    let pw = (w + 2) as usize;
    let ph = (h + 2) as usize;

    let alpha_at = |px: i32, py: i32| -> u8 {
        let ix = px - 1;
        let iy = py - 1;
        if ix < 0 || iy < 0 || ix >= w || iy >= h {
            0
        } else {
            rgba.get_pixel(ix as u32, iy as u32)[3]
        }
    };

    let inside_at = |px: i32, py: i32| -> bool { alpha_at(px, py) >= alpha_threshold };

    // Collect directed/undirected segments from marching squares cells.
    // Cell (cx, cy) has corners:
    //   tl=(cx, cy), tr=(cx+1, cy), br=(cx+1, cy+1), bl=(cx, cy+1)
    // In image coordinates, padded (cx, cy) maps to (cx - 1 + 0.5, cy - 1 + 0.5) = (cx - 0.5, cy - 0.5).
    // Edge midpoints are on integer or half-integer coordinates; multiplying by 2 gives exact integers.
    let mut segments: Vec<([f32; 2], [f32; 2])> = Vec::new();

    for cy in 0..(ph as i32 - 1) {
        for cx in 0..(pw as i32 - 1) {
            let tl = inside_at(cx, cy);
            let tr = inside_at(cx + 1, cy);
            let br = inside_at(cx + 1, cy + 1);
            let bl = inside_at(cx, cy + 1);

            let mask = ((tl as u8) << 3) | ((tr as u8) << 2) | ((br as u8) << 1) | (bl as u8);
            if mask == 0 || mask == 15 {
                continue;
            }

            // Corner coordinates in image pixel space (pixel centers at ix + 0.5, iy + 0.5,
            // or pixel grid corners: using cell center-offset `cx as f32 - 0.5` puts
            // boundaries right on pixel edges [0..w, 0..h]!).
            let x0 = cx as f32 - 0.5;
            let y0 = cy as f32 - 0.5;
            let top = [(x0 + 0.5).clamp(0.0, w as f32), y0.clamp(0.0, h as f32)];
            let right = [(x0 + 1.0).clamp(0.0, w as f32), (y0 + 0.5).clamp(0.0, h as f32)];
            let bottom = [(x0 + 0.5).clamp(0.0, w as f32), (y0 + 1.0).clamp(0.0, h as f32)];
            let left = [x0.clamp(0.0, w as f32), (y0 + 0.5).clamp(0.0, h as f32)];

            match mask {
                1 => segments.push((left, bottom)),
                2 => segments.push((bottom, right)),
                3 => segments.push((left, right)),
                4 => segments.push((top, right)),
                5 => {
                    // Saddle: tl + br
                    let avg = (alpha_at(cx, cy) as u16
                        + alpha_at(cx + 1, cy) as u16
                        + alpha_at(cx + 1, cy + 1) as u16
                        + alpha_at(cx, cy + 1) as u16)
                        / 4;
                    if avg >= alpha_threshold as u16 {
                        segments.push((left, top));
                        segments.push((bottom, right));
                    } else {
                        segments.push((left, bottom));
                        segments.push((top, right));
                    }
                }
                6 => segments.push((top, bottom)),
                7 => segments.push((left, top)),
                8 => segments.push((left, top)),
                9 => segments.push((top, bottom)),
                10 => {
                    // Saddle: tr + bl
                    let avg = (alpha_at(cx, cy) as u16
                        + alpha_at(cx + 1, cy) as u16
                        + alpha_at(cx + 1, cy + 1) as u16
                        + alpha_at(cx, cy + 1) as u16)
                        / 4;
                    if avg >= alpha_threshold as u16 {
                        segments.push((top, right));
                        segments.push((left, bottom));
                    } else {
                        segments.push((left, top));
                        segments.push((bottom, right));
                    }
                }
                11 => segments.push((top, right)),
                12 => segments.push((left, right)),
                13 => segments.push((bottom, right)),
                14 => segments.push((left, bottom)),
                _ => {}
            }
        }
    }

    let raw_loops = stitch_segments(&segments);
    classify_loops(raw_loops, rgba, alpha_threshold)
}

/// Stitches unordered segments into closed polyline loops using quantized endpoint keys.
fn stitch_segments(segments: &[([f32; 2], [f32; 2])]) -> Vec<Vec<[f32; 2]>> {
    if segments.is_empty() {
        return Vec::new();
    }

    let mut adj: HashMap<GridKey, Vec<(usize, [f32; 2], [f32; 2])>> = HashMap::new();
    for (idx, &(a, b)) in segments.iter().enumerate() {
        let ka = to_key(a);
        let kb = to_key(b);
        if ka == kb {
            continue;
        }
        adj.entry(ka).or_default().push((idx, a, b));
        adj.entry(kb).or_default().push((idx, b, a));
    }

    let mut used = vec![false; segments.len()];
    let mut loops = Vec::new();

    for (start_idx, &(a, b)) in segments.iter().enumerate() {
        if used[start_idx] {
            continue;
        }
        let ka = to_key(a);
        let kb = to_key(b);
        if ka == kb {
            used[start_idx] = true;
            continue;
        }

        used[start_idx] = true;
        let mut pts = vec![a, b];
        let start_key = ka;
        let mut curr_key = kb;

        loop {
            if curr_key == start_key {
                // Closed loop; remove duplicate closing point.
                pts.pop();
                break;
            }
            let next = adj.get(&curr_key).and_then(|neighbors| {
                neighbors
                    .iter()
                    .find(|(idx, _, _)| !used[*idx])
                    .copied()
            });
            match next {
                Some((idx, _, next_pt)) => {
                    used[idx] = true;
                    curr_key = to_key(next_pt);
                    pts.push(next_pt);
                }
                None => break,
            }
        }

        if pts.len() >= 3 {
            loops.push(pts);
        }
    }

    loops
}

/// Classifies loops as outer boundaries or interior holes using nesting depth (even-odd)
/// and ensures consistent winding (CCW for outer, CW for holes).
fn classify_loops(
    raw_loops: Vec<Vec<[f32; 2]>>,
    _rgba: &RgbaImage,
    _alpha_threshold: u8,
) -> ContourSet {
    let mut loops = Vec::with_capacity(raw_loops.len());

    for (i, mut pts) in raw_loops.into_iter().enumerate() {
        if pts.len() < 3 {
            continue;
        }
        // Check nesting depth of a representative point of loop `i` inside all other loops?
        // Using centroid or first vertex: `pts[0]` is on the boundary, so use a point slightly
        // nudged or check against other loops. Since marching-squares loops never intersect,
        // `pts[0]` of an inner loop is strictly inside any enclosing outer loop!
        // We'll do the nesting check after collecting all loops.
        let area = signed_area(&pts);
        if area.abs() < 1e-4 {
            continue;
        }
        // Temporarily store; we'll orient after nesting check.
        if area < 0.0 {
            pts.reverse();
        }
        loops.push((i, pts));
    }

    let all_pts: Vec<Vec<[f32; 2]>> = loops.into_iter().map(|(_, p)| p).collect();
    let mut result = Vec::with_capacity(all_pts.len());

    for (i, pts) in all_pts.iter().enumerate() {
        let test_pt = pts[0];
        let mut depth = 0usize;
        for (j, other) in all_pts.iter().enumerate() {
            if i == j {
                continue;
            }
            if point_in_polygon(test_pt, other) {
                depth += 1;
            }
        }
        let is_hole = depth % 2 == 1;
        let mut oriented = pts.clone();
        // Outer: CCW (positive signed area), Hole: CW (negative signed area).
        let area = signed_area(&oriented);
        if (!is_hole && area < 0.0) || (is_hole && area > 0.0) {
            oriented.reverse();
        }
        result.push(ContourLoop {
            points: oriented,
            is_hole,
        });
    }

    ContourSet { loops: result }
}

/// Simplifies all loops in a `ContourSet` using Douglas-Peucker with tolerance
/// relative to the layer dimensions (`max(width, height) * tolerance_ratio`).
pub fn simplify_contours(
    contours: &ContourSet,
    width: u32,
    height: u32,
    tolerance_ratio: f32,
) -> ContourSet {
    let max_dim = width.max(height) as f32;
    let tolerance = (max_dim * tolerance_ratio).clamp(0.75, 4.0);

    let loops = contours
        .loops
        .iter()
        .filter_map(|l| {
            let simplified = douglas_peucker_closed(&l.points, tolerance);
            if simplified.len() >= 3 && signed_area(&simplified).abs() >= 1.0 {
                Some(ContourLoop {
                    points: simplified,
                    is_hole: l.is_hole,
                })
            } else {
                None
            }
        })
        .collect();

    ContourSet { loops }
}

/// Douglas-Peucker simplification for a closed polygon loop.
/// Splits the loop at the farthest vertex from `pts[0]`, simplifies both halves,
/// and merges them while preserving closure.
pub fn douglas_peucker_closed(pts: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    if pts.len() <= 4 {
        return pts.to_vec();
    }

    let p0 = pts[0];
    let mut far_idx = 0;
    let mut max_d2 = -1.0f32;
    for (i, &p) in pts.iter().enumerate().skip(1) {
        let d2 = dist2(p0, p);
        if d2 > max_d2 {
            max_d2 = d2;
            far_idx = i;
        }
    }
    if far_idx == 0 {
        return pts.to_vec();
    }

    let half1 = douglas_peucker_open(&pts[0..=far_idx], tolerance);
    let mut tail: Vec<[f32; 2]> = pts[far_idx..].to_vec();
    tail.push(pts[0]);
    let half2 = douglas_peucker_open(&tail, tolerance);

    let mut out = Vec::with_capacity(half1.len() + half2.len());
    out.extend_from_slice(&half1);
    if half2.len() > 2 {
        out.extend_from_slice(&half2[1..half2.len() - 1]);
    }
    out
}

fn douglas_peucker_open(pts: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let a = pts[0];
    let b = pts[pts.len() - 1];
    let mut max_d = 0.0f32;
    let mut max_idx = 0usize;

    for (i, &p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = point_to_segment_dist(p, a, b);
        if d > max_d {
            max_d = d;
            max_idx = i;
        }
    }

    if max_d > tolerance {
        let left = douglas_peucker_open(&pts[..=max_idx], tolerance);
        let right = douglas_peucker_open(&pts[max_idx..], tolerance);
        let mut res = Vec::with_capacity(left.len() + right.len() - 1);
        res.extend_from_slice(&left[..left.len() - 1]);
        res.extend_from_slice(&right);
        res
    } else {
        vec![a, b]
    }
}

/// Signed area of a polygon (positive = CCW in standard Y-up, negative = CW).
pub fn signed_area(pts: &[[f32; 2]]) -> f32 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut sum = 0.0f32;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

/// Ray-casting point-in-polygon test for a single closed loop.
pub fn point_in_polygon(p: [f32; 2], poly: &[[f32; 2]]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let vi = poly[i];
        let vj = poly[j];
        let intersect = ((vi[1] > p[1]) != (vj[1] > p[1]))
            && (p[0] < (vj[0] - vi[0]) * (p[1] - vi[1]) / (vj[1] - vi[1] + 1e-12) + vi[0]);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Even-odd point-in-contour-set test (respects multiple islands and holes).
pub fn point_in_contours(p: [f32; 2], contours: &ContourSet) -> bool {
    let mut inside = false;
    for l in &contours.loops {
        if point_in_polygon(p, &l.points) {
            inside = !inside;
        }
    }
    inside
}

/// Minimum Euclidean distance from point `p` to any boundary segment of `contours`.
pub fn min_dist_to_contours(p: [f32; 2], contours: &ContourSet) -> f32 {
    let mut min_d = f32::MAX;
    for l in &contours.loops {
        let n = l.points.len();
        for i in 0..n {
            let a = l.points[i];
            let b = l.points[(i + 1) % n];
            let d = point_to_segment_dist(p, a, b);
            if d < min_d {
                min_d = d;
            }
        }
    }
    min_d
}

#[inline]
pub fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    dx * dx + dy * dy
}

pub fn point_to_segment_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let abx = b[0] - a[0];
    let aby = b[1] - a[1];
    let len2 = abx * abx + aby * aby;
    if len2 < 1e-12 {
        return dist2(p, a).sqrt();
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / len2).clamp(0.0, 1.0);
    let proj = [a[0] + t * abx, a[1] + t * aby];
    dist2(p, proj).sqrt()
}
