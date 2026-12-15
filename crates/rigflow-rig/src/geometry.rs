use rigflow_core::{LayerBundle, LayerEntry, Side, Tag};

#[derive(Debug, Clone)]
pub struct EyeGeometry {
    pub center: [f32; 2],
    pub radius: [f32; 2],
    pub eyelid_y: f32,
}

#[derive(Debug, Clone)]
pub struct MouthGeometry {
    pub center: [f32; 2],
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone)]
pub struct RigGeometry {
    pub head_center: [f32; 2],
    pub head_radius: [f32; 2],
    pub neck_pivot: [f32; 2],
    pub eye_l: Option<EyeGeometry>,
    pub eye_r: Option<EyeGeometry>,
    pub mouth: Option<MouthGeometry>,
}

/// Detects facial & head geometry proxies from `LayerBundle` bounding boxes.
pub fn detect_geometry(bundle: &LayerBundle) -> RigGeometry {
    let cw = bundle.source.size[0] as f32;
    let ch = bundle.source.size[1] as f32;

    let head_box = bundle.head_box.unwrap_or_else(|| {
        find_layer_bbox(bundle, Tag::Face, None).unwrap_or([
            (cw * 0.25) as u32,
            (ch * 0.1) as u32,
            (cw * 0.75) as u32,
            (ch * 0.6) as u32,
        ])
    });

    let hx0 = head_box[0] as f32;
    let hy0 = head_box[1] as f32;
    let hx1 = head_box[2] as f32;
    let hy1 = head_box[3] as f32;

    let head_center = [0.5 * (hx0 + hx1), 0.5 * (hy0 + hy1)];
    let head_radius = [0.5 * (hx1 - hx0).max(1.0), 0.5 * (hy1 - hy0).max(1.0)];
    let neck_pivot = [head_center[0], hy1];

    let eye_l = detect_eye(bundle, Side::L);
    let eye_r = detect_eye(bundle, Side::R);
    let mouth = find_layer(bundle, Tag::Mouth, None).map(|l| {
        let [x0, y0, x1, y1] = l.bbox;
        MouthGeometry {
            center: [0.5 * (x0 + x1) as f32, 0.5 * (y0 + y1) as f32],
            width: (x1 - x0) as f32,
            height: (y1 - y0) as f32,
        }
    });

    RigGeometry {
        head_center,
        head_radius,
        neck_pivot,
        eye_l,
        eye_r,
        mouth,
    }
}

fn detect_eye(bundle: &LayerBundle, side: Side) -> Option<EyeGeometry> {
    let eye_ref = find_layer(bundle, Tag::Eyewhite, Some(side))
        .or_else(|| find_layer(bundle, Tag::Irides, Some(side)))
        .or_else(|| find_layer(bundle, Tag::Eyelash, Some(side)))?;
    let [x0, y0, x1, y1] = eye_ref.bbox;
    let lash = find_layer(bundle, Tag::Eyelash, Some(side));
    let eyelid_y = lash
        .map(|l| l.bbox[3] as f32)
        .unwrap_or(y1 as f32);

    Some(EyeGeometry {
        center: [0.5 * (x0 + x1) as f32, 0.5 * (y0 + y1) as f32],
        radius: [
            0.5 * (x1 - x0).max(1) as f32,
            0.5 * (y1 - y0).max(1) as f32,
        ],
        eyelid_y,
    })
}

fn find_layer(bundle: &LayerBundle, tag: Tag, side: Option<Side>) -> Option<&LayerEntry> {
    bundle
        .layers
        .iter()
        .find(|l| l.tag == tag && (side.is_none() || l.side == side))
}

fn find_layer_bbox(bundle: &LayerBundle, tag: Tag, side: Option<Side>) -> Option<[u32; 4]> {
    find_layer(bundle, tag, side).map(|l| l.bbox)
}
