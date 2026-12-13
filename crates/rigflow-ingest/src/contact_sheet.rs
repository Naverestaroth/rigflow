use image::{imageops::FilterType, Rgba, RgbaImage};
use rigflow_core::LayerEntry;

const TILE_W: u32 = 220;
const TILE_IMG_H: u32 = 180;
const LABEL_H: u32 = 34;
const TILE_H: u32 = TILE_IMG_H + LABEL_H;
const PAD: u32 = 12;

/// Renders a debug contact sheet PNG containing thumbnails and labels for every extracted layer.
pub fn render_contact_sheet(items: &[(&LayerEntry, RgbaImage)]) -> RgbaImage {
    if items.is_empty() {
        return RgbaImage::from_pixel(256, 64, Rgba([30, 30, 36, 255]));
    }

    let cols = (items.len() as f32).sqrt().ceil().max(1.0) as u32;
    let rows = (items.len() as u32).div_ceil(cols);

    let sheet_w = PAD + cols * (TILE_W + PAD);
    let sheet_h = PAD + rows * (TILE_H + PAD);
    let mut sheet = RgbaImage::from_pixel(sheet_w, sheet_h, Rgba([24, 24, 30, 255]));

    for (idx, (entry, img)) in items.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let ox = PAD + col * (TILE_W + PAD);
        let oy = PAD + row * (TILE_H + PAD);

        // Checkerboard background for the image area
        draw_checkerboard(&mut sheet, ox, oy, TILE_W, TILE_IMG_H);

        // Aspect-preserving resize inside the tile
        let (iw, ih) = img.dimensions();
        if iw > 0 && ih > 0 {
            let scale = ((TILE_W - 8) as f32 / iw as f32)
                .min((TILE_IMG_H - 8) as f32 / ih as f32)
                .min(2.0);
            let rw = ((iw as f32) * scale).round().max(1.0) as u32;
            let rh = ((ih as f32) * scale).round().max(1.0) as u32;
            let resized = image::imageops::resize(img, rw, rh, FilterType::Triangle);
            let dx = ox + (TILE_W - rw) / 2;
            let dy = oy + (TILE_IMG_H - rh) / 2;
            alpha_blit(&mut sheet, &resized, dx, dy);
        }

        // Label bar
        fill_rect(
            &mut sheet,
            ox,
            oy + TILE_IMG_H,
            TILE_W,
            LABEL_H,
            Rgba([38, 38, 48, 255]),
        );

        let line1 = format!("#{:02} {}", entry.draw_order, entry.id);
        let line2 = format!(
            "[{}] {}x{}",
            entry.tag,
            entry.bbox[2] - entry.bbox[0],
            entry.bbox[3] - entry.bbox[1]
        );
        draw_text(
            &mut sheet,
            &line1,
            ox + 6,
            oy + TILE_IMG_H + 5,
            Rgba([240, 240, 245, 255]),
        );
        draw_text(
            &mut sheet,
            &line2,
            ox + 6,
            oy + TILE_IMG_H + 18,
            Rgba([160, 200, 255, 255]),
        );
    }

    sheet
}

fn draw_checkerboard(dst: &mut RgbaImage, ox: u32, oy: u32, w: u32, h: u32) {
    let c1 = Rgba([58, 58, 66, 255]);
    let c2 = Rgba([72, 72, 82, 255]);
    for y in 0..h {
        for x in 0..w {
            let color = if ((x / 8) + (y / 8)) % 2 == 0 { c1 } else { c2 };
            dst.put_pixel(ox + x, oy + y, color);
        }
    }
}

fn fill_rect(dst: &mut RgbaImage, ox: u32, oy: u32, w: u32, h: u32, color: Rgba<u8>) {
    for y in 0..h {
        for x in 0..w {
            dst.put_pixel(ox + x, oy + y, color);
        }
    }
}

fn alpha_blit(dst: &mut RgbaImage, src: &RgbaImage, ox: u32, oy: u32) {
    let (sw, sh) = src.dimensions();
    let (dw, dh) = dst.dimensions();
    for y in 0..sh {
        let ty = oy + y;
        if ty >= dh {
            continue;
        }
        for x in 0..sw {
            let tx = ox + x;
            if tx >= dw {
                continue;
            }
            let sp = src.get_pixel(x, y);
            let sa = sp[3] as f32 / 255.0;
            if sa <= 0.0 {
                continue;
            }
            let dp = dst.get_pixel(tx, ty);
            let inv = 1.0 - sa;
            let out = Rgba([
                (sp[0] as f32 * sa + dp[0] as f32 * inv).round() as u8,
                (sp[1] as f32 * sa + dp[1] as f32 * inv).round() as u8,
                (sp[2] as f32 * sa + dp[2] as f32 * inv).round() as u8,
                255,
            ]);
            dst.put_pixel(tx, ty, out);
        }
    }
}

/// Minimal 5x7 uppercase/ASCII bitmap font so contact sheet works with zero external font files.
fn draw_text(dst: &mut RgbaImage, text: &str, ox: u32, oy: u32, color: Rgba<u8>) {
    let (dw, dh) = dst.dimensions();
    let mut cx = ox;
    for ch in text.chars().take(34) {
        let glyph = glyph_5x7(ch.to_ascii_uppercase());
        for (row, bits) in glyph.iter().enumerate() {
            let ty = oy + row as u32;
            if ty >= dh {
                continue;
            }
            for col in 0..5u32 {
                if (bits >> (4 - col)) & 1 == 1 {
                    let tx = cx + col;
                    if tx < dw {
                        dst.put_pixel(tx, ty, color);
                    }
                }
            }
        }
        cx += 6;
    }
}

fn glyph_5x7(c: char) -> [u8; 7] {
    match c {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '#' => [0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ' ' => [0b00000; 7],
        _ => [0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100],
    }
}
