//! State of the Verify step (UI.md §5 ⑤, GOAL.md G9): the built speaker's measured response
//! against the crossover simulation, difference curve and the VISION.md §7 check
//! (±1.5 dB, 200 Hz–15 kHz, 1/6-octave smoothing).

use atticus_dsp::{Complex64, FreqResponse, SmoothingMode, log_grid, smooth};
use atticus_io::{CabinetSide, Frd};

/// VISION.md §7 success criterion.
pub const BAND_HZ: (f64, f64) = (200.0, 15_000.0);
pub const TOLERANCE_DB: f64 = 1.5;
const SMOOTHING: u32 = 6;

/// The comparison for one cabinet.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    pub freqs: Vec<f64>,
    /// Smoothed measured and simulated SPL, dB (measured already level-aligned if asked).
    pub measured_db: Vec<f64>,
    pub simulated_db: Vec<f64>,
    /// measured − simulated, dB.
    pub difference_db: Vec<f64>,
    /// Level removed from the measurement before comparing, dB (0 when not aligned).
    pub level_offset_db: f64,
    /// Largest |difference| in the band and where.
    pub max_deviation_db: f64,
    pub max_deviation_hz: f64,
}

impl Comparison {
    pub fn passes(&self) -> bool {
        self.max_deviation_db <= TOLERANCE_DB
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VerifyState {
    pub cabinet: CabinetSide,
    pub measured: [Option<(String, Frd)>; 2],
    /// Remove the mean level difference in the band before comparing (amplifier gain and mic
    /// sensitivity are rarely identical to the simulation's 2.83 V reference).
    pub align_level: bool,
}

impl Default for VerifyState {
    fn default() -> Self {
        Self {
            cabinet: CabinetSide::Left,
            measured: [None, None],
            align_level: true,
        }
    }
}

fn idx(c: CabinetSide) -> usize {
    match c {
        CabinetSide::Left => 0,
        CabinetSide::Right => 1,
    }
}

impl VerifyState {
    pub fn set_measured(&mut self, label: String, frd: Frd) {
        self.measured[idx(self.cabinet)] = Some((label, frd));
    }

    pub fn measured(&self) -> Option<&(String, Frd)> {
        self.measured[idx(self.cabinet)].as_ref()
    }

    /// Compare the current cabinet's measurement with the simulated sum.
    pub fn compare(&self, sim_freqs: &[f64], sim: &[Complex64]) -> Option<Comparison> {
        let (_, frd) = self.measured()?;
        let phase = frd
            .phase_deg()
            .map_or_else(|| vec![0.0; frd.len()], <[f64]>::to_vec);
        let meas = FreqResponse::from_db_deg(frd.freq_hz().to_vec(), frd.spl_db(), &phase);
        let simr = FreqResponse {
            freqs: sim_freqs.to_vec(),
            values: sim.to_vec(),
        };
        // Compare on 48 points/octave where both have data (never extrapolate here).
        let lo = meas.freqs[0].max(simr.freqs[0]).max(20.0);
        let hi = meas.freqs.last()?.min(*simr.freqs.last()?).min(20_000.0);
        let grid = log_grid(lo, hi, 48);
        if grid.len() < 2 {
            return None;
        }
        let m = smooth(
            &meas.interpolate(&grid).ok()?,
            SMOOTHING,
            SmoothingMode::Power,
        )
        .ok()?;
        let s = smooth(
            &simr.interpolate(&grid).ok()?,
            SMOOTHING,
            SmoothingMode::Power,
        )
        .ok()?;
        let (mdb, sdb) = (m.magnitude_db(), s.magnitude_db());
        let in_band = |f: f64| (BAND_HZ.0..=BAND_HZ.1).contains(&f);
        let band: Vec<usize> = (0..grid.len()).filter(|&i| in_band(grid[i])).collect();
        let level_offset_db = if self.align_level && !band.is_empty() {
            band.iter().map(|&i| mdb[i] - sdb[i]).sum::<f64>() / band.len() as f64
        } else {
            0.0
        };
        let measured_db: Vec<f64> = mdb.iter().map(|d| d - level_offset_db).collect();
        let difference_db: Vec<f64> = measured_db.iter().zip(&sdb).map(|(a, b)| a - b).collect();
        let (max_deviation_hz, max_deviation_db) = band
            .iter()
            .map(|&i| (grid[i], difference_db[i].abs()))
            .fold((0.0, 0.0), |acc, x| if x.1 > acc.1 { x } else { acc });
        Some(Comparison {
            freqs: grid,
            measured_db,
            simulated_db: sdb,
            difference_db,
            level_offset_db,
            max_deviation_db,
            max_deviation_hz,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim() -> (Vec<f64>, Vec<Complex64>) {
        let f = log_grid(20.0, 20_000.0, 48);
        let v = f
            .iter()
            .map(|_| Complex64::new(10f64.powf(85.0 / 20.0), 0.0))
            .collect();
        (f, v)
    }

    fn measured(shape: impl Fn(f64) -> f64) -> Frd {
        let f = log_grid(20.0, 20_000.0, 96);
        let db = f.iter().map(|&x| 85.0 + shape(x)).collect();
        Frd::new(f.clone(), db, Some(vec![0.0; f.len()])).unwrap()
    }

    #[test]
    fn small_ripple_passes_and_a_level_offset_is_removed_and_reported() {
        let mut s = VerifyState::default();
        // 4 dB louder overall (different amp gain) plus ±0.8 dB ripple.
        s.set_measured(
            "built".into(),
            measured(|f| 4.0 + 0.8 * (f.log2() * 3.0).sin()),
        );
        let (f, v) = sim();
        let c = s.compare(&f, &v).unwrap();
        assert!(
            (c.level_offset_db - 4.0).abs() < 0.3,
            "{}",
            c.level_offset_db
        );
        assert!(
            c.passes(),
            "max {:.2} dB at {:.0} Hz",
            c.max_deviation_db,
            c.max_deviation_hz
        );
    }

    #[test]
    fn a_resonance_peak_fails_and_is_located() {
        let mut s = VerifyState::default();
        // 4 dB peak around 3 kHz, half an octave wide.
        s.set_measured(
            "built".into(),
            measured(|f| 4.0 * (-((f / 3000.0).log2() / 0.25).powi(2)).exp()),
        );
        let (f, v) = sim();
        let c = s.compare(&f, &v).unwrap();
        assert!(!c.passes());
        assert!(
            (c.max_deviation_hz / 3000.0).log2().abs() < 0.2,
            "at {} Hz",
            c.max_deviation_hz
        );
    }

    #[test]
    fn without_alignment_the_offset_counts() {
        let mut s = VerifyState {
            align_level: false,
            ..VerifyState::default()
        };
        s.set_measured("built".into(), measured(|_| 2.0));
        let (f, v) = sim();
        let c = s.compare(&f, &v).unwrap();
        assert_eq!(c.level_offset_db, 0.0);
        assert!(!c.passes());
    }

    #[test]
    fn cabinets_are_separate() {
        let mut s = VerifyState::default();
        s.set_measured("L".into(), measured(|_| 0.0));
        s.cabinet = CabinetSide::Right;
        assert!(s.measured().is_none());
    }
}
