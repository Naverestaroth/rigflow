use crate::contour::{point_in_contours, ContourSet};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy)]
struct Tri {
    v: [usize; 3],
}

/// Builds a 2D Constrained Delaunay Triangulation from `contours` and `interior_points`,
/// removing all triangles outside the contour boundaries or inside holes.
///
/// Returns `(vertices, indices)` where `indices` are CCW triangle vertex indices.
pub fn constrained_delaunay(
    contours: &ContourSet,
    interior_points: &[[f32; 2]],
) -> (Vec<[f32; 2]>, Vec<u32>) {
    let mut vertices: Vec<[f32; 2]> = Vec::new();
    let mut constraints: Vec<(usize, usize)> = Vec::new();

    for loop_item in &contours.loops {
        let n = loop_item.points.len();
        if n < 3 {
            continue;
        }
        let base = vertices.len();
        vertices.extend_from_slice(&loop_item.points);
        for i in 0..n {
            let a = base + i;
            let b = base + (i + 1) % n;
            constraints.push((a, b));
        }
    }

    vertices.extend_from_slice(interior_points);

    if vertices.len() < 3 {
        return (vertices, Vec::new());
    }

    // 1. Compute bounding box and build a large super-triangle.
    let (mut min_x, mut min_y) = (f32::MAX, f32::MAX);
    let (mut max_x, mut max_y) = (f32::MIN, f32::MIN);
    for &[x, y] in &vertices {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let dx = (max_x - min_x).max(1.0);
    let dy = (max_y - min_y).max(1.0);
    let delta = dx.max(dy) * 10.0;
    let mid_x = 0.5 * (min_x + max_x);
    let mid_y = 0.5 * (min_y + max_y);

    let super_idx = vertices.len();
    let mut pts = vertices.clone();
    pts.push([mid_x - 2.0 * delta, mid_y - delta]);
    pts.push([mid_x, mid_y + 2.0 * delta]);
    pts.push([mid_x + 2.0 * delta, mid_y - delta]);

    let mut tris = vec![Tri {
        v: [super_idx, super_idx + 1, super_idx + 2],
    }];

    // 2. Bowyer-Watson incremental Delaunay insertion.
    for p_idx in 0..vertices.len() {
        let p = pts[p_idx];
        let mut bad_tris = Vec::new();
        for (t_idx, tri) in tris.iter().enumerate() {
            if in_circumcircle(p, pts[tri.v[0]], pts[tri.v[1]], pts[tri.v[2]]) {
                bad_tris.push(t_idx);
            }
        }

        // Find boundary polygon of the cavity (edges belonging to only one bad triangle).
        let bad_set: HashSet<usize> = bad_tris.iter().copied().collect();
        let mut boundary_edges: Vec<(usize, usize)> = Vec::new();
        for &t_idx in &bad_tris {
            let v = tris[t_idx].v;
            let edges = [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])];
            for &(ea, eb) in &edges {
                let shared = bad_tris.iter().any(|&other| {
                    other != t_idx && has_edge(&tris[other], ea, eb)
                });
                if !shared {
                    boundary_edges.push((ea, eb));
                }
            }
        }

        // Remove bad triangles in reverse index order.
        let mut new_tris = Vec::with_capacity(tris.len() - bad_tris.len() + boundary_edges.len());
        for (i, t) in tris.into_iter().enumerate() {
            if !bad_set.contains(&i) {
                new_tris.push(t);
            }
        }
        for (ea, eb) in boundary_edges {
            let mut v = [ea, eb, p_idx];
            if orient2d(pts[v[0]], pts[v[1]], pts[v[2]]) < 0.0 {
                v.swap(1, 2);
            }
            new_tris.push(Tri { v });
        }
        tris = new_tris;
    }

    // 3. Enforce constrained contour edges (Sloan-style cavity re-triangulation).
    for &(ca, cb) in &constraints {
        enforce_constraint_edge(&mut tris, &pts, ca, cb);
    }

    // 4. Remove super-triangle vertices and filter exterior / hole triangles.
    let mut indices = Vec::with_capacity(tris.len() * 3);
    for tri in tris {
        if tri.v.iter().any(|&vi| vi >= super_idx) {
            continue;
        }
        let a = pts[tri.v[0]];
        let b = pts[tri.v[1]];
        let c = pts[tri.v[2]];

        // Skip degenerate triangles.
        let area2 = orient2d(a, b, c);
        if area2.abs() < 1e-5 {
            continue;
        }

        // Keep only triangles whose centroid is inside the simplified contour (even-odd rule).
        let centroid = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
        if !point_in_contours(centroid, contours) {
            continue;
        }

        if area2 > 0.0 {
            indices.push(tri.v[0] as u32);
            indices.push(tri.v[1] as u32);
            indices.push(tri.v[2] as u32);
        } else {
            indices.push(tri.v[0] as u32);
            indices.push(tri.v[2] as u32);
            indices.push(tri.v[1] as u32);
        }
    }

    (vertices, indices)
}

fn has_edge(tri: &Tri, a: usize, b: usize) -> bool {
    let v = tri.v;
    (v[0] == a && v[1] == b)
        || (v[1] == a && v[2] == b)
        || (v[2] == a && v[0] == b)
        || (v[0] == b && v[1] == a)
        || (v[1] == b && v[2] == a)
        || (v[2] == b && v[0] == a)
}

