use image::{Rgba, RgbaImage};
use rigflow_core::{BindingTarget, KeyformValue, NodeKind, Param, RigIR, RigNode};
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
struct EvalTransform {
    tx: f32,
    ty: f32,
    rz: f32,
    sx: f32,
    sy: f32,
    opacity: f32,
    deform: Vec<[f32; 2]>,
}

/// Evaluates `RigIR` at the given parameter values and rasterizes a preview `RgbaImage`.
pub fn render_rig_preview(
    rig: &RigIR,
    param_values: &HashMap<String, [f32; 2]>,
    textures: &[RgbaImage],
    show_wireframe: bool,
    show_pivots: bool,
) -> RgbaImage {
    let w = rig.meta.canvas_size[0].max(1);
    let h = rig.meta.canvas_size[1].max(1);
    let mut canvas = RgbaImage::from_pixel(w, h, Rgba([28, 30, 36, 255]));

    let mut node_deltas: HashMap<u32, EvalTransform> = HashMap::new();
    for param in &rig.params {
        let val = param_values
            .get(&param.name)
            .copied()
            .unwrap_or(param.defaults);
        apply_param(param, val, &mut node_deltas);
    }

    let mut draw_list: Vec<(f32, &RigNode, [f32; 2], f32, [f32; 2])> = Vec::new();
    collect_drawable(
        &rig.root,
        [w as f32 * 0.5, h as f32 * 0.5],
        0.0,
        [1.0, 1.0],
        &node_deltas,
        &mut draw_list,
    );

    // Higher zsort is further back in Inochi2D.
    draw_list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    for (_, node, pos, rot, scale) in &draw_list {
        if let NodeKind::Part {
            texture_id, mesh, ..
        } = &node.kind
        {
            if let Some(tex) = textures.get(*texture_id) {
                let deform = node_deltas
                    .get(&node.uuid)
                    .map(|d| d.deform.as_slice())
                    .unwrap_or(&[]);
                rasterize_part(
                    &mut canvas,
                    tex,
                    &mesh.verts,
                    &mesh.uvs,
                    &mesh.indices,
                    deform,
                    *pos,
                    *rot,
                    *scale,
                    show_wireframe,
                );
            }
        }
    }

    if show_pivots {
        for (_, _, pos, _, _) in &draw_list {
            draw_cross(&mut canvas, pos[0].round() as i32, pos[1].round() as i32);
        }
    }

    canvas
}

fn apply_param(param: &Param, val: [f32; 2], deltas: &mut HashMap<u32, EvalTransform>) {
    let xs = &param.axis_points[0];
    let ys = &param.axis_points[1];
    if xs.is_empty() || ys.is_empty() {
        return;
    }

    let (ix0, ix1, tx) = find_axis_bracket(xs, val[0]);
    let (iy0, iy1, ty) = find_axis_bracket(ys, val[1]);
    let nx = xs.len();

    for b in &param.bindings {
        let entry = deltas.entry(b.node_uuid).or_insert_with(|| EvalTransform {
            sx: 1.0,
            sy: 1.0,
            opacity: 1.0,
            ..Default::default()
        });
        let idx00 = iy0 * nx + ix0;
        let idx10 = iy0 * nx + ix1;
        let idx01 = iy1 * nx + ix0;
        let idx11 = iy1 * nx + ix1;

        if let Some(v) = bilerp_keyform(&b.values, idx00, idx10, idx01, idx11, tx, ty) {
            match (b.target, v) {
                (BindingTarget::TransformTX, KeyformValue::Scalar(s)) => entry.tx += s,
                (BindingTarget::TransformTY, KeyformValue::Scalar(s)) => entry.ty += s,
                (BindingTarget::TransformRZ, KeyformValue::Scalar(s)) => entry.rz += s,
                (BindingTarget::TransformSX, KeyformValue::Scalar(s)) => entry.sx *= s,
                (BindingTarget::TransformSY, KeyformValue::Scalar(s)) => entry.sy *= s,
                (BindingTarget::Opacity, KeyformValue::Scalar(s)) => entry.opacity *= s,
                (BindingTarget::Deform, KeyformValue::Deform(pts)) => {
                    if entry.deform.len() < pts.len() {
                        entry.deform.resize(pts.len(), [0.0, 0.0]);
                    }
                    for (dst, src) in entry.deform.iter_mut().zip(pts.iter()) {
                        dst[0] += src[0];
                        dst[1] += src[1];
                    }
                }
                _ => {}
            }
        }
    }
}

