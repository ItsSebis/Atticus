//! Target acoustic responses for the optimiser: textbook slopes per path, a level and an
//! optional tilt.

use std::f64::consts::SQRT_2;

use atticus_dsp::Complex64;
use serde::{Deserialize, Serialize};

/// Textbook filter alignments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slope {
    Bw1,
    Bw2,
    Bw3,
    Bw4,
    Lr2,
    Lr4,
}

impl Slope {
    /// Denominator coefficients a1..an of 1 / (1 + a1 s + … + an sⁿ), normalised to ω0 = 1.
    fn coefficients(self) -> &'static [f64] {
        const BW4: [f64; 4] = [
            2.613_125_929_752_753,
            3.414_213_562_373_095,
            2.613_125_929_752_753,
            1.0,
        ];
        const LR4: [f64; 4] = [2.0 * SQRT_2, 4.0, 2.0 * SQRT_2, 1.0];
        match self {
            Slope::Bw1 => &[1.0],
            Slope::Bw2 => &[SQRT_2, 1.0],
            Slope::Bw3 => &[2.0, 2.0, 1.0],
            Slope::Bw4 => &BW4,
            Slope::Lr2 => &[2.0, 1.0],
            Slope::Lr4 => &LR4,
        }
    }

    fn eval(self, s: Complex64) -> Complex64 {
        let mut den = Complex64::new(1.0, 0.0);
        let mut sk = Complex64::new(1.0, 0.0);
        for a in self.coefficients() {
            sk *= s;
            den += a * sk;
        }
        1.0 / den
    }

    pub fn lowpass(self, fc_hz: f64, f_hz: f64) -> Complex64 {
        self.eval(Complex64::new(0.0, f_hz / fc_hz))
    }

    pub fn highpass(self, fc_hz: f64, f_hz: f64) -> Complex64 {
        self.eval(1.0 / Complex64::new(0.0, f_hz / fc_hz))
    }
}

/// Target for one path: optional high-pass and low-pass edges.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathTarget {
    pub highpass: Option<(Slope, f64)>,
    pub lowpass: Option<(Slope, f64)>,
}

/// Target for the whole speaker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Target {
    /// Passband level in dB (same scale as the drivers' FRD, at the simulated voltage).
    pub level_db: f64,
    /// Tilt in dB per decade around 1 kHz (0 = flat).
    pub tilt_db_per_decade: f64,
    /// One entry per circuit path, same order.
    pub paths: Vec<PathTarget>,
}

impl Target {
    fn base(&self, f_hz: f64) -> Complex64 {
        let db = self.level_db + self.tilt_db_per_decade * (f_hz / 1000.0).log10();
        Complex64::new(10f64.powf(db / 20.0), 0.0)
    }

    /// Target complex response of path `i` at `f_hz`.
    pub fn path_response(&self, i: usize, f_hz: f64) -> Complex64 {
        let Some(t) = self.paths.get(i) else {
            return Complex64::new(0.0, 0.0);
        };
        let mut h = self.base(f_hz);
        if let Some((s, fc)) = t.highpass {
            h *= s.highpass(fc, f_hz);
        }
        if let Some((s, fc)) = t.lowpass {
            h *= s.lowpass(fc, f_hz);
        }
        h
    }

    /// Target for the summed response: level and tilt only.
    pub fn sum_response(&self, f_hz: f64) -> Complex64 {
        self.base(f_hz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(z: Complex64) -> f64 {
        20.0 * z.norm().log10()
    }

    #[test]
    fn corner_levels() {
        assert!((db(Slope::Bw2.lowpass(1000.0, 1000.0)) + 3.0103).abs() < 1e-3);
        assert!((db(Slope::Lr4.highpass(1000.0, 1000.0)) + 6.0206).abs() < 1e-3);
    }

    fn lr4(hp: Option<f64>, lp: Option<f64>) -> PathTarget {
        PathTarget {
            highpass: hp.map(|f| (Slope::Lr4, f)),
            lowpass: lp.map(|f| (Slope::Lr4, f)),
        }
    }

    #[test]
    fn lr4_two_way_target_sums_exactly_flat() {
        let t = Target {
            level_db: 85.0,
            tilt_db_per_decade: 0.0,
            paths: vec![lr4(None, Some(2000.0)), lr4(Some(2000.0), None)],
        };
        for f in [50.0, 500.0, 2000.0, 7000.0, 20_000.0] {
            let s: Complex64 = (0..2).map(|i| t.path_response(i, f)).sum();
            assert!((db(s) - 85.0).abs() < 1e-9, "{f} Hz: {}", db(s));
        }
    }

    #[test]
    fn lr4_three_way_target_sums_nearly_flat() {
        // W + M + T = LP1 + HP1·(LP2 + HP2) = LP1 + HP1·AP2: not an allpass, so the sum dips
        // slightly near the lower crossover (−0.19 dB here, 2.8 octaves apart).
        let t = Target {
            level_db: 85.0,
            tilt_db_per_decade: 0.0,
            paths: vec![
                lr4(None, Some(500.0)),
                lr4(Some(500.0), Some(3500.0)),
                lr4(Some(3500.0), None),
            ],
        };
        for f in [50.0, 200.0, 500.0, 1300.0, 3500.0, 10_000.0] {
            let s: Complex64 = (0..3).map(|i| t.path_response(i, f)).sum();
            assert!((db(s) - 85.0).abs() < 0.3, "{f} Hz: {}", db(s));
        }
    }
}
