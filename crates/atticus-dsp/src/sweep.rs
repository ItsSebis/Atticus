//! Exponential (log) sine sweep, Farina style.

use std::f64::consts::PI;

use crate::error::{DspError, invalid};

/// A log sweep from `f1_hz` to `f2_hz` over `duration_s`.
///
/// x(t) = A · env(t) · sin(2π f1 L (e^{t/L} − 1)), L = T / ln(f2/f1), so the instantaneous
/// frequency is f1 · e^{t/L}. env(t) is a half-Hann fade-in and fade-out.
#[derive(Debug, Clone, PartialEq)]
pub struct LogSweep {
    pub f1_hz: f64,
    pub f2_hz: f64,
    pub duration_s: f64,
    pub sample_rate_hz: f64,
    /// Peak level in dBFS. Default −30 dBFS (CLAUDE.md safety rule).
    pub level_dbfs: f64,
    pub fade_in_s: f64,
    pub fade_out_s: f64,
}

/// Default sweep level (CLAUDE.md: never raise the default).
pub const DEFAULT_LEVEL_DBFS: f64 = -30.0;

impl LogSweep {
    /// New sweep at −30 dBFS with default fades (5 % of the length, ≤ 100 ms, in;
    /// 1 %, ≤ 10 ms, out).
    pub fn new(
        f1_hz: f64,
        f2_hz: f64,
        duration_s: f64,
        sample_rate_hz: f64,
    ) -> Result<Self, DspError> {
        let s = Self {
            f1_hz,
            f2_hz,
            duration_s,
            sample_rate_hz,
            level_dbfs: DEFAULT_LEVEL_DBFS,
            fade_in_s: (0.05 * duration_s).min(0.1),
            fade_out_s: (0.01 * duration_s).min(0.01),
        };
        s.validate()?;
        Ok(s)
    }

    /// Same sweep at another level (must be ≤ 0 dBFS).
    pub fn with_level_dbfs(mut self, level_dbfs: f64) -> Result<Self, DspError> {
        self.level_dbfs = level_dbfs;
        self.validate()?;
        Ok(self)
    }

    fn validate(&self) -> Result<(), DspError> {
        // Written so that NaN fails every check.
        if self.sample_rate_hz.is_nan() || self.sample_rate_hz <= 0.0 {
            return invalid("sample rate must be > 0");
        }
        let band_ok =
            self.f1_hz > 0.0 && self.f2_hz > self.f1_hz && self.f2_hz < self.sample_rate_hz / 2.0;
        if !band_ok {
            return invalid("need 0 < f1 < f2 < sample_rate / 2");
        }
        if !self.duration_s.is_finite() || self.duration_s <= 0.0 {
            return invalid("duration must be > 0");
        }
        if self.level_dbfs.is_nan() || self.level_dbfs > 0.0 {
            return invalid("level must be ≤ 0 dBFS");
        }
        if self.fade_in_s < 0.0
            || self.fade_out_s < 0.0
            || self.fade_in_s + self.fade_out_s > self.duration_s
        {
            return invalid("fades must be ≥ 0 and fit in the sweep");
        }
        Ok(())
    }

    /// L = T / ln(f2/f1): time for the frequency to grow by a factor e.
    fn rate_s(&self) -> f64 {
        self.duration_s / (self.f2_hz / self.f1_hz).ln()
    }

    /// Peak amplitude (linear, full scale = 1).
    pub fn amplitude(&self) -> f64 {
        10f64.powf(self.level_dbfs / 20.0)
    }

    /// Continuous-time value at `t_s` seconds after the start; 0 outside the sweep.
    pub fn value_at(&self, t_s: f64) -> f64 {
        if !(0.0..=self.duration_s).contains(&t_s) {
            return 0.0;
        }
        let l = self.rate_s();
        let phase = 2.0 * PI * self.f1_hz * l * ((t_s / l).exp() - 1.0);
        let mut env = 1.0;
        if self.fade_in_s > 0.0 && t_s < self.fade_in_s {
            env *= 0.5 - 0.5 * (PI * t_s / self.fade_in_s).cos();
        }
        let to_end = self.duration_s - t_s;
        if self.fade_out_s > 0.0 && to_end < self.fade_out_s {
            env *= 0.5 - 0.5 * (PI * to_end / self.fade_out_s).cos();
        }
        self.amplitude() * env * phase.sin()
    }

    /// Number of samples in the generated sweep.
    pub fn len_samples(&self) -> usize {
        (self.duration_s * self.sample_rate_hz).round() as usize
    }

    /// Sampled sweep.
    pub fn generate(&self) -> Vec<f64> {
        (0..self.len_samples())
            .map(|i| self.value_at(i as f64 / self.sample_rate_hz))
            .collect()
    }

    /// How far before t0 the k-th harmonic's impulse response appears after deconvolution.
    pub fn harmonic_offset_s(&self, order: u32) -> f64 {
        self.rate_s() * f64::from(order.max(1)).ln()
    }

    /// Instantaneous frequency at `t_s`.
    pub fn frequency_at(&self, t_s: f64) -> f64 {
        self.f1_hz * (t_s / self.rate_s()).exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn default_level_is_minus_30_dbfs() {
        let s = LogSweep::new(20.0, 20_000.0, 1.0, 48_000.0).unwrap();
        assert_eq!(s.level_dbfs, -30.0);
        let peak = s.generate().iter().fold(0.0f64, |m, v| m.max(v.abs()));
        assert!(peak <= s.amplitude() + 1e-15);
        assert!(peak > 0.99 * s.amplitude());
    }

    #[test]
    fn frequency_runs_from_f1_to_f2() {
        let s = LogSweep::new(20.0, 20_000.0, 2.0, 48_000.0).unwrap();
        assert_relative_eq!(s.frequency_at(0.0), 20.0, max_relative = 1e-12);
        assert_relative_eq!(s.frequency_at(2.0), 20_000.0, max_relative = 1e-12);
        // Halfway in time is the geometric mean in frequency.
        assert_relative_eq!(s.frequency_at(1.0), 632.455_532, max_relative = 1e-6);
    }

    #[test]
    fn rejects_unsafe_or_invalid_parameters() {
        assert!(LogSweep::new(20.0, 30_000.0, 1.0, 48_000.0).is_err());
        assert!(LogSweep::new(0.0, 20_000.0, 1.0, 48_000.0).is_err());
        assert!(LogSweep::new(20.0, 20_000.0, 0.0, 48_000.0).is_err());
        let s = LogSweep::new(20.0, 20_000.0, 1.0, 48_000.0).unwrap();
        assert!(s.clone().with_level_dbfs(3.0).is_err());
        assert!(s.with_level_dbfs(-20.0).is_ok());
    }

    #[test]
    fn starts_and_ends_at_zero_because_of_fades() {
        let s = LogSweep::new(20.0, 20_000.0, 1.0, 48_000.0).unwrap();
        assert_eq!(s.value_at(0.0), 0.0);
        assert!(s.value_at(1.0).abs() < 1e-12);
        assert_eq!(s.value_at(-0.1), 0.0);
    }
}
