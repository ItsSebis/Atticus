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
