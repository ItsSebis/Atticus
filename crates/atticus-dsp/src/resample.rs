//! Band-limited (windowed-sinc) interpolation and resampling, used for clock-drift
//! compensation and sub-sample peak location.

use std::f64::consts::PI;

/// Kaiser-windowed sinc interpolator. The kernel is tabulated for speed.
#[derive(Debug, Clone)]
pub struct Resampler {
    half_width: usize,
    table: Vec<f64>,
}

/// Table points per zero crossing; linear interpolation in the table keeps the kernel error
/// around 1e-6.
const OVERSAMPLE: usize = 1024;

/// Modified Bessel function I0 by its power series.
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..60 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-17 * sum {
            break;
        }
    }
    sum
}

impl Default for Resampler {
    /// 32 zero crossings per side, Kaiser β = 8.6 (stop-band ≈ −90 dB).
    fn default() -> Self {
        Self::new(32, 8.6)
    }
}

impl Resampler {
    pub fn new(half_width: usize, beta: f64) -> Self {
        let half_width = half_width.max(1);
        let n = half_width * OVERSAMPLE;
        let i0b = bessel_i0(beta);
        let table = (0..=n + 1)
            .map(|i| {
                let d = i as f64 / OVERSAMPLE as f64;
                if d >= half_width as f64 {
                    return 0.0;
                }
                let u = d / half_width as f64;
                let sinc = if d == 0.0 {
                    1.0
                } else {
                    (PI * d).sin() / (PI * d)
                };
                sinc * bessel_i0(beta * (1.0 - u * u).sqrt()) / i0b
            })
            .collect();
        Self { half_width, table }
    }

    /// Kernel value at distance `d` (in samples, at cutoff = Nyquist).
    fn kernel(&self, d: f64) -> f64 {
        let x = d.abs() * OVERSAMPLE as f64;
        let i = x.floor() as usize;
        if i + 1 >= self.table.len() {
            return 0.0;
        }
        let t = x - i as f64;
        self.table[i] * (1.0 - t) + self.table[i + 1] * t
    }

    /// Band-limited value of `x` at fractional index `t`, with relative cutoff `c` ≤ 1
    /// (1 = Nyquist). Samples outside `x` count as zero.
    fn value_at_with_cutoff(&self, x: &[f64], t: f64, c: f64) -> f64 {
        let reach = (self.half_width as f64 / c).ceil() as i64;
        let center = t.floor() as i64;
        let lo = (center - reach + 1).max(0);
        let hi = (center + reach).min(x.len() as i64 - 1);
        let mut acc = 0.0;
        for n in lo..=hi {
            acc += x[n as usize] * c * self.kernel(c * (t - n as f64));
        }
        acc
    }

    /// Band-limited value of `x` at fractional index `t`.
    pub fn value_at(&self, x: &[f64], t: f64) -> f64 {
        self.value_at_with_cutoff(x, t, 1.0)
    }

    /// Read `x` at indices 0, step, 2·step, …: out[m] = x(m · step). To undo a capture clock
    /// that ran fast by `eps` (events spaced D·(1+eps) instead of D), use step = 1 + eps.
    pub fn resample(&self, x: &[f64], step: f64) -> Vec<f64> {
        if x.is_empty() || step.is_nan() || step <= 0.0 {
            return Vec::new();
        }
        // Lower the cutoff when decimating to avoid aliasing.
        let c = if step > 1.0 { 1.0 / step } else { 1.0 };
        let n_out = ((x.len() - 1) as f64 / step).floor() as usize + 1;
        (0..n_out)
            .map(|m| self.value_at_with_cutoff(x, m as f64 * step, c))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;

    #[test]
    fn interpolates_integer_points_exactly() {
        let x: Vec<f64> = (0..100).map(|i| (i as f64 * 0.3).sin()).collect();
        let r = Resampler::default();
        for i in 40..60 {
            assert_abs_diff_eq!(r.value_at(&x, i as f64), x[i], epsilon = 1e-9);
        }
    }

    #[test]
    fn interpolates_a_band_limited_sine_between_samples() {
        // 0.2 of the sample rate, well inside the band; check far from the edges.
        let w = 2.0 * PI * 0.2;
        let x: Vec<f64> = (0..400).map(|i| (w * i as f64).sin()).collect();
        let r = Resampler::default();
        for k in 0..50 {
            let t = 150.0 + k as f64 * 1.37;
            assert_abs_diff_eq!(r.value_at(&x, t), (w * t).sin(), epsilon = 1e-4);
        }
    }

    #[test]
    fn resample_stretches_time() {
        let w = 2.0 * PI * 0.05;
        let x: Vec<f64> = (0..2000).map(|i| (w * i as f64).sin()).collect();
        let step = 1.001;
        let y = Resampler::default().resample(&x, step);
        for (m, v) in y.iter().enumerate().take(1500).skip(500) {
            assert_abs_diff_eq!(*v, (w * m as f64 * step).sin(), epsilon = 1e-4);
        }
    }
}
