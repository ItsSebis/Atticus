//! Thin wrappers around `realfft` with the normalisation convention used everywhere:
//! forward is unscaled (X[k] = Σ x[n] e^{−j2πkn/N}), inverse divides by N.

use num_complex::Complex64;
use realfft::RealFftPlanner;

/// Forward real FFT of `x`, zero-padded to `n` (n ≥ x.len()). Returns n/2 + 1 bins.
pub(crate) fn forward(x: &[f64], n: usize) -> Vec<Complex64> {
    let mut planner = RealFftPlanner::<f64>::new();
    let r2c = planner.plan_fft_forward(n);
    let mut input = r2c.make_input_vec();
    let m = x.len().min(n);
    input[..m].copy_from_slice(&x[..m]);
    let mut out = r2c.make_output_vec();
    // Lengths come from the plan itself, so this cannot fail.
    let _ = r2c.process(&mut input, &mut out);
    out
}

/// Inverse real FFT of n/2 + 1 bins, scaled by 1/n. The imaginary parts of the DC and
/// Nyquist bins are ignored (they must be zero for a real signal).
pub(crate) fn inverse(spectrum: &[Complex64], n: usize) -> Vec<f64> {
    let mut planner = RealFftPlanner::<f64>::new();
    let c2r = planner.plan_fft_inverse(n);
    let mut input = c2r.make_input_vec();
    let m = input.len();
    input.copy_from_slice(&spectrum[..m]);
    input[0].im = 0.0;
    if n.is_multiple_of(2)
        && let Some(last) = input.last_mut()
    {
        last.im = 0.0;
    }
    let mut out = c2r.make_output_vec();
    let _ = c2r.process(&mut input, &mut out);
    let scale = 1.0 / n as f64;
    out.iter_mut().for_each(|v| *v *= scale);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;

    #[test]
    fn round_trip_is_identity() {
        let x: Vec<f64> = (0..64).map(|i| (i as f64 * 0.37).sin()).collect();
        let back = inverse(&forward(&x, 64), 64);
        for (a, b) in x.iter().zip(&back) {
            assert_abs_diff_eq!(a, b, epsilon = 1e-12);
        }
    }

    #[test]
    fn unit_impulse_has_flat_unit_spectrum() {
        let mut x = vec![0.0; 16];
        x[0] = 1.0;
        for v in forward(&x, 16) {
            assert_abs_diff_eq!(v.re, 1.0, epsilon = 1e-15);
            assert_abs_diff_eq!(v.im, 0.0, epsilon = 1e-15);
        }
    }
}
