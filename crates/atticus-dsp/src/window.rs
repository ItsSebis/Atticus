//! Window functions and the gate weighting used by `ImpulseResponse::gated`.

use std::f64::consts::PI;

/// Window shapes for spectral analysis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Window {
    Rectangular,
    Hann,
    /// Flat top with cosine tapers; `alpha` is the tapered fraction (0 = rect, 1 = Hann).
    Tukey {
        alpha: f64,
    },
}

impl Window {
    /// Symmetric window coefficients of length `len`.
    pub fn coefficients(self, len: usize) -> Vec<f64> {
        if len <= 1 {
            return vec![1.0; len];
        }
        let m = (len - 1) as f64;
        (0..len)
            .map(|i| {
                let x = i as f64 / m; // 0 … 1
                match self {
                    Window::Rectangular => 1.0,
                    Window::Hann => 0.5 - 0.5 * (2.0 * PI * x).cos(),
                    Window::Tukey { alpha } => {
                        let a = alpha.clamp(0.0, 1.0);
                        if a == 0.0 {
                            1.0
                        } else if x < a / 2.0 {
                            0.5 * (1.0 - (2.0 * PI * x / a).cos())
                        } else if x > 1.0 - a / 2.0 {
                            0.5 * (1.0 - (2.0 * PI * (1.0 - x) / a).cos())
                        } else {
                            1.0
                        }
                    }
                }
            })
            .collect()
    }
}

/// Rising half-Hann from 0 at u = 0 to 1 at u = 1.
fn half_hann(u: f64) -> f64 {
    0.5 - 0.5 * (PI * u.clamp(0.0, 1.0)).cos()
}

/// Weight at time t of a gate [start, end] with half-Hann tapers inside both edges.
pub(crate) fn gate_weight(t: f64, start: f64, end: f64, taper_in: f64, taper_out: f64) -> f64 {
    // Tolerance for times that are mathematically on the edge but off by rounding.
    const EPS: f64 = 1e-12;
    if t < start - EPS || t > end + EPS {
        return 0.0;
    }
    let mut w = 1.0;
    if taper_in > 0.0 && t < start + taper_in {
        w *= half_hann((t - start) / taper_in);
    }
    if taper_out > 0.0 && t > end - taper_out {
        w *= half_hann((end - t) / taper_out);
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;

    #[test]
    fn hann_is_zero_at_ends_and_one_in_middle() {
        let w = Window::Hann.coefficients(5);
        assert_abs_diff_eq!(w[0], 0.0, epsilon = 1e-15);
        assert_abs_diff_eq!(w[2], 1.0, epsilon = 1e-15);
        assert_abs_diff_eq!(w[4], 0.0, epsilon = 1e-15);
    }

    #[test]
    fn tukey_limits() {
        let n = 33;
        assert_eq!(
            Window::Tukey { alpha: 0.0 }.coefficients(n),
            Window::Rectangular.coefficients(n)
        );
        let t1 = Window::Tukey { alpha: 1.0 }.coefficients(n);
        for (a, b) in t1.iter().zip(Window::Hann.coefficients(n)) {
            assert_abs_diff_eq!(*a, b, epsilon = 1e-12);
        }
        let half = Window::Tukey { alpha: 0.5 }.coefficients(n);
        assert_eq!(half[16], 1.0);
        assert!(half[2] < 1.0);
    }

    #[test]
    fn gate_taper_is_half_way_at_its_midpoint() {
        assert_abs_diff_eq!(gate_weight(0.5, 0.0, 10.0, 1.0, 1.0), 0.5, epsilon = 1e-12);
        assert_abs_diff_eq!(gate_weight(9.5, 0.0, 10.0, 1.0, 1.0), 0.5, epsilon = 1e-12);
        assert_eq!(gate_weight(5.0, 0.0, 10.0, 1.0, 1.0), 1.0);
        assert_eq!(gate_weight(-0.1, 0.0, 10.0, 1.0, 1.0), 0.0);
    }
}
