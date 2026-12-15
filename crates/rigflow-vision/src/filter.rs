use std::f32::consts::PI;

/// One-Euro adaptive low-pass filter for smoothing noisy face/webcam tracking signals.
#[derive(Debug, Clone)]
pub struct OneEuroFilter {
    pub min_cutoff: f32,
    pub beta: f32,
    pub d_cutoff: f32,
    prev_x: Option<f32>,
    prev_dx: f32,
    prev_t: Option<f32>,
}

impl OneEuroFilter {
    pub fn new(min_cutoff: f32, beta: f32, d_cutoff: f32) -> Self {
        Self {
            min_cutoff,
            beta,
            d_cutoff,
            prev_x: None,
            prev_dx: 0.0,
            prev_t: None,
        }
    }

    pub fn filter(&mut self, x: f32, t_sec: f32) -> f32 {
        let (Some(px), Some(pt)) = (self.prev_x, self.prev_t) else {
            self.prev_x = Some(x);
            self.prev_dx = 0.0;
            self.prev_t = Some(t_sec);
            return x;
        };

        let dt = (t_sec - pt).max(1e-4);
        let dx = (x - px) / dt;
        let alpha_d = smoothing_factor(dt, self.d_cutoff);
        let edx = exponential_smoothing(alpha_d, dx, self.prev_dx);

        let cutoff = self.min_cutoff + self.beta * edx.abs();
        let alpha = smoothing_factor(dt, cutoff);
        let ex = exponential_smoothing(alpha, x, px);

        self.prev_x = Some(ex);
        self.prev_dx = edx;
        self.prev_t = Some(t_sec);
        ex
    }
}

#[inline]
fn smoothing_factor(dt: f32, cutoff: f32) -> f32 {
    let r = 2.0 * PI * cutoff * dt;
    r / (r + 1.0)
}

#[inline]
fn exponential_smoothing(alpha: f32, x: f32, prev_x: f32) -> f32 {
    alpha * x + (1.0 - alpha) * prev_x
}
