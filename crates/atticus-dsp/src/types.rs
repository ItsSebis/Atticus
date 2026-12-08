//! Core data types (PLAN.md §1).

use std::f64::consts::PI;

use num_complex::Complex64;

use crate::error::{DspError, invalid};
use crate::fft;

/// Frequency response on an arbitrary, strictly increasing frequency grid (usually log-spaced).
#[derive(Debug, Clone, PartialEq)]
pub struct FreqResponse {
    pub freqs: Vec<f64>,
    pub values: Vec<Complex64>,
}

/// Impulse response with its sample rate and the index of the reference t = 0.
#[derive(Debug, Clone, PartialEq)]
pub struct ImpulseResponse {
    pub samples: Vec<f64>,
    pub sample_rate_hz: f64,
    pub t0_index: usize,
}

/// Log-spaced grid anchored at 1 kHz (1 kHz is on the grid when in range), with
/// `points_per_octave` points per octave, covering [f_min, f_max].
pub fn log_grid(f_min: f64, f_max: f64, points_per_octave: u32) -> Vec<f64> {
    let ppo = f64::from(points_per_octave.max(1));
    if !(f_min > 0.0 && f_max >= f_min) {
        return Vec::new();
    }
    // Rounding guards against values like 287.9999999 when f_min is itself on the grid.
    let k_min = (ppo * (f_min / 1000.0).log2() - 1e-9).ceil() as i64;
    let k_max = (ppo * (f_max / 1000.0).log2() + 1e-9).floor() as i64;
    (k_min..=k_max)
        .map(|k| 1000.0 * 2f64.powf(k as f64 / ppo))
        .collect()
}

/// Unwrap a phase sequence in radians so that consecutive values differ by less than π.
pub fn unwrap_phase(phase_rad: &[f64]) -> Vec<f64> {
    let mut out = Vec::with_capacity(phase_rad.len());
    let mut offset = 0.0;
    let mut prev: Option<f64> = None;
    for &p in phase_rad {
        if let Some(q) = prev {
            let d = p - q;
            offset -= (d / (2.0 * PI)).round() * 2.0 * PI;
        }
        out.push(p + offset);
        prev = Some(p);
    }
    out
}

/// Index i with xs[i] <= x <= xs[i+1] for a strictly increasing xs, or None outside.
fn bracket(xs: &[f64], x: f64) -> Option<usize> {
    let n = xs.len();
    if n < 2 || x < xs[0] || x > xs[n - 1] {
        return None;
    }
    let i = xs.partition_point(|&v| v <= x);
    Some(i.saturating_sub(1).min(n - 2))
}

impl FreqResponse {
    /// Magnitude in dB (20·log10|H|).
    pub fn magnitude_db(&self) -> Vec<f64> {
        self.values
            .iter()
            .map(|v| 20.0 * v.norm().log10())
            .collect()
    }

    /// Wrapped phase in degrees, (−180, 180].
    pub fn phase_deg(&self) -> Vec<f64> {
        self.values.iter().map(|v| v.arg().to_degrees()).collect()
    }

    /// Build from magnitude in dB and phase in degrees.
    pub fn from_db_deg(freqs: Vec<f64>, mag_db: &[f64], phase_deg: &[f64]) -> Self {
        let values = mag_db
            .iter()
            .zip(phase_deg)
            .map(|(m, p)| Complex64::from_polar(10f64.powf(m / 20.0), p.to_radians()))
            .collect();
        Self { freqs, values }
    }

