//! State of the Drivers step (UI.md §5 ②), free of UI code: which driver to measure next,
//! the safe sweep for each role, the capture plan (ADR 004), gating and conversion to FRD.

use atticus_dsp::{FreqResponse, log_grid};
use atticus_io::{CabinetSide, DriverRole, Frd};
use atticus_measure::{CapturePlan, MeasureError, SweepRequest, TWEETER_MIN_HZ, TimedCapture};

pub const ROLES: [DriverRole; 3] = [
    DriverRole::Woofer,
    DriverRole::Midrange,
    DriverRole::Tweeter,
];
pub const SAMPLE_RATE_HZ: f64 = 48_000.0;

/// Default sweep range per role. Tweeter starts at the safety limit (CLAUDE.md).
pub fn default_range_hz(role: DriverRole) -> (f64, f64) {
    match role {
        DriverRole::Woofer => (10.0, 20_000.0),
        DriverRole::Midrange => (100.0, 20_000.0),
        DriverRole::Tweeter => (TWEETER_MIN_HZ, 20_000.0),
    }
}

/// Gate around t0, in milliseconds (t0 = arrival of the timing reference).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gate {
    pub start_ms: f64,
    pub end_ms: f64,
    pub taper_ms: f64,
}

impl Default for Gate {
    /// 1 ms before t0 to 5 ms after: the floor/ceiling reflection in the measuring room arrives
    /// ≈ 5.1 ms after the direct sound (SPEAKER.md §6).
    fn default() -> Self {
        Self {
            start_ms: -1.0,
            end_ms: 5.0,
            taper_ms: 0.5,
        }
    }
}

impl Gate {
    /// Lowest frequency the gate can resolve: one period fits the window, 1 / length.
    pub fn lowest_valid_hz(&self) -> f64 {
        1000.0 / (self.end_ms - self.start_ms).max(1e-3)
    }
}

/// One measured driver.
#[derive(Debug, Clone, PartialEq)]
pub struct DriverCapture {
    pub role: DriverRole,
    pub cabinet: CabinetSide,
    pub f1_hz: f64,
    pub f2_hz: f64,
    pub timed: TimedCapture,
}

impl DriverCapture {
    /// Gated frequency response on a 48 points/octave log grid, limited to where it is valid:
    /// above the gate's lowest frequency and inside the sweep.
    pub fn gated_response(&self, gate: &Gate) -> Result<FreqResponse, MeasureError> {
        let err = |e: atticus_dsp::DspError| MeasureError::Invalid(e.to_string());
        let ir = self
            .timed
            .ir
            .gated(
                gate.start_ms / 1e3,
                gate.end_ms / 1e3,
                gate.taper_ms / 1e3,
                gate.taper_ms / 1e3,
            )
            .map_err(err)?;
        let n_fft = ir.samples.len().next_power_of_two().max(1 << 15);
        let fr = ir.frequency_response(n_fft).map_err(err)?;
        let lo = gate.lowest_valid_hz().max(self.f1_hz);
        let hi = self.f2_hz.min(fr.freqs.last().copied().unwrap_or(0.0));
        fr.interpolate(&log_grid(lo, hi, 48)).map_err(err)
    }

    /// The gated response as an FRD (dB, phase °).
    pub fn to_frd(&self, gate: &Gate) -> Result<Frd, MeasureError> {
        let r = self.gated_response(gate)?;
        Frd::new(r.freqs.clone(), r.magnitude_db(), Some(r.phase_deg()))
            .map_err(|e| MeasureError::Invalid(e.to_string()))
    }
}

