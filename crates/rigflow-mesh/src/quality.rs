use crate::types::MeshQuality;

/// Computes triangle quality metrics (angle bounds, degenerate count, vertex budget).
pub fn compute_quality(vertices: &[[f32; 2]], indices: &[u32], budget: usize) -> MeshQuality {
    let vertex_count = vertices.len();
    let triangle_count = indices.len() / 3;

    if triangle_count == 0 {
        return MeshQuality {
            vertex_count,
            triangle_count: 0,
            min_angle_deg: 0.0,
            max_angle_deg: 0.0,
            degenerate_count: 0,
            within_budget: vertex_count <= budget,
        };
    }

    let mut min_angle = 180.0f32;
    let mut max_angle = 0.0f32;
    let mut degenerate_count = 0usize;

    for tri in indices.chunks_exact(3) {
        let a = vertices[tri[0] as usize];
        let b = vertices[tri[1] as usize];
        let c = vertices[tri[2] as usize];

        let ab2 = dist2(a, b);
        let bc2 = dist2(b, c);
        let ca2 = dist2(c, a);
        let ab = ab2.sqrt();
        let bc = bc2.sqrt();
        let ca = ca2.sqrt();

        if ab < 1e-5 || bc < 1e-5 || ca < 1e-5 {
            degenerate_count += 1;
            continue;
        }

        let ang_a = angle_deg(ab, ca, bc);
        let ang_b = angle_deg(ab, bc, ca);
        let ang_c = (180.0 - ang_a - ang_b).max(0.0);

        let tri_min = ang_a.min(ang_b).min(ang_c);
        let tri_max = ang_a.max(ang_b).max(ang_c);

        if tri_min < 1.0 {
            degenerate_count += 1;
        }
        min_angle = min_angle.min(tri_min);
        max_angle = max_angle.max(tri_max);
    }

    if min_angle > max_angle {
        min_angle = 0.0;
    }

    MeshQuality {
        vertex_count,
        triangle_count,
        min_angle_deg: min_angle,
        max_angle_deg: max_angle,
        degenerate_count,
        within_budget: vertex_count <= budget,
    }
}

#[inline]
fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    dx * dx + dy * dy
}

#[inline]
fn angle_deg(adj1: f32, adj2: f32, opp: f32) -> f32 {
    let cos_val = ((adj1 * adj1 + adj2 * adj2 - opp * opp) / (2.0 * adj1 * adj2)).clamp(-1.0, 1.0);
    cos_val.acos().to_degrees()
}
