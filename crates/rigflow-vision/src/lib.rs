pub mod filter;

pub use filter::OneEuroFilter;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Normalized tracking observations from webcam / MediaPipe / audio RMS.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackingFrame {
    pub timestamp_sec: f32,
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub head_roll: f32,
    pub eye_blink_l: f32,
    pub eye_blink_r: f32,
    pub gaze_x: f32,
    pub gaze_y: f32,
    pub brow_y_l: f32,
    pub brow_y_r: f32,
    pub mouth_open: f32,
    pub mouth_form: f32,
    /// Optional microphone RMS `[0..1]` for audio-driven lip-sync.
    pub mic_rms: Option<f32>,
}

/// Computes normalized RMS `[0..1]` from PCM f32 audio samples for lip-sync.
pub fn mic_rms_to_mouth_open(samples: &[f32], gain: f32, noise_floor: f32) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    let rms = (sum_sq / samples.len() as f32).sqrt();
    ((rms - noise_floor).max(0.0) * gain).clamp(0.0, 1.0)
}

/// Stateful mapper that smooths `TrackingFrame` signals via `OneEuroFilter` and outputs
/// Inochi2D parameter values keyed by parameter name.
#[derive(Debug, Clone)]
pub struct TrackingMapper {
    filters: HashMap<String, OneEuroFilter>,
}

impl Default for TrackingMapper {
    fn default() -> Self {
        Self::new()
    }
}

impl TrackingMapper {
    pub fn new() -> Self {
        Self {
            filters: HashMap::new(),
        }
    }

    pub fn map_frame(&mut self, frame: &TrackingFrame) -> HashMap<String, [f32; 2]> {
        let t = frame.timestamp_sec;
        let mouth_open = frame
            .mic_rms
            .map(|rms| frame.mouth_open.max(rms))
            .unwrap_or(frame.mouth_open);

        let mut out = HashMap::new();
        out.insert(
            "Head:: Yaw-Pitch".to_string(),
            [
                self.smooth("head_yaw", frame.head_yaw.clamp(-1.0, 1.0), t),
                self.smooth("head_pitch", frame.head_pitch.clamp(-1.0, 1.0), t),
            ],
        );
        out.insert(
            "Head:: Roll".to_string(),
            [self.smooth("head_roll", frame.head_roll.clamp(-1.0, 1.0), t), 0.0],
        );
        out.insert(
            "Eye:: Left:: Blink".to_string(),
            [self.smooth("blink_l", frame.eye_blink_l.clamp(0.0, 1.0), t), 0.0],
        );
        out.insert(
            "Eye:: Right:: Blink".to_string(),
            [self.smooth("blink_r", frame.eye_blink_r.clamp(0.0, 1.0), t), 0.0],
        );
        out.insert(
            "Eye:: Gaze".to_string(),
            [
                self.smooth("gaze_x", frame.gaze_x.clamp(-1.0, 1.0), t),
                self.smooth("gaze_y", frame.gaze_y.clamp(-1.0, 1.0), t),
            ],
        );
        out.insert(
            "Brow:: Left:: Y".to_string(),
            [self.smooth("brow_l", frame.brow_y_l.clamp(-1.0, 1.0), t), 0.0],
        );
        out.insert(
            "Brow:: Right:: Y".to_string(),
            [self.smooth("brow_r", frame.brow_y_r.clamp(-1.0, 1.0), t), 0.0],
        );
        out.insert(
            "Mouth:: Open".to_string(),
            [self.smooth("mouth_open", mouth_open.clamp(0.0, 1.0), t), 0.0],
        );
        out.insert(
            "Mouth:: Form".to_string(),
            [self.smooth("mouth_form", frame.mouth_form.clamp(-1.0, 1.0), t), 0.0],
        );
        out
    }

    fn smooth(&mut self, key: &str, value: f32, t: f32) -> f32 {
        self.filters
            .entry(key.to_string())
            .or_insert_with(|| OneEuroFilter::new(1.2, 0.05, 1.0))
            .filter(value, t)
    }
}