/// Correct a response for the microphone: subtract the calibration curve (dB, interpolated
/// linearly in log f, held flat beyond the file's range). Magnitude only; the phase is left
/// alone (the file has none).
///
/// Convention as REW applies miniDSP files: the file lists the mic's own deviation, so it is
/// subtracted. **To verify** against REW on the same capture once the UMIK-1 arrives (G3).
pub fn apply_calibration(r: &mut FreqResponse, cal: &atticus_io::UmikCalibration) {
    let (f, c) = (cal.freq_hz(), cal.correction_db());
    if f.is_empty() {
        return;
    }
    for (x, v) in r.freqs.iter().zip(r.values.iter_mut()) {
        let db = if *x <= f[0] {
            c[0]
        } else if *x >= f[f.len() - 1] {
            c[c.len() - 1]
        } else {
            let i = f.partition_point(|&q| q <= *x) - 1;
            let t = (x / f[i]).ln() / (f[i + 1] / f[i]).ln();
            c[i] + t * (c[i + 1] - c[i])
        };
        *v *= 10f64.powf(-db / 20.0);
    }
}

/// The whole Drivers step.
#[derive(Debug, Clone, PartialEq)]
pub struct DriversState {
    pub cabinet: CabinetSide,
    pub captures: Vec<DriverCapture>,
    pub gate: Gate,
    pub sweep_s: f64,
    /// Lets a tweeter sweep start below 2 kHz. Only set by an explicit UI action that also
    /// shows the protection-capacitor reminder.
    pub tweeter_override: bool,
    /// Range the user wants for each role (index = position in `ROLES`).
    pub ranges_hz: [(f64, f64); 3],
    /// Series protection capacitor in front of the tweeter while measuring, µF. Its effect is
    /// removed from the tweeter's response (docs/measuring.md §1). `None` = not entered.
    pub protection_cap_uf: Option<f64>,
    /// The tweeter's measured impedance (from the Impedance step), for the capacitor correction.
    pub tweeter_impedance: Option<FreqResponse>,
    /// UMIK-1 calibration (0° file for on-axis measurements), applied to every response.
    pub calibration: Option<atticus_io::UmikCalibration>,
}

/// Tweeter Re from its datasheet (SPEAKER.md §4), used when no impedance was measured.
const TWEETER_RE_FALLBACK_OHM: f64 = 3.2;

impl Default for DriversState {
    fn default() -> Self {
        Self {
            cabinet: CabinetSide::Left,
            captures: Vec::new(),
            gate: Gate::default(),
            // ≥ 5 s for accurate data down to 20 Hz (ADR 002).
            sweep_s: 5.0,
            tweeter_override: false,
            ranges_hz: ROLES.map(default_range_hz),
            protection_cap_uf: None,
            tweeter_impedance: None,
            calibration: None,
        }
    }
}

fn role_index(role: DriverRole) -> usize {
    ROLES.iter().position(|r| *r == role).unwrap_or(0)
}

impl DriversState {
    pub fn capture(&self, role: DriverRole, cabinet: CabinetSide) -> Option<&DriverCapture> {
        self.captures
            .iter()
            .find(|c| c.role == role && c.cabinet == cabinet)
    }

    /// First role of the current cabinet that has no capture yet (woofer → mid → tweeter).
    pub fn next_to_measure(&self) -> Option<DriverRole> {
        ROLES
            .into_iter()
            .find(|r| self.capture(*r, self.cabinet).is_none())
    }

    /// The checked sweep request for `role`.
    pub fn sweep_request(&self, role: DriverRole) -> SweepRequest {
        let (f1, f2) = self.ranges_hz[role_index(role)];
        SweepRequest {
            role,
            f1_hz: f1,
            f2_hz: f2,
            duration_s: self.sweep_s,
            sample_rate_hz: SAMPLE_RATE_HZ,
            override_tweeter_limit: self.tweeter_override,
        }
    }

    /// Capture plan (ADR 004): reference on channel 0 (left, tweeter), the driver under test on
    /// channel 1 (right). When the tweeter itself is measured, both sweeps play on channel 0.
    pub fn plan(&self, role: DriverRole) -> Result<CapturePlan, MeasureError> {
        let mut plan = CapturePlan::new(self.sweep_request(role).sweep()?);
        if role == DriverRole::Tweeter {
            plan.measurement_channel = plan.reference_channel;
        }
        Ok(plan)
    }

