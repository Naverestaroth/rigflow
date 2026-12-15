/// A soft positional handle constraint for the 2D ARAP solver.
#[derive(Debug, Clone, Copy)]
pub struct ArapConstraint {
    pub vertex_idx: usize,
    pub target: [f32; 2],
    pub weight: f32,
}

/// Solves 2D As-Rigid-As-Possible (ARAP) mesh deformation using local 2D rotation fitting
/// and global Gauss-Seidel Laplacian relaxation.
pub fn solve_arap(
    rest: &[[f32; 2]],
    indices: &[u32],
    constraints: &[ArapConstraint],
    iterations: usize,
) -> Vec<[f32; 2]> {
    let n = rest.len();
    if n == 0 || constraints.is_empty() {
        return rest.to_vec();
    }

    // Build 1-ring adjacency with uniform weights.
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for tri in indices.chunks_exact(3) {
        let a = tri[0] as usize;
        let b = tri[1] as usize;
        let c = tri[2] as usize;
        for &(u, v) in &[(a, b), (b, c), (c, a), (b, a), (c, b), (a, c)] {
            if u < n && v < n && !adj[u].contains(&v) {
                adj[u].push(v);
            }
        }
    }

    let mut pos = rest.to_vec();
    for c in constraints {
        if c.vertex_idx < n {
            pos[c.vertex_idx] = c.target;
        }
    }

    let mut pin_weight = vec![0.0f32; n];
    let mut pin_target = vec![[0.0f32, 0.0f32]; n];
    for c in constraints {
        if c.vertex_idx < n {
            pin_weight[c.vertex_idx] += c.weight;
            pin_target[c.vertex_idx] = c.target;
        }
    }

    let mut rot_cos = vec![1.0f32; n];
    let mut rot_sin = vec![0.0f32; n];

    for _ in 0..iterations.max(1) {
        // Local step: closed-form 2D polar decomposition for each vertex's 1-ring.
        for i in 0..n {
            let mut c_xx = 0.0f32;
            let mut c_xy = 0.0f32;
            let mut c_yx = 0.0f32;
            let mut c_yy = 0.0f32;
            for &j in &adj[i] {
                let p_ij = [rest[j][0] - rest[i][0], rest[j][1] - rest[i][1]];
                let q_ij = [pos[j][0] - pos[i][0], pos[j][1] - pos[i][1]];
                c_xx += p_ij[0] * q_ij[0];
                c_xy += p_ij[0] * q_ij[1];
                c_yx += p_ij[1] * q_ij[0];
                c_yy += p_ij[1] * q_ij[1];
            }
            let angle = (c_xy - c_yx).atan2(c_xx + c_yy);
            let (s, c) = angle.sin_cos();
            rot_cos[i] = c;
            rot_sin[i] = s;
        }

        // Global step: Gauss-Seidel relaxation.
        for _ in 0..8 {
            for i in 0..n {
                let deg = adj[i].len() as f32;
                let denom = deg + pin_weight[i];
                if denom < 1e-6 {
                    continue;
                }
                let mut rhs_x = pin_weight[i] * pin_target[i][0];
                let mut rhs_y = pin_weight[i] * pin_target[i][1];

                for &j in &adj[i] {
                    let rx = rest[i][0] - rest[j][0];
                    let ry = rest[i][1] - rest[j][1];
                    let c_avg = 0.5 * (rot_cos[i] + rot_cos[j]);
                    let s_avg = 0.5 * (rot_sin[i] + rot_sin[j]);
                    let rot_x = c_avg * rx - s_avg * ry;
                    let rot_y = s_avg * rx + c_avg * ry;
                    rhs_x += pos[j][0] + rot_x;
                    rhs_y += pos[j][1] + rot_y;
                }

                pos[i][0] = rhs_x / denom;
                pos[i][1] = rhs_y / denom;
            }
        }
    }

    pos
}

/// Computes per-vertex deformation deltas `deformed[i] - rest[i]`.
pub fn compute_deform_deltas(rest: &[[f32; 2]], deformed: &[[f32; 2]]) -> Vec<[f32; 2]> {
    rest.iter()
        .zip(deformed.iter())
        .map(|(r, d)| [d[0] - r[0], d[1] - r[1]])
        .collect()
}
