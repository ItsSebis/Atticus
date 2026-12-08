//! Impulse response from a recorded sweep (docs/decisions/002-regularised-spectral-deconvolution.md).

use std::f64::consts::PI;

use num_complex::Complex64;

use crate::error::{DspError, invalid};
use crate::fft;
use crate::sweep::LogSweep;
use crate::types::ImpulseResponse;

/// Precomputed inverse filter for one sweep and a maximum recording length.
#[derive(Debug, Clone)]
pub struct Deconvolver {
    n_fft: usize,
    max_recording_len: usize,
    inverse: Vec<Complex64>,
    sample_rate_hz: f64,
    max_pre_roll: usize,
}

/// Band weight: 1 in [f1, f2]; half-Hann taper to 0 over two octaves below f1 and half an
/// octave above f2. The wide, soft low edge keeps the zero-phase kernel's pre-t0 ringing
/// short (ADR 002 lists the measured trade-off).
fn band_weight(f: f64, f1: f64, f2: f64) -> f64 {
    let rise = |u: f64| 0.5 - 0.5 * (PI * u.clamp(0.0, 1.0)).cos();
    if f < f1 {
        let lo = f1 / 4.0;
        rise((f - lo) / (f1 - lo))
    } else if f > f2 {
        let hi = f2 * 2f64.sqrt();
        rise((hi - f) / (hi - f2))
    } else {
        1.0
    }
}

impl Deconvolver {
    /// Build the inverse filter for `sweep` and recordings up to `max_recording_len` samples.
    pub fn new(sweep: &LogSweep, max_recording_len: usize) -> Result<Self, DspError> {
        let x = sweep.generate();
        if x.is_empty() || max_recording_len == 0 {
            return invalid("empty sweep or recording length");
        }
        // Linear (not circular) convolution needs n ≥ recording + sweep length.
        let n_fft = (max_recording_len + x.len()).next_power_of_two();
        let spec = fft::forward(&x, n_fft);
        let max_power = spec.iter().map(|v| v.norm_sqr()).fold(0.0, f64::max);
        let eps = 1e-12 * max_power;
        let fs = sweep.sample_rate_hz;
        let inverse = spec
            .iter()
            .enumerate()
            .map(|(k, v)| {
                let f = k as f64 * fs / n_fft as f64;
                v.conj() / (v.norm_sqr() + eps) * band_weight(f, sweep.f1_hz, sweep.f2_hz)
            })
            .collect();
        let max_pre_roll = (0.5 * sweep.harmonic_offset_s(2) * fs).floor() as usize;
        Ok(Self {
            n_fft,
            max_recording_len,
            inverse,
            sample_rate_hz: fs,
            max_pre_roll,
        })
    }

    /// Largest pre-roll (samples before t0) that stays clear of the 2nd-harmonic IR:
    /// half the 2nd-harmonic offset.
    pub fn max_pre_roll(&self) -> usize {
        self.max_pre_roll
    }

    /// Deconvolve `recorded`. The result has `pre_roll` samples before t0 (index 0 of the
    /// recording) and `len` samples from t0 on; `t0_index == pre_roll`.
    pub fn impulse_response(
        &self,
        recorded: &[f64],
        pre_roll: usize,
        len: usize,
    ) -> Result<ImpulseResponse, DspError> {
        if recorded.len() > self.max_recording_len {
            return Err(DspError::TooLong {
                len: recorded.len(),
                max: self.max_recording_len,
            });
        }
        if pre_roll + len > self.n_fft {
            return invalid("pre_roll + len exceeds the FFT size");
        }
        let spec = fft::forward(recorded, self.n_fft);
        let h_spec: Vec<Complex64> = spec.iter().zip(&self.inverse).map(|(r, i)| r * i).collect();
        let h = fft::inverse(&h_spec, self.n_fft);
        let mut samples = Vec::with_capacity(pre_roll + len);
        samples.extend_from_slice(&h[self.n_fft - pre_roll..]);
        samples.extend_from_slice(&h[..len]);
        Ok(ImpulseResponse {
            samples,
            sample_rate_hz: self.sample_rate_hz,
            t0_index: pre_roll,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_weight_shape() {
        assert_eq!(band_weight(100.0, 100.0, 1000.0), 1.0);
        assert_eq!(band_weight(1000.0, 100.0, 1000.0), 1.0);
        assert_eq!(band_weight(25.0, 100.0, 1000.0), 0.0);
        assert_eq!(band_weight(2000.0, 100.0, 1000.0), 0.0);
        let mid = band_weight(50.0, 100.0, 1000.0);
        assert!(mid > 0.0 && mid < 1.0);
    }

    #[test]
    fn rejects_too_long_recordings() {
        let s = LogSweep::new(20.0, 20_000.0, 0.1, 48_000.0).unwrap();
        let d = Deconvolver::new(&s, 1000).unwrap();
        assert!(matches!(
            d.impulse_response(&vec![0.0; 1001], 0, 10),
            Err(DspError::TooLong { .. })
        ));
    }
}
