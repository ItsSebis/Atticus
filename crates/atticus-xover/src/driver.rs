//! Driver data on the simulation grid: measured impedance (ZMA) and acoustic response (FRD).

use atticus_dsp::{Complex64, FreqResponse};
use atticus_io::{Frd, Zma};

use crate::error::XoverError;

/// Speed of sound in air at 20 °C, used to turn acoustic-centre offsets in mm into delay.
pub const SPEED_OF_SOUND_M_S: f64 = 343.0;

/// Delay for an extra path length (e.g. acoustic-centre depth difference) in mm.
pub fn delay_from_distance_s(distance_mm: f64) -> f64 {
    distance_mm * 1e-3 / SPEED_OF_SOUND_M_S
}

/// A driver's measured data, aligned to one frequency grid.
#[derive(Debug, Clone, PartialEq)]
pub struct DriverModel {
    pub freqs: Vec<f64>,
    /// Complex impedance in Ω.
    pub impedance_ohm: Vec<Complex64>,
    /// Complex sound pressure, |p| = 10^(SPL dB / 20), measured with `ref_voltage` across
    /// the driver.
    pub pressure: Vec<Complex64>,
    /// Voltage at which `pressure` was measured, usually 2.83 V RMS.
    pub ref_voltage: f64,
}

impl DriverModel {
    pub fn new(
        freqs: Vec<f64>,
        impedance_ohm: Vec<Complex64>,
        pressure: Vec<Complex64>,
        ref_voltage: f64,
    ) -> Result<Self, XoverError> {
        if impedance_ohm.len() != freqs.len() || pressure.len() != freqs.len() {
            return Err(XoverError::Invalid(
                "driver data length differs from grid".into(),
            ));
        }
        if !(ref_voltage.is_finite() && ref_voltage > 0.0) {
            return Err(XoverError::Invalid("reference voltage must be > 0".into()));
        }
        if impedance_ohm
            .iter()
            .any(|z| !z.is_finite() || z.norm() == 0.0)
        {
            return Err(XoverError::Invalid(
                "driver impedance must be finite and non-zero".into(),
            ));
        }
        Ok(Self {
            freqs,
            impedance_ohm,
            pressure,
            ref_voltage,
        })
    }

    /// Ideal test driver: resistive `r_ohm`, flat 0 dB, zero phase, at 2.83 V.
    pub fn resistor(freqs: &[f64], r_ohm: f64) -> Self {
        Self {
            freqs: freqs.to_vec(),
            impedance_ohm: vec![Complex64::new(r_ohm, 0.0); freqs.len()],
            pressure: vec![Complex64::new(1.0, 0.0); freqs.len()],
            ref_voltage: 2.83,
        }
    }