    /// Like `interpolate`, but `freqs` may lie outside the data. Outside, the dB slope of the
    /// outermost third of an octave continues if it is a roll-off (never rising away from the
    /// data, so flat data stays flat) and the phase is held. Display and merge grade: keep
    /// fitting or optimising bands inside the measured range.
    pub fn interpolate_extended(&self, freqs: &[f64]) -> Result<FreqResponse, DspError> {
        let n = self.freqs.len();
        if n < 2 || self.values.len() != n {
            return invalid("need at least two points with matching lengths");
        }
        let f = &self.freqs;
        let db = self.magnitude_db();
        let ph = unwrap_phase(&self.values.iter().map(|v| v.arg()).collect::<Vec<_>>());
        let third = 2f64.powf(1.0 / 3.0);
        let lo_end = f.partition_point(|&x| x < f[0] * third).clamp(1, n - 1);
        let hi_start = f
            .partition_point(|&x| x <= f[n - 1] / third)
            .clamp(1, n - 1)
            - 1;
        let slope = |a: usize, b: usize| {
            let oct = (f[b] / f[a]).log2();
            if oct > 0.0 {
                (db[b] - db[a]) / oct
            } else {
                0.0
            }
        };
        let lo_slope = slope(0, lo_end).max(0.0);
        let hi_slope = slope(hi_start, n - 1).min(0.0);
        let values = freqs
            .iter()
            .map(|&x| {
                let (d, p) = if x < f[0] {
                    (db[0] + lo_slope * (x / f[0]).log2(), ph[0])
                } else if x > f[n - 1] {
                    (db[n - 1] + hi_slope * (x / f[n - 1]).log2(), ph[n - 1])
                } else {
                    let i = f.partition_point(|&v| v <= x).clamp(1, n - 1) - 1;
                    let t = (x / f[i]).ln() / (f[i + 1] / f[i]).ln();
                    (
                        db[i] + t * (db[i + 1] - db[i]),
                        ph[i] + t * (ph[i + 1] - ph[i]),
                    )
                };
                Complex64::from_polar(10f64.powf(d / 20.0), p)
            })
            .collect();
        Ok(FreqResponse {
            freqs: freqs.to_vec(),
            values,
        })
    }

    /// Interpolate onto `freqs`: magnitude in dB and unwrapped phase, both linear in log f.
    /// Every target frequency must lie within this response's range.
    pub fn interpolate(&self, freqs: &[f64]) -> Result<FreqResponse, DspError> {
        if self.freqs.len() != self.values.len() || self.freqs.len() < 2 {
            return invalid("need at least two points with matching lengths");
        }
        let mag = self.magnitude_db();
        let ph = unwrap_phase(&self.values.iter().map(|v| v.arg()).collect::<Vec<_>>());
        let logf: Vec<f64> = self.freqs.iter().map(|f| f.ln()).collect();
        let mut values = Vec::with_capacity(freqs.len());
        for &f in freqs {
            let Some(i) = bracket(&self.freqs, f) else {
                return invalid(format!(
                    "{f} Hz is outside {}–{} Hz",
                    self.freqs[0],
                    self.freqs[self.freqs.len() - 1]
                ));
            };
            let t = (f.ln() - logf[i]) / (logf[i + 1] - logf[i]);
            let m = mag[i] + t * (mag[i + 1] - mag[i]);
            let p = ph[i] + t * (ph[i + 1] - ph[i]);
            values.push(Complex64::from_polar(10f64.powf(m / 20.0), p));
        }
        Ok(FreqResponse {
            freqs: freqs.to_vec(),
            values,
        })
    }
}

impl ImpulseResponse {
    /// FFT of the IR zero-padded to `n_fft`, with phase referenced to `t0_index`.
    /// Returns bins 1..=n_fft/2 (DC is left out so the result works on a log axis).
    pub fn frequency_response(&self, n_fft: usize) -> Result<FreqResponse, DspError> {
        if n_fft < 2 || !n_fft.is_multiple_of(2) {
            return invalid("n_fft must be even and ≥ 2");
        }
        if self.samples.len() > n_fft {
            return Err(DspError::TooLong {
                len: self.samples.len(),
                max: n_fft,
            });
        }
        if self.sample_rate_hz <= 0.0 {
            return invalid("sample rate must be > 0");
        }
        let spec = fft::forward(&self.samples, n_fft);
        let n = n_fft as f64;
        let t0 = self.t0_index as f64;
        let (freqs, values) = spec
            .iter()
            .enumerate()
            .skip(1)
            .map(|(k, v)| {
                let k = k as f64;
                let shift = Complex64::from_polar(1.0, 2.0 * PI * k * t0 / n);
                (k * self.sample_rate_hz / n, v * shift)
            })
            .unzip();
        Ok(FreqResponse { freqs, values })
    }

