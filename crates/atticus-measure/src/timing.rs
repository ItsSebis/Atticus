//! Acoustic timing reference (docs/decisions/004-acoustic-timing-reference.md): playback
//! plan with reference sweeps bracketing the measurement sweep, and the analysis that turns
//! one recording into a drift-corrected impulse response whose t0 is the reference arrival.

use atticus_dsp::{Deconvolver, ImpulseResponse, LogSweep, Resampler, find_peak};
use atticus_io::DriverRole;

use crate::ts::MeasureError;

/// Lowest sweep start for a tweeter unless the user overrides it (CLAUDE.md safety rule).
pub const TWEETER_MIN_HZ: f64 = 2000.0;

/// A sweep asked for by the UI, checked against the safety rules before it exists.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepRequest {
    pub role: DriverRole,
    pub f1_hz: f64,
    pub f2_hz: f64,
    pub duration_s: f64,
    pub sample_rate_hz: f64,
    /// Set only by an explicit user action in the UI, which also shows the protection-cap
    /// reminder.
    pub override_tweeter_limit: bool,
}

impl SweepRequest {
    /// The sweep at the default −30 dBFS, or an error if it breaks a safety rule.
    pub fn sweep(&self) -> Result<LogSweep, MeasureError> {
        if self.role == DriverRole::Tweeter
            && self.f1_hz < TWEETER_MIN_HZ
            && !self.override_tweeter_limit
        {
            return Err(MeasureError::Invalid(format!(
                "tweeter sweeps start at {TWEETER_MIN_HZ} Hz or higher (protection); \
                 override in the UI only with a series protection capacitor"
            )));
        }
        LogSweep::new(self.f1_hz, self.f2_hz, self.duration_s, self.sample_rate_hz)
            .map_err(|e| MeasureError::Invalid(e.to_string()))
    }
}

/// What one capture plays: [lead][ref][gap][measurement][gap][ref][tail].
#[derive(Debug, Clone, PartialEq)]
pub struct CapturePlan {
    pub reference: LogSweep,
    pub measurement: LogSweep,
    /// Silence before the first and after the last sweep, s.
    pub lead_s: f64,
    pub gap_s: f64,
    pub tail_s: f64,
    pub reference_channel: usize,
    pub measurement_channel: usize,
    /// Largest stream latency the analysis looks for, s. Must be smaller than `gap_s`.
    pub max_latency_s: f64,
    /// Impulse response to cut out: before and after t0, s.
    pub ir_pre_s: f64,
    pub ir_len_s: f64,
}

impl CapturePlan {
    /// Default plan around `measurement`: 2–20 kHz, 0.5 s reference at −30 dBFS on
    /// channel 0, measurement on channel 1, 0.5 s gaps, up to 0.25 s latency.
    pub fn new(measurement: LogSweep) -> Self {
        let fs = measurement.sample_rate_hz;
        // Valid by construction: 2 kHz < 20 kHz < fs/2 for any fs ≥ 44.1 kHz.
        let reference =
            LogSweep::new(2000.0, 20_000.0, 0.5, fs).unwrap_or_else(|_| measurement.clone());
        Self {
            reference,
            measurement,
            lead_s: 0.2,
            gap_s: 0.5,
            tail_s: 0.6,
            reference_channel: 0,
            measurement_channel: 1,
            max_latency_s: 0.25,
            ir_pre_s: 0.005,
            ir_len_s: 0.5,
        }
    }

    fn fs(&self) -> f64 {
        self.measurement.sample_rate_hz
    }

    fn samples(&self, s: f64) -> usize {
        (s * self.fs()).round() as usize
    }

    pub fn ref1_start(&self) -> usize {
        self.samples(self.lead_s)
    }

    pub fn meas_start(&self) -> usize {
        self.ref1_start() + self.reference.len_samples() + self.samples(self.gap_s)
    }

    pub fn ref2_start(&self) -> usize {
        self.meas_start() + self.measurement.len_samples() + self.samples(self.gap_s)
    }

    pub fn len_samples(&self) -> usize {
        self.ref2_start() + self.reference.len_samples() + self.samples(self.tail_s)
    }

    /// Playback buffer, one Vec per output channel (at least two channels).
    pub fn playback(&self) -> Vec<Vec<f64>> {
        let channels = self.reference_channel.max(self.measurement_channel).max(1) + 1;
        let mut out = vec![vec![0.0; self.len_samples()]; channels];
        let r = self.reference.generate();
        let m = self.measurement.generate();
        for start in [self.ref1_start(), self.ref2_start()] {
            out[self.reference_channel][start..start + r.len()].copy_from_slice(&r);
        }
        let ms = self.meas_start();
        out[self.measurement_channel][ms..ms + m.len()].copy_from_slice(&m);
        out
    }
}

