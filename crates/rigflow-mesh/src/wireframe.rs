use crate::types::LayerMesh;
use image::{Rgba, RgbaImage};

/// Renders a debug wireframe overlay on top of the layer's RGBA texture.
pub fn render_wireframe_overlay(texture: &RgbaImage, mesh: &LayerMesh) -> RgbaImage {
    let mut canvas = texture.clone();
    let edge_color = Rgba([0, 235, 160, 220]);
    let vert_color = Rgba([255, 70, 90, 255]);

    for tri in mesh.indices.chunks_exact(3) {
        let a = mesh.vertices[tri[0] as usize];
        let b = mesh.vertices[tri[1] as usize];
        let c = mesh.vertices[tri[2] as usize];
        draw_line(&mut canvas, a, b, edge_color);
        draw_line(&mut canvas, b, c, edge_color);
        draw_line(&mut canvas, c, a, edge_color);
    }

    for &[vx, vy] in &mesh.vertices {
        draw_dot(&mut canvas, vx.round() as i32, vy.round() as i32, vert_color);
    }

    canvas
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
        blend_pixel(img, x0, y0, color);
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

fn draw_dot(img: &mut RgbaImage, cx: i32, cy: i32, color: Rgba<u8>) {
    for dy in -1..=1 {
        for dx in -1..=1 {
            blend_pixel(img, cx + dx, cy + dy, color);
        }
    }
}

fn blend_pixel(img: &mut RgbaImage, x: i32, y: i32, src: Rgba<u8>) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let dst = img.get_pixel_mut(x as u32, y as u32);
    let sa = src[3] as f32 / 255.0;
    let inv = 1.0 - sa;
    dst[0] = (src[0] as f32 * sa + dst[0] as f32 * inv).round() as u8;
    dst[1] = (src[1] as f32 * sa + dst[1] as f32 * inv).round() as u8;
    dst[2] = (src[2] as f32 * sa + dst[2] as f32 * inv).round() as u8;
    dst[3] = dst[3].max(src[3]);
}
