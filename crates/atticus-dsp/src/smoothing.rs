//! Fractional-octave smoothing.
//!
//! - `Power`: rms of |H| over the window; the phase is left unsmoothed. Use for display
//!   (CLAUDE.md).
//! - `Complex`: mean of the complex values. Smears phase and partly cancels magnitude; only
//!   for special cases. The crossover simulator uses unsmoothed data.
//!
//! The window around f is [f·2^(−1/2n), f·2^(1/2n)] for 1/n octave. Every point inside
//! counts equally, so on a uniform FFT grid this is a linear-frequency average.

use num_complex::Complex64;

use crate::error::{DspError, invalid};
use crate::types::FreqResponse;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmoothingMode {
    Power,
    Complex,
}

/// Smooth to 1/`n` octave (n = 3, 6, 12, 24, 48 …).
pub fn smooth(resp: &FreqResponse, n: u32, mode: SmoothingMode) -> Result<FreqResponse, DspError> {
    if n == 0 {
        return invalid("smoothing fraction must be ≥ 1");
    }
    if resp.freqs.len() != resp.values.len() {
        return invalid("freqs and values differ in length");
    }
    let half = 2f64.powf(1.0 / (2.0 * f64::from(n)));
    // Prefix sums make every window O(1).
    let mut pow = vec![0.0; resp.values.len() + 1];
    let mut cpx = vec![Complex64::new(0.0, 0.0); resp.values.len() + 1];
    for (i, v) in resp.values.iter().enumerate() {
        pow[i + 1] = pow[i] + v.norm_sqr();
        cpx[i + 1] = cpx[i] + v;
    }
    let values = resp
        .freqs
        .iter()
        .zip(&resp.values)
        .map(|(&f, &v)| {
            let lo = resp.freqs.partition_point(|&x| x < f / half);
            let hi = resp.freqs.partition_point(|&x| x <= f * half);
            let count = (hi - lo).max(1) as f64;
            match mode {
                SmoothingMode::Power => {
                    let rms = ((pow[hi] - pow[lo]) / count).sqrt();
                    let arg = v.arg();
                    Complex64::from_polar(rms, arg)
                }
                SmoothingMode::Complex => (cpx[hi] - cpx[lo]) / count,
            }
        })
        .collect();
    Ok(FreqResponse {
        freqs: resp.freqs.clone(),
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;

    fn uniform(values: Vec<Complex64>) -> FreqResponse {
        let freqs = (1..=values.len()).map(|k| k as f64 * 10.0).collect();
        FreqResponse { freqs, values }
    }

    #[test]
    fn constant_stays_constant() {
        let r = uniform(vec![Complex64::new(2.0, 1.0); 500]);
        for mode in [SmoothingMode::Power, SmoothingMode::Complex] {
            for v in smooth(&r, 3, mode).unwrap().values {
                assert_abs_diff_eq!(v.re, 2.0, epsilon = 1e-12);
                assert_abs_diff_eq!(v.im, 1.0, epsilon = 1e-12);
            }
        }
    }

    #[test]
    fn power_smoothing_of_fine_ripple_gives_rms() {
        // |H|² alternates 1 and 3 → mean power 2 → |H| = √2 once the window holds many points.
        let vals = (0..2000)
            .map(|i| Complex64::new(if i % 2 == 0 { 1.0 } else { 3f64.sqrt() }, 0.0))
            .collect();
        let s = smooth(&uniform(vals), 3, SmoothingMode::Power).unwrap();
        for v in &s.values[1000..1900] {
            assert_abs_diff_eq!(v.norm(), 2f64.sqrt(), epsilon = 2e-3);
        }
    }

    #[test]
    fn window_width_is_one_nth_octave() {
        // Single spike at 1000 Hz on a 10 Hz grid: with 1/3 octave smoothing, it is visible from
        // 1000/2^(1/6) ≈ 891 Hz to 1000·2^(1/6) ≈ 1122 Hz and not outside.
        let mut vals = vec![Complex64::new(0.0, 0.0); 3000];
        vals[99] = Complex64::new(1.0, 0.0); // 1000 Hz
        let s = smooth(&uniform(vals), 3, SmoothingMode::Power).unwrap();
        let at = |f: f64| s.values[(f / 10.0) as usize - 1].norm();
        assert!(at(900.0) > 0.0 && at(1120.0) > 0.0);
        assert_eq!(at(880.0), 0.0);
        assert_eq!(at(1130.0), 0.0);
    }

    #[test]
    fn rejects_zero_fraction() {
        assert!(
            smooth(
                &uniform(vec![Complex64::new(1.0, 0.0)]),
                0,
                SmoothingMode::Power
            )
            .is_err()
        );
    }
}