fn enforce_constraint_edge(tris: &mut Vec<Tri>, pts: &[[f32; 2]], ca: usize, cb: usize) {
    if tris.iter().any(|t| has_edge(t, ca, cb)) {
        return;
    }

    let pa = pts[ca];
    let pb = pts[cb];

    // Collect triangles whose edges properly intersect segment (ca, cb).
    let mut intersecting = HashSet::new();
    for (idx, tri) in tris.iter().enumerate() {
        let v = tri.v;
        let edges = [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])];
        for &(ea, eb) in &edges {
            if ea == ca || ea == cb || eb == ca || eb == cb {
                continue;
            }
            if segments_properly_intersect(pa, pb, pts[ea], pts[eb]) {
                intersecting.insert(idx);
                break;
            }
        }
    }

    if intersecting.is_empty() {
        return;
    }

    // Collect boundary edges of the removed cavity.
    let mut cavity_edges: Vec<(usize, usize)> = Vec::new();
    for &t_idx in &intersecting {
        let v = tris[t_idx].v;
        let edges = [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])];
        for &(ea, eb) in &edges {
            let shared = intersecting
                .iter()
                .any(|&other| other != t_idx && has_edge(&tris[other], ea, eb));
            if !shared {
                cavity_edges.push((ea, eb));
            }
        }
    }

    // Remove intersecting triangles.
    let mut kept = Vec::with_capacity(tris.len() - intersecting.len());
    for (i, t) in tris.drain(..).enumerate() {
        if !intersecting.contains(&i) {
            kept.push(t);
        }
    }
    *tris = kept;

    // Split cavity boundary vertices into left and right chains relative to (ca -> cb).
    let mut left_verts = Vec::new();
    let mut right_verts = Vec::new();
    let mut seen = HashSet::new();
    for &(ea, eb) in &cavity_edges {
        for &v in &[ea, eb] {
            if v == ca || v == cb || !seen.insert(v) {
                continue;
            }
            if orient2d(pa, pb, pts[v]) > 0.0 {
                left_verts.push(v);
            } else {
                right_verts.push(v);
            }
        }
    }

    // Sort vertices along the direction (pb - pa) and triangulate each side via ear-clipping.
    let dir = [pb[0] - pa[0], pb[1] - pa[1]];
    let proj = |vi: usize| -> f32 {
        (pts[vi][0] - pa[0]) * dir[0] + (pts[vi][1] - pa[1]) * dir[1]
    };

    left_verts.sort_by(|&a, &b| proj(a).partial_cmp(&proj(b)).unwrap_or(std::cmp::Ordering::Equal));
    right_verts.sort_by(|&a, &b| proj(b).partial_cmp(&proj(a)).unwrap_or(std::cmp::Ordering::Equal));

    let mut left_poly = Vec::with_capacity(left_verts.len() + 2);
    left_poly.push(ca);
    left_poly.push(cb);
    left_poly.extend(left_verts.into_iter().rev());
    ear_clip_polygon(&left_poly, pts, tris);

    let mut right_poly = Vec::with_capacity(right_verts.len() + 2);
    right_poly.push(cb);
    right_poly.push(ca);
    right_poly.extend(right_verts.into_iter().rev());
    ear_clip_polygon(&right_poly, pts, tris);
}

fn ear_clip_polygon(poly: &[usize], pts: &[[f32; 2]], out: &mut Vec<Tri>) {
    if poly.len() < 3 {
        return;
    }
    let mut rem = poly.to_vec();
    // Ensure CCW order.
    let area: f32 = (0..rem.len())
        .map(|i| {
            let a = pts[rem[i]];
            let b = pts[rem[(i + 1) % rem.len()]];
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    if area < 0.0 {
        rem.reverse();
    }

    let mut guard = rem.len() * rem.len() + 4;
    while rem.len() > 3 && guard > 0 {
        guard -= 1;
        let n = rem.len();
        let mut clipped = false;
        for i in 0..n {
            let prev = rem[(i + n - 1) % n];
            let curr = rem[i];
            let next = rem[(i + 1) % n];
            if orient2d(pts[prev], pts[curr], pts[next]) <= 1e-6 {
                continue;
            }
            let any_inside = rem.iter().enumerate().any(|(j, &vj)| {
                j != (i + n - 1) % n
                    && j != i
                    && j != (i + 1) % n
                    && point_in_tri(pts[vj], pts[prev], pts[curr], pts[next])
            });
            if !any_inside {
                out.push(Tri {
                    v: [prev, curr, next],
                });
                rem.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if rem.len() == 3 {
        let mut v = [rem[0], rem[1], rem[2]];
        if orient2d(pts[v[0]], pts[v[1]], pts[v[2]]) < 0.0 {
            v.swap(1, 2);
        }
        out.push(Tri { v });
    }
}

#[inline]
fn orient2d(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn in_circumcircle(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    // Ensure CCW orientation for determinant sign consistency.
    let (b, c) = if orient2d(a, b, c) >= 0.0 {
        (b, c)
    } else {
        (c, b)
    };
    let ax = (a[0] - p[0]) as f64;
    let ay = (a[1] - p[1]) as f64;
    let bx = (b[0] - p[0]) as f64;
    let by = (b[1] - p[1]) as f64;
    let cx = (c[0] - p[0]) as f64;
    let cy = (c[1] - p[1]) as f64;

    let det = (ax * ax + ay * ay) * (bx * cy - cx * by)
        - (bx * bx + by * by) * (ax * cy - cx * ay)
        + (cx * cx + cy * cy) * (ax * by - bx * ay);
    det > 1e-6
}

fn segments_properly_intersect(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    let o1 = orient2d(a, b, c);
    let o2 = orient2d(a, b, d);
    let o3 = orient2d(c, d, a);
    let o4 = orient2d(c, d, b);
    (o1 * o2 < -1e-6) && (o3 * o4 < -1e-6)
}

fn point_in_tri(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let o1 = orient2d(a, b, p);
    let o2 = orient2d(b, c, p);
    let o3 = orient2d(c, a, p);
    o1 >= -1e-6 && o2 >= -1e-6 && o3 >= -1e-6
}