/// The result of one analysed capture.
#[derive(Debug, Clone, PartialEq)]
pub struct TimedCapture {
    /// Measurement impulse response; `t0_index` is the reference arrival.
    pub ir: ImpulseResponse,
    /// Mic clock relative to the playback clock, ppm.
    pub drift_ppm: f64,
    /// Time from playback start to the reference's arrival at the mic, s (stream latency +
    /// acoustic delay of the reference driver).
    pub reference_arrival_s: f64,
}

/// Sub-sample position of the largest |sample| in `ir[from..to]`.
fn peak_in(ir: &[f64], from: usize, to: usize) -> Result<f64, MeasureError> {
    let to = to.min(ir.len());
    if from >= to {
        return Err(MeasureError::Invalid(
            "recording too short for the plan".into(),
        ));
    }
    // Extend by the interpolator's reach so the sinc refinement sees real neighbours.
    let (a, b) = (from.saturating_sub(64), (to + 64).min(ir.len()));
    let p = find_peak(&ir[a..b]).ok_or(MeasureError::NoResonance)?;
    Ok(a as f64 + p.position)
}

/// Analyse one recording made with `plan`: find both reference arrivals, correct the drift,
/// deconvolve the measurement and cut its IR with t0 at the reference arrival.
pub fn analyse_capture(
    plan: &CapturePlan,
    recording: &[f64],
) -> Result<TimedCapture, MeasureError> {
    let err = |e: atticus_dsp::DspError| MeasureError::Invalid(e.to_string());
    if plan.max_latency_s >= plan.gap_s {
        return Err(MeasureError::Invalid(
            "max latency must be smaller than the gap".into(),
        ));
    }
    let fs = plan.measurement.sample_rate_hz;
    let max_lat = (plan.max_latency_s * fs) as usize;
    if recording.len() < plan.ref2_start() + max_lat {
        return Err(MeasureError::Invalid(
            "recording is shorter than the plan".into(),
        ));
    }

    // 1. Reference arrivals. The IR index is the delay from playback sample 0.
    let dec_ref = Deconvolver::new(&plan.reference, recording.len()).map_err(err)?;
    let ir_ref = dec_ref
        .impulse_response(recording, 0, recording.len() - 1)
        .map_err(err)?
        .samples;
    let p1 = peak_in(&ir_ref, plan.ref1_start(), plan.ref1_start() + max_lat)?;
    let p2 = peak_in(&ir_ref, plan.ref2_start(), plan.ref2_start() + max_lat)?;

    // 2. Drift from the spacing of the two references; resample to the playback clock.
    let nominal = (plan.ref2_start() - plan.ref1_start()) as f64;
    let eps = (p2 - p1) / nominal - 1.0;
    let corrected = Resampler::default().resample(recording, 1.0 + eps);
    // Find the reference arrival again on the corrected recording. Before correction the
    // reference sweep itself is stretched by ε, which shifts its peak by ≈ ε × (its position
    // within the sweep): −0.45 µs per ppm here, far too much for G5's ±10 µs.
    let dec_ref = Deconvolver::new(&plan.reference, corrected.len()).map_err(err)?;
    let ir_ref = dec_ref
        .impulse_response(&corrected, 0, corrected.len() - 1)
        .map_err(err)?
        .samples;
    let p1c = peak_in(&ir_ref, plan.ref1_start(), plan.ref1_start() + max_lat)?;

    // 3. Measurement IR with t0 at the reference arrival (fractional sample included).
    let dec = Deconvolver::new(&plan.measurement, corrected.len()).map_err(err)?;
    let full = dec
        .impulse_response(&corrected, 0, corrected.len() - 1)
        .map_err(err)?
        .samples;
    let t0 = plan.meas_start() as f64 + (p1c - plan.ref1_start() as f64);
    let pre = (plan.ir_pre_s * fs).round() as usize;
    let len = (plan.ir_len_s * fs).round() as usize;
    let start = t0 - pre as f64;
    if start < 0.0 || start as usize + pre + len >= full.len() {
        return Err(MeasureError::Invalid(
            "impulse response window falls outside the recording".into(),
        ));
    }
    let r = Resampler::default();
    let samples = (0..pre + len)
        .map(|i| r.value_at(&full, start + i as f64))
        .collect();
    Ok(TimedCapture {
        ir: ImpulseResponse {
            samples,
            sample_rate_hz: fs,
            t0_index: pre,
        },
        drift_ppm: eps * 1e6,
        reference_arrival_s: (p1c - plan.ref1_start() as f64) / fs,
    })
}
