//! Minimum phase from magnitude (real-cepstrum method) and excess-delay extraction.

use std::f64::consts::PI;

use num_complex::Complex64;

use crate::error::{DspError, invalid};
use crate::fft;
use crate::types::{FreqResponse, unwrap_phase};

/// Magnitudes are floored at this fraction of their maximum (−200 dB) before the log, so
/// deep notches and roll-offs to zero stay finite.
const FLOOR: f64 = 1e-10;

/// Minimum-phase response from linear magnitudes on a uniform FFT grid: `mag[k]` is bin k
/// of an N-point FFT, k = 0 … N/2 (so N = 2·(len − 1)). Returns the complex min-phase
/// response on the same bins.
pub fn min_phase_uniform(mag: &[f64]) -> Result<Vec<Complex64>, DspError> {
    if mag.len() < 3 {
        return invalid("need at least 3 bins");
    }
    if mag.iter().any(|m| !m.is_finite() || *m < 0.0) {
        return invalid("magnitudes must be finite and ≥ 0");
    }
    let n = 2 * (mag.len() - 1);
    let max = mag.iter().copied().fold(0.0, f64::max);
    if max <= 0.0 {
        return invalid("all magnitudes are zero");
    }
    let floor = max * FLOOR;
    let log_mag: Vec<Complex64> = mag
        .iter()
        .map(|m| Complex64::new(m.max(floor).ln(), 0.0))
        .collect();
    let mut cep = fft::inverse(&log_mag, n);
    // Fold the even cepstrum onto positive quefrencies: the causal part of a min-phase log.
    for (i, c) in cep.iter_mut().enumerate() {
        let w = if i == 0 || i == n / 2 {
            1.0
        } else if i < n / 2 {
            2.0
        } else {
            0.0
        };
        *c *= w;
    }
    Ok(fft::forward(&cep, n).iter().map(|c| c.exp()).collect())
}

/// Settings for `min_phase` on non-uniform grids.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MinPhaseOptions {
    pub n_fft: usize,
    /// Must exceed twice the highest frequency in the response.
    pub sample_rate_hz: f64,
}

impl Default for MinPhaseOptions {
    fn default() -> Self {
        Self {
            n_fft: 65_536,
            sample_rate_hz: 96_000.0,
        }
    }
}

/// Minimum-phase version of `resp` (any increasing grid): same magnitude, min-phase phase.
/// The magnitude is extended flat beyond the measured range: an approximation whose phase
/// error grows near the ends of the data.
pub fn min_phase(resp: &FreqResponse, opts: &MinPhaseOptions) -> Result<FreqResponse, DspError> {
    let n = resp.freqs.len();
    if n < 2 || resp.values.len() != n {
        return invalid("need at least two points with matching lengths");
    }
    if opts.n_fft < 4 || !opts.n_fft.is_multiple_of(2) {
        return invalid("n_fft must be even and ≥ 4");
    }
    if resp.freqs[n - 1] >= opts.sample_rate_hz / 2.0 {
        return invalid("highest frequency must be below sample_rate / 2");
    }
    let mag_db = resp.magnitude_db();
    let logf: Vec<f64> = resp.freqs.iter().map(|f| f.ln()).collect();
    let bins = opts.n_fft / 2 + 1;
    let df = opts.sample_rate_hz / opts.n_fft as f64;
    let uniform: Vec<f64> = (0..bins)
        .map(|k| {
            let f = k as f64 * df;
            let db = if f <= resp.freqs[0] {
                mag_db[0]
            } else if f >= resp.freqs[n - 1] {
                mag_db[n - 1]
            } else {
                let i = resp.freqs.partition_point(|&x| x <= f) - 1;
                let t = (f.ln() - logf[i]) / (logf[i + 1] - logf[i]);
                mag_db[i] + t * (mag_db[i + 1] - mag_db[i])
            };
            10f64.powf(db / 20.0)
        })
        .collect();
    let mp = min_phase_uniform(&uniform)?;
    let phase = unwrap_phase(&mp.iter().map(|v| v.arg()).collect::<Vec<_>>());
    let values = resp
        .freqs
        .iter()
        .zip(&resp.values)
        .map(|(&f, v)| {
            let x = f / df;
            let i = (x.floor() as usize).min(bins - 2);
            let t = x - i as f64;
            let p = phase[i] + t * (phase[i + 1] - phase[i]);
            Complex64::from_polar(v.norm(), p)
        })
        .collect();
    Ok(FreqResponse {
        freqs: resp.freqs.clone(),
        values,
    })
}

/// Excess delay in seconds: the negative slope of the excess phase (measured minus minimum
/// phase) against angular frequency, fitted by least squares over [f_lo, f_hi].
pub fn excess_delay_s(
    measured: &FreqResponse,
    minimum: &FreqResponse,
    f_lo: f64,
    f_hi: f64,
) -> Result<f64, DspError> {
    if measured.freqs != minimum.freqs || measured.values.len() != minimum.values.len() {
        return invalid("responses must share the same grid");
    }
    let excess = unwrap_phase(
        &measured
            .values
            .iter()
            .zip(&minimum.values)
            .map(|(m, p)| (m / p).arg())
            .collect::<Vec<_>>(),
    );
    let pts: Vec<(f64, f64)> = measured
        .freqs
        .iter()
        .zip(&excess)
        .filter(|(f, _)| (f_lo..=f_hi).contains(*f))
        .map(|(f, p)| (2.0 * PI * f, *p))
        .collect();
    if pts.len() < 2 {
        return invalid("fewer than two points in the band");
    }
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
    let sxy: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    Ok(-sxy / sxx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;

    #[test]
    fn flat_magnitude_gives_zero_phase() {
        let mp = min_phase_uniform(&vec![2.0; 513]).unwrap();
        for v in mp {
            assert_abs_diff_eq!(v.norm(), 2.0, epsilon = 1e-12);
            assert_abs_diff_eq!(v.arg(), 0.0, epsilon = 1e-12);
        }
    }

    #[test]
    fn first_order_lowpass_phase() {
        // Discrete one-pole H(z) = 1/(1 − a z⁻¹) is minimum phase; compare against its phase.
        let a: f64 = 0.9;
        let n = 4096;
        let h = |k: usize| {
            let z1 = Complex64::from_polar(1.0, -2.0 * PI * k as f64 / n as f64);
            1.0 / (1.0 - a * z1)
        };
        let mag: Vec<f64> = (0..=n / 2).map(|k| h(k).norm()).collect();
        let mp = min_phase_uniform(&mag).unwrap();
        for (k, v) in mp.iter().enumerate().take(n / 2).skip(1) {
            assert_abs_diff_eq!(v.arg(), h(k).arg(), epsilon = 1e-6);
        }
    }

    #[test]
    fn rejects_bad_input() {
        assert!(min_phase_uniform(&[1.0, 1.0]).is_err());
        assert!(min_phase_uniform(&[1.0, -1.0, 1.0]).is_err());
        assert!(min_phase_uniform(&[0.0, 0.0, 0.0]).is_err());
    }
}
