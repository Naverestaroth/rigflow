use rigflow_core::{BindingTarget, KeyformValue, NodeKind, RigIR, RigNode};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QaIssueKind {
    InvertedTriangle,
    DegenerateTriangle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QaIssue {
    pub node_name: String,
    pub triangle_index: usize,
    pub kind: QaIssueKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QaReport {
    pub passed: bool,
    pub total_parts: usize,
    pub total_triangles: usize,
    pub issues: Vec<QaIssue>,
}

/// Audits all `Part` meshes in `rig` (both rest pose and extreme deform keyforms)
/// for inverted or degenerate triangles.
pub fn audit_rig(rig: &RigIR) -> QaReport {
    let mut parts = Vec::new();
    collect_parts(&rig.root, &mut parts);

    let mut total_triangles = 0usize;
    let mut issues = Vec::new();

    for part in &parts {
        if let NodeKind::Part { mesh, .. } = &part.kind {
            total_triangles += mesh.indices.len() / 3;
            check_mesh_triangles(&part.name, &mesh.verts, &mesh.indices, &mut issues);

            // Also check any Deform keyform extremes bound to this part.
            for param in &rig.params {
                for binding in &param.bindings {
                    if binding.node_uuid == part.uuid && binding.target == BindingTarget::Deform {
                        for val in binding.values.iter().flatten() {
                            if let KeyformValue::Deform(deltas) = val {
                                let deformed: Vec<[f32; 2]> = mesh
                                    .verts
                                    .iter()
                                    .enumerate()
                                    .map(|(i, &v)| {
                                        let d = deltas.get(i).copied().unwrap_or([0.0, 0.0]);
                                        [v[0] + d[0], v[1] + d[1]]
                                    })
                                    .collect();
                                check_mesh_triangles(
                                    &part.name,
                                    &deformed,
                                    &mesh.indices,
                                    &mut issues,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    QaReport {
        passed: issues.is_empty(),
        total_parts: parts.len(),
        total_triangles,
        issues,
    }
}

/// Automated QA remediation loop: scales down `Deform` amplitudes on failing nodes
/// until all deformed triangles pass or `max_passes` is reached.
pub fn remediate_rig(rig: &mut RigIR, max_passes: usize) -> QaReport {
    let mut report = audit_rig(rig);
    for _ in 0..max_passes {
        if report.passed {
            break;
        }
        let bad_names: HashSet<String> =
            report.issues.iter().map(|i| i.node_name.clone()).collect();
        let bad_uuids = find_uuids_by_names(&rig.root, &bad_names);
        if bad_uuids.is_empty() {
            break;
        }
        for param in &mut rig.params {
            for binding in &mut param.bindings {
                if bad_uuids.contains(&binding.node_uuid)
                    && binding.target == BindingTarget::Deform
                {
                    for val in binding.values.iter_mut().flatten() {
                        if let KeyformValue::Deform(deltas) = val {
                            for d in deltas.iter_mut() {
                                d[0] *= 0.75;
                                d[1] *= 0.75;
                            }
                        }
                    }
                }
            }
        }
        report = audit_rig(rig);
    }
    report
}

fn check_mesh_triangles(
    node_name: &str,
    verts: &[[f32; 2]],
    indices: &[u16],
    issues: &mut Vec<QaIssue>,
) {
    for (tri_idx, tri) in indices.chunks_exact(3).enumerate() {
        let a = verts[tri[0] as usize];
        let b = verts[tri[1] as usize];
        let c = verts[tri[2] as usize];
        let area2 = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area2 < -1e-4 {
            issues.push(QaIssue {
                node_name: node_name.to_string(),
                triangle_index: tri_idx,
                kind: QaIssueKind::InvertedTriangle,
            });
        } else if area2.abs() <= 1e-4 {
            issues.push(QaIssue {
                node_name: node_name.to_string(),
                triangle_index: tri_idx,
                kind: QaIssueKind::DegenerateTriangle,
            });
        }
    }
}

fn collect_parts<'a>(node: &'a RigNode, out: &mut Vec<&'a RigNode>) {
    if matches!(node.kind, NodeKind::Part { .. }) {
        out.push(node);
    }
    for ch in &node.children {
        collect_parts(ch, out);
    }
}

fn find_uuids_by_names(node: &RigNode, names: &HashSet<String>) -> HashSet<u32> {
    let mut out = HashSet::new();
    fn rec(n: &RigNode, names: &HashSet<String>, out: &mut HashSet<u32>) {
        if names.contains(&n.name) {
            out.insert(n.uuid);
        }
        for ch in &n.children {
            rec(ch, names, out);
        }
    }
    rec(node, names, &mut out);
    out
}