    /// Keep [start_s, end_s] around t0 (seconds, relative to t0; start may be negative), with
    /// half-Hann tapers of `taper_in_s` and `taper_out_s` inside the edges. Everything
    /// outside is zeroed; length and t0 are unchanged.
    pub fn gated(
        &self,
        start_s: f64,
        end_s: f64,
        taper_in_s: f64,
        taper_out_s: f64,
    ) -> Result<ImpulseResponse, DspError> {
        if end_s.is_nan()
            || start_s.is_nan()
            || end_s <= start_s
            || taper_in_s < 0.0
            || taper_out_s < 0.0
        {
            return invalid("gate needs end > start and non-negative tapers");
        }
        if taper_in_s + taper_out_s > end_s - start_s {
            return invalid("tapers are longer than the gate");
        }
        let fs = self.sample_rate_hz;
        let t0 = self.t0_index as f64;
        let samples = self
            .samples
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let t = (i as f64 - t0) / fs;
                v * crate::window::gate_weight(t, start_s, end_s, taper_in_s, taper_out_s)
            })
            .collect();
        Ok(ImpulseResponse {
            samples,
            sample_rate_hz: fs,
            t0_index: self.t0_index,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;

    #[test]
    fn log_grid_is_anchored_at_1khz() {
        let g = log_grid(10.0, 24_000.0, 96);
        assert!(g.contains(&1000.0));
        assert!(g[0] >= 10.0 && *g.last().unwrap() <= 24_000.0);
        let r = g[1] / g[0];
        assert_abs_diff_eq!(r, 2f64.powf(1.0 / 96.0), epsilon = 1e-12);
        // k from ceil(96·log2(0.01)) = −637 to floor(96·log2(24)) = 440.
        assert_eq!(g.len(), 1078);
    }

    #[test]
    fn unwrap_removes_jumps() {
        let wrapped = [3.0, -3.0, -2.9, 3.1];
        let u = unwrap_phase(&wrapped);
        assert_abs_diff_eq!(u[1], -3.0 + 2.0 * PI, epsilon = 1e-12);
        for w in u.windows(2) {
            assert!((w[1] - w[0]).abs() < PI);
        }
    }

    #[test]
    fn interpolate_hits_known_points_and_rejects_out_of_range() {
        let fr = FreqResponse::from_db_deg(vec![100.0, 1000.0], &[0.0, 20.0], &[0.0, 90.0]);
        let mid = fr.interpolate(&[100f64.sqrt() * 1000f64.sqrt()]).unwrap();
        assert_abs_diff_eq!(mid.magnitude_db()[0], 10.0, epsilon = 1e-9);
        assert_abs_diff_eq!(mid.phase_deg()[0], 45.0, epsilon = 1e-9);
        assert!(fr.interpolate(&[50.0]).is_err());
    }

    #[test]
    fn frequency_response_references_phase_to_t0() {
        // Impulse at index 10 with t0 = 10 → zero phase everywhere.
        let mut s = vec![0.0; 64];
        s[10] = 1.0;
        let ir = ImpulseResponse {
            samples: s,
            sample_rate_hz: 48_000.0,
            t0_index: 10,
        };
        let fr = ir.frequency_response(64).unwrap();
        assert_eq!(fr.freqs.len(), 32);
        for v in &fr.values {
            assert_abs_diff_eq!(v.re, 1.0, epsilon = 1e-12);
            assert_abs_diff_eq!(v.im, 0.0, epsilon = 1e-12);
        }
    }

    #[test]
    fn gate_zeroes_outside_and_keeps_inside() {
        let ir = ImpulseResponse {
            samples: vec![1.0; 100],
            sample_rate_hz: 1000.0,
            t0_index: 20,
        };
        // Gate −5 ms … +30 ms around t0 (index 15 … 50), no tapers.
        let g = ir.gated(-0.005, 0.030, 0.0, 0.0).unwrap();
        assert_eq!(g.samples[14], 0.0);
        assert_eq!(g.samples[15], 1.0);
        assert_eq!(g.samples[50], 1.0);
        assert_eq!(g.samples[51], 0.0);
        assert!(ir.gated(0.01, 0.0, 0.0, 0.0).is_err());
    }
}