    /// From measured files, interpolated onto `freqs` (dB and unwrapped phase, linear in
    /// log f). Both files need a phase column, and `freqs` must lie inside both files' ranges.
    pub fn from_measurements(
        freqs: &[f64],
        frd: &Frd,
        zma: &Zma,
        ref_voltage: f64,
    ) -> Result<Self, XoverError> {
        let frd_phase = frd.phase_deg().ok_or(XoverError::MissingPhase("FRD"))?;
        let zma_phase = zma.phase_deg().ok_or(XoverError::MissingPhase("ZMA"))?;
        let p = FreqResponse::from_db_deg(frd.freq_hz().to_vec(), frd.spl_db(), frd_phase)
            .interpolate(freqs)?;
        let z_db: Vec<f64> = zma
            .impedance_ohm()
            .iter()
            .map(|z| 20.0 * z.log10())
            .collect();
        let z = FreqResponse::from_db_deg(zma.freq_hz().to_vec(), &z_db, zma_phase)
            .interpolate(freqs)?;
        Self::new(freqs.to_vec(), z.values, p.values, ref_voltage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_to_delay() {
        assert!((delay_from_distance_s(343.0) - 1e-3).abs() < 1e-15);
    }

    #[test]
    fn from_measurements_interpolates_and_needs_phase() {
        let frd = Frd::new(
            vec![100.0, 1000.0],
            vec![80.0, 90.0],
            Some(vec![0.0, -90.0]),
        )
        .unwrap();
        let zma = Zma::new(vec![100.0, 1000.0], vec![8.0, 8.0], Some(vec![0.0, 0.0])).unwrap();
        let d = DriverModel::from_measurements(&[100.0, 1000.0], &frd, &zma, 2.83).unwrap();
        assert!((d.pressure[1].norm() - 10f64.powf(90.0 / 20.0)).abs() < 1e-6);
        assert!((d.impedance_ohm[0].re - 8.0).abs() < 1e-9);

        let no_phase = Frd::new(vec![100.0, 1000.0], vec![80.0, 90.0], None).unwrap();
        assert_eq!(
            DriverModel::from_measurements(&[100.0], &no_phase, &zma, 2.83),
            Err(XoverError::MissingPhase("FRD"))
        );
        assert!(DriverModel::from_measurements(&[50.0], &frd, &zma, 2.83).is_err());
    }
}

/// Fit window at each end of the data for extrapolation: one third of an octave.
const EDGE_OCTAVES: f64 = 1.0 / 3.0;

/// Values at `freqs` from data that may not cover them. Inside the data range: dB and
/// unwrapped phase linear in log f. Outside: the dB slope of the outermost third of an
/// octave continues (never rising away from the data, so roll-offs keep rolling off and
/// flat data stays flat), and the phase is held. Display-grade: keep optimiser bands inside
/// the measured range.
fn extend(data_f: &[f64], data_db: &[f64], data_deg: &[f64], freqs: &[f64]) -> Vec<Complex64> {
    let n = data_f.len();
    let phase =
        atticus_dsp::unwrap_phase(&data_deg.iter().map(|d| d.to_radians()).collect::<Vec<_>>());
    let slope_per_oct = |i0: usize, i1: usize| -> f64 {
        let oct = (data_f[i1] / data_f[i0]).log2();
        if oct <= 0.0 {
            0.0
        } else {
            (data_db[i1] - data_db[i0]) / oct
        }
    };
    let lo_end = data_f
        .partition_point(|&f| f < data_f[0] * 2f64.powf(EDGE_OCTAVES))
        .clamp(1, n - 1);
    let hi_start = data_f
        .partition_point(|&f| f <= data_f[n - 1] / 2f64.powf(EDGE_OCTAVES))
        .clamp(1, n - 1)
        - 1;
    // Below the data: a slope > 0 (rising with f) means the level falls going down; keep it.
    let lo_slope = slope_per_oct(0, lo_end).max(0.0);
    // Above the data: only a falling slope continues.
    let hi_slope = slope_per_oct(hi_start, n - 1).min(0.0);
    freqs
        .iter()
        .map(|&f| {
            let (db, ph) = if f < data_f[0] {
                (data_db[0] + lo_slope * (f / data_f[0]).log2(), phase[0])
            } else if f > data_f[n - 1] {
                (
                    data_db[n - 1] + hi_slope * (f / data_f[n - 1]).log2(),
                    phase[n - 1],
                )
            } else {
                let i = data_f.partition_point(|&x| x <= f).clamp(1, n - 1) - 1;
                let t = if data_f[i + 1] > data_f[i] {
                    (f / data_f[i]).ln() / (data_f[i + 1] / data_f[i]).ln()
                } else {
                    0.0
                };
                (
                    data_db[i] + t * (data_db[i + 1] - data_db[i]),
                    phase[i] + t * (phase[i + 1] - phase[i]),
                )
            };
            Complex64::from_polar(10f64.powf(db / 20.0), ph)
        })
        .collect()
}

impl DriverModel {
    /// Like `from_measurements`, but `freqs` may extend beyond the data; see `extend` for
    /// how the gaps are filled. For display and whole-range plots of drivers measured over
    /// a partial range (e.g. a tweeter from 500 Hz).
    pub fn from_measurements_extended(
        freqs: &[f64],
        frd: &Frd,
        zma: &Zma,
        ref_voltage: f64,
    ) -> Result<Self, XoverError> {
        let frd_phase = frd.phase_deg().ok_or(XoverError::MissingPhase("FRD"))?;
        let zma_phase = zma.phase_deg().ok_or(XoverError::MissingPhase("ZMA"))?;
        if frd.len() < 2 || zma.len() < 2 {
            return Err(XoverError::Invalid("need at least two data points".into()));
        }
        let pressure = extend(frd.freq_hz(), frd.spl_db(), frd_phase, freqs);
        let z_db: Vec<f64> = zma
            .impedance_ohm()
            .iter()
            .map(|z| 20.0 * z.log10())
            .collect();
        let impedance = extend(zma.freq_hz(), &z_db, zma_phase, freqs);
        Self::new(freqs.to_vec(), impedance, pressure, ref_voltage)
    }
}

#[cfg(test)]
mod extend_tests {
    use super::*;

    fn db(z: Complex64) -> f64 {
        20.0 * z.norm().log10()
    }

    #[test]
    fn inside_the_range_matches_interpolation() {
        let frd = Frd::new(
            vec![100.0, 1000.0],
            vec![80.0, 90.0],
            Some(vec![0.0, -90.0]),
        )
        .unwrap();
        let zma = Zma::new(vec![100.0, 1000.0], vec![8.0, 8.0], Some(vec![0.0, 0.0])).unwrap();
        let f = [100.0, 316.227_766, 1000.0];
        let a = DriverModel::from_measurements(&f, &frd, &zma, 2.83).unwrap();
        let b = DriverModel::from_measurements_extended(&f, &frd, &zma, 2.83).unwrap();
        for (x, y) in a.pressure.iter().zip(&b.pressure) {
            assert!((x - y).norm() < 1e-9 * x.norm());
        }
    }

    #[test]
    fn roll_off_continues_below_and_flat_stays_flat_above() {
        // 12 dB/oct high-pass shape from 500 Hz to 2 kHz, flat above.
        let f: Vec<f64> = (0..=48)
            .map(|k| 500.0 * 2f64.powf(k as f64 / 12.0))
            .collect();
        let spl: Vec<f64> = f
            .iter()
            .map(|x| {
                if *x < 2000.0 {
                    90.0 - 12.0 * (2000.0 / x).log2()
                } else {
                    90.0
                }
            })
            .collect();
        let frd = Frd::new(f.clone(), spl, Some(vec![0.0; f.len()])).unwrap();
        let zma = Zma::new(f.clone(), vec![4.0; f.len()], Some(vec![0.0; f.len()])).unwrap();
        let d =
            DriverModel::from_measurements_extended(&[250.0, 64_000.0], &frd, &zma, 2.83).unwrap();
        // One octave below 500 Hz: 12 dB lower than at 500 Hz (66 dB → 54 dB).
        assert!(
            (db(d.pressure[0]) - 54.0).abs() < 1e-6,
            "{}",
            db(d.pressure[0])
        );
        assert!((db(d.pressure[1]) - 90.0).abs() < 1e-6);
        assert!((d.impedance_ohm[0].norm() - 4.0).abs() < 1e-9);
    }

    #[test]
    fn never_rises_away_from_the_data() {
        // Falling towards the bottom edge would extrapolate upward going down: held flat.
        let frd = Frd::new(
            vec![100.0, 200.0, 400.0],
            vec![90.0, 85.0, 80.0],
            Some(vec![0.0; 3]),
        )
        .unwrap();
        let zma = Zma::new(vec![100.0, 400.0], vec![8.0, 8.0], Some(vec![0.0; 2])).unwrap();
        let d = DriverModel::from_measurements_extended(&[50.0], &frd, &zma, 2.83).unwrap();
        assert!((db(d.pressure[0]) - 90.0).abs() < 1e-9);
    }
}