fn find_axis_bracket(axis: &[f32], v: f32) -> (usize, usize, f32) {
    if axis.len() == 1 || v <= axis[0] {
        return (0, 0, 0.0);
    }
    let last = axis.len() - 1;
    if v >= axis[last] {
        return (last, last, 0.0);
    }
    for i in 0..last {
        if v >= axis[i] && v <= axis[i + 1] {
            let span = (axis[i + 1] - axis[i]).max(1e-6);
            return (i, i + 1, (v - axis[i]) / span);
        }
    }
    (0, 0, 0.0)
}

fn bilerp_keyform(
    values: &[Option<KeyformValue>],
    i00: usize,
    i10: usize,
    i01: usize,
    i11: usize,
    tx: f32,
    ty: f32,
) -> Option<KeyformValue> {
    let v00 = values.get(i00)?.as_ref()?;
    let v10 = values.get(i10)?.as_ref()?;
    let v01 = values.get(i01)?.as_ref()?;
    let v11 = values.get(i11)?.as_ref()?;

    match (v00, v10, v01, v11) {
        (
            KeyformValue::Scalar(a),
            KeyformValue::Scalar(b),
            KeyformValue::Scalar(c),
            KeyformValue::Scalar(d),
        ) => {
            let top = a + (b - a) * tx;
            let bot = c + (d - c) * tx;
            Some(KeyformValue::Scalar(top + (bot - top) * ty))
        }
        (
            KeyformValue::Deform(a),
            KeyformValue::Deform(b),
            KeyformValue::Deform(c),
            KeyformValue::Deform(d),
        ) => {
            let len = a.len().min(b.len()).min(c.len()).min(d.len());
            let mut out = Vec::with_capacity(len);
            for k in 0..len {
                let top_x = a[k][0] + (b[k][0] - a[k][0]) * tx;
                let bot_x = c[k][0] + (d[k][0] - c[k][0]) * tx;
                let top_y = a[k][1] + (b[k][1] - a[k][1]) * tx;
                let bot_y = c[k][1] + (d[k][1] - c[k][1]) * tx;
                out.push([top_x + (bot_x - top_x) * ty, top_y + (bot_y - top_y) * ty]);
            }
            Some(KeyformValue::Deform(out))
        }
        _ => None,
    }
}

fn collect_drawable<'a>(
    node: &'a RigNode,
    parent_pos: [f32; 2],
    parent_rot: f32,
    parent_scale: [f32; 2],
    deltas: &HashMap<u32, EvalTransform>,
    out: &mut Vec<(f32, &'a RigNode, [f32; 2], f32, [f32; 2])>,
) {
    if !node.enabled {
        return;
    }
    let d = deltas.get(&node.uuid);
    let lx = node.transform.translation[0] + d.map(|x| x.tx).unwrap_or(0.0);
    let ly = node.transform.translation[1] + d.map(|x| x.ty).unwrap_or(0.0);
    let (s, c) = parent_rot.sin_cos();
    let wx = parent_pos[0] + (lx * parent_scale[0]) * c - (ly * parent_scale[1]) * s;
    let wy = parent_pos[1] + (lx * parent_scale[0]) * s + (ly * parent_scale[1]) * c;
    let rot = parent_rot + node.transform.rotation[2] + d.map(|x| x.rz).unwrap_or(0.0);
    let scale = [
        parent_scale[0] * node.transform.scale[0] * d.map(|x| x.sx).unwrap_or(1.0),
        parent_scale[1] * node.transform.scale[1] * d.map(|x| x.sy).unwrap_or(1.0),
    ];

    if matches!(node.kind, NodeKind::Part { .. }) {
        out.push((node.zsort, node, [wx, wy], rot, scale));
    }
    for ch in &node.children {
        collect_drawable(ch, [wx, wy], rot, scale, deltas, out);
    }
}