    /// The response used everywhere downstream: gated, and for the tweeter with the protection
    /// capacitor's effect taken out (if its value was entered).
    pub fn response(&self, c: &DriverCapture) -> Result<FreqResponse, MeasureError> {
        let mut r = c.gated_response(&self.gate)?;
        if let Some(cal) = &self.calibration {
            apply_calibration(&mut r, cal);
        }
        match (c.role, self.protection_cap_uf) {
            (DriverRole::Tweeter, Some(uf)) if uf > 0.0 => atticus_measure::remove_series_cap(
                &r,
                uf * 1e-6,
                self.tweeter_impedance.as_ref(),
                TWEETER_RE_FALLBACK_OHM,
            ),
            _ => Ok(r),
        }
    }

    /// `response` as an FRD.
    pub fn frd(&self, c: &DriverCapture) -> Result<Frd, MeasureError> {
        let r = self.response(c)?;
        Frd::new(r.freqs.clone(), r.magnitude_db(), Some(r.phase_deg()))
            .map_err(|e| MeasureError::Invalid(e.to_string()))
    }

    /// Store a finished capture, replacing an earlier one of the same driver and cabinet.
    pub fn store(&mut self, role: DriverRole, timed: TimedCapture) {
        let (f1, f2) = self.ranges_hz[role_index(role)];
        let cabinet = self.cabinet;
        self.captures
            .retain(|c| !(c.role == role && c.cabinet == cabinet));
        self.captures.push(DriverCapture {
            role,
            cabinet,
            f1_hz: f1,
            f2_hz: f2,
            timed,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atticus_audio::{MockDuplex, MockPath};

    use crate::capture::capture_driver;

    fn simulated(state: &DriversState, role: DriverRole) -> TimedCapture {
        let engine = MockDuplex {
            paths: vec![
                MockPath {
                    delay_s: 2.90e-3,
                    gain: 1.0,
                },
                MockPath {
                    delay_s: 3.13e-3,
                    gain: 1.0,
                },
            ],
            latency_s: 0.02,
            drift_ppm: 8.0,
        };
        capture_driver(&engine, &state.plan(role).unwrap(), "o", "i").unwrap()
    }

    #[test]
    fn measures_woofer_mid_tweeter_in_order_per_cabinet() {
        let mut s = DriversState {
            sweep_s: 1.0,
            ..DriversState::default()
        };
        assert_eq!(s.next_to_measure(), Some(DriverRole::Woofer));
        let t = simulated(&s, DriverRole::Woofer);
        s.store(DriverRole::Woofer, t.clone());
        assert_eq!(s.next_to_measure(), Some(DriverRole::Midrange));
        s.store(DriverRole::Midrange, t.clone());
        s.store(DriverRole::Tweeter, t.clone());
        assert_eq!(s.next_to_measure(), None);
        // Re-measuring replaces, never duplicates.
        s.store(DriverRole::Tweeter, t.clone());
        assert_eq!(s.captures.len(), 3);
        // The other cabinet starts fresh.
        s.cabinet = CabinetSide::Right;
        assert_eq!(s.next_to_measure(), Some(DriverRole::Woofer));
    }

    #[test]
    fn tweeter_is_protected_and_uses_the_reference_channel() {
        let mut s = DriversState::default();
        assert_eq!(s.plan(DriverRole::Tweeter).unwrap().measurement_channel, 0);
        assert_eq!(s.plan(DriverRole::Woofer).unwrap().measurement_channel, 1);
        s.ranges_hz[2] = (800.0, 20_000.0);
        assert!(
            s.plan(DriverRole::Tweeter).is_err(),
            "below 2 kHz without override"
        );
        s.tweeter_override = true;
        assert!(s.plan(DriverRole::Tweeter).is_ok());
        // Every plan plays at the default −30 dBFS.
        assert_eq!(
            s.plan(DriverRole::Woofer).unwrap().measurement.level_dbfs,
            -30.0
        );
    }

    #[test]
    fn gated_response_of_a_flat_simulated_driver_is_flat_above_the_gate_limit() {
        let mut s = DriversState {
            sweep_s: 1.0,
            ..DriversState::default()
        };
        let t = simulated(&s, DriverRole::Midrange);
        s.store(DriverRole::Midrange, t);
        let c = s.capture(DriverRole::Midrange, CabinetSide::Left).unwrap();
        let gate = Gate::default();
        let r = c.gated_response(&gate).unwrap();
        // Starts at the first grid point at or above 1 / 6 ms ≈ 166.7 Hz: 1000·2^(−124/48) ≈ 166.85 Hz.
        assert!((r.freqs[0] - 166.85).abs() < 0.01, "{}", r.freqs[0]);
        // The simulated path is a pure delay, so the response must be flat where the gate can
        // resolve it. Near the gate limit the 6 ms window still ripples (−0.8 dB at 236 Hz):
        // the physical resolution limit of gating, which is why the woofer gets a near-field
        // merge (Phase 6). From 1 kHz up it is flat.
        let db = r.magnitude_db();
        let spread = |lo_hz: f64| {
            let v: Vec<f64> = r
                .freqs
                .iter()
                .zip(&db)
                .filter(|(f, _)| (lo_hz..=15_000.0).contains(*f))
                .map(|(_, d)| *d)
                .collect();
            v.iter().copied().fold(f64::MIN, f64::max) - v.iter().copied().fold(f64::MAX, f64::min)
        };
        assert!(
            spread(1000.0) < 0.2,
            "ripple above 1 kHz {:.2} dB",
            spread(1000.0)
        );
        assert!(
            spread(r.freqs[0]) < 1.5,
            "ripple above the gate limit {:.2} dB",
            spread(r.freqs[0])
        );
        let frd = c.to_frd(&gate).unwrap();
        assert!(frd.phase_deg().is_some());
    }

    #[test]
    fn protection_cap_is_removed_from_the_tweeter_only() {
        let mut s = DriversState {
            sweep_s: 1.0,
            ..DriversState::default()
        };
        for role in [DriverRole::Woofer, DriverRole::Tweeter] {
            let t = simulated(&s, role);
            s.store(role, t);
        }
        let tw = s
            .capture(DriverRole::Tweeter, CabinetSide::Left)
            .unwrap()
            .clone();
        let wf = s
            .capture(DriverRole::Woofer, CabinetSide::Left)
            .unwrap()
            .clone();
        let raw_tw = s.response(&tw).unwrap();
        let raw_wf = s.response(&wf).unwrap();
        s.protection_cap_uf = Some(100.0);
        let fixed_tw = s.response(&tw).unwrap();
        // Tweeter: divided by the cap's transfer (3.2 Ω fallback) at every frequency.
        for ((f, a), b) in raw_tw
            .freqs
            .iter()
            .zip(&raw_tw.values)
            .zip(&fixed_tw.values)
        {
            let h = atticus_measure::series_cap_transfer(
                *f,
                100e-6,
                atticus_dsp::Complex64::new(3.2, 0.0),
            );
            assert!((b - a / h).norm() < 1e-9 * a.norm().max(1e-12));
        }
        // Woofer untouched.
        assert_eq!(s.response(&wf).unwrap(), raw_wf);
    }

    #[test]
    fn calibration_is_subtracted_and_interpolated_in_log_f() {
        let cal = atticus_io::UmikCalibration::parse(
            "\"Sens Factor =-1.378dB, AGain =18dB, SERNO: 7000000\"\n100 0\n1000 2\n10000 -1\n",
        )
        .unwrap();
        let mut r = FreqResponse {
            freqs: vec![50.0, 100.0, 316.227_766, 1000.0, 20_000.0],
            values: vec![atticus_dsp::Complex64::new(1.0, 0.0); 5],
        };
        apply_calibration(&mut r, &cal);
        let db = r.magnitude_db();
        // Held at the ends, exact at the points, halfway (1 dB) at the log-midpoint 316 Hz.
        for (got, want) in db.iter().zip([0.0, 0.0, -1.0, -2.0, 1.0]) {
            assert!((got - want).abs() < 1e-9, "{got} vs {want}");
        }
    }

    #[test]
    fn gate_limit() {
        assert!((Gate::default().lowest_valid_hz() - 1000.0 / 6.0).abs() < 1e-9);
    }
}