#[allow(clippy::too_many_arguments)]
fn rasterize_part(
    canvas: &mut RgbaImage,
    tex: &RgbaImage,
    verts: &[[f32; 2]],
    uvs: &[[f32; 2]],
    indices: &[u16],
    deform: &[[f32; 2]],
    pos: [f32; 2],
    rot: f32,
    scale: [f32; 2],
    show_wireframe: bool,
) {
    let (sin_r, cos_r) = rot.sin_cos();
    let world_verts: Vec<[f32; 2]> = verts
        .iter()
        .enumerate()
        .map(|(i, &[vx, vy])| {
            let d = deform.get(i).copied().unwrap_or([0.0, 0.0]);
            let lx = (vx + d[0]) * scale[0];
            let ly = (vy + d[1]) * scale[1];
            [pos[0] + lx * cos_r - ly * sin_r, pos[1] + lx * sin_r + ly * cos_r]
        })
        .collect();

    let cw = canvas.width() as i32;
    let ch = canvas.height() as i32;
    let tw = tex.width().max(1) as f32;
    let th = tex.height().max(1) as f32;

    for tri in indices.chunks_exact(3) {
        let a = world_verts[tri[0] as usize];
        let b = world_verts[tri[1] as usize];
        let c = world_verts[tri[2] as usize];
        let uva = uvs[tri[0] as usize];
        let uvb = uvs[tri[1] as usize];
        let uvc = uvs[tri[2] as usize];

        let min_x = (a[0].min(b[0]).min(c[0]).floor() as i32).max(0);
        let max_x = (a[0].max(b[0]).max(c[0]).ceil() as i32).min(cw - 1);
        let min_y = (a[1].min(b[1]).min(c[1]).floor() as i32).max(0);
        let max_y = (a[1].max(b[1]).max(c[1]).ceil() as i32).min(ch - 1);

        let denom = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if denom.abs() < 1e-5 {
            continue;
        }
        let inv_denom = 1.0 / denom;

        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let fy = py as f32 + 0.5;
                let w0 = ((b[1] - c[1]) * (fx - c[0]) + (c[0] - b[0]) * (fy - c[1])) * inv_denom;
                let w1 = ((c[1] - a[1]) * (fx - c[0]) + (a[0] - c[0]) * (fy - c[1])) * inv_denom;
                let w2 = 1.0 - w0 - w1;
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    let u = (w0 * uva[0] + w1 * uvb[0] + w2 * uvc[0]).clamp(0.0, 1.0);
                    let v = (w0 * uva[1] + w1 * uvb[1] + w2 * uvc[1]).clamp(0.0, 1.0);
                    let tx = ((u * (tw - 1.0)).round() as u32).min(tex.width() - 1);
                    let ty = ((v * (th - 1.0)).round() as u32).min(tex.height() - 1);
                    let src = *tex.get_pixel(tx, ty);
                    if src[3] > 0 {
                        alpha_blend(canvas.get_pixel_mut(px as u32, py as u32), src);
                    }
                }
            }
        }

        if show_wireframe {
            draw_line(canvas, a, b, Rgba([0, 235, 160, 180]));
            draw_line(canvas, b, c, Rgba([0, 235, 160, 180]));
            draw_line(canvas, c, a, Rgba([0, 235, 160, 180]));
        }
    }
}

fn alpha_blend(dst: &mut Rgba<u8>, src: Rgba<u8>) {
    let sa = src[3] as f32 / 255.0;
    let inv = 1.0 - sa;
    dst[0] = (src[0] as f32 * sa + dst[0] as f32 * inv).round() as u8;
    dst[1] = (src[1] as f32 * sa + dst[1] as f32 * inv).round() as u8;
    dst[2] = (src[2] as f32 * sa + dst[2] as f32 * inv).round() as u8;
    dst[3] = 255;
}

fn draw_line(img: &mut RgbaImage, p0: [f32; 2], p1: [f32; 2], color: Rgba<u8>) {
    let mut x0 = p0[0].round() as i32;
    let mut y0 = p0[1].round() as i32;
    let x1 = p1[0].round() as i32;
    let y1 = p1[1].round() as i32;
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        if x0 >= 0 && y0 >= 0 && x0 < img.width() as i32 && y0 < img.height() as i32 {
            alpha_blend(img.get_pixel_mut(x0 as u32, y0 as u32), color);
        }
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

fn draw_cross(img: &mut RgbaImage, cx: i32, cy: i32) {
    let c = Rgba([255, 80, 80, 255]);
    for d in -4..=4 {
        if cx + d >= 0 && cx + d < img.width() as i32 && cy >= 0 && cy < img.height() as i32 {
            img.put_pixel((cx + d) as u32, cy as u32, c);
        }
        if cx >= 0 && cx < img.width() as i32 && cy + d >= 0 && cy + d < img.height() as i32 {
            img.put_pixel(cx as u32, (cy + d) as u32, c);
        }
    }
}
