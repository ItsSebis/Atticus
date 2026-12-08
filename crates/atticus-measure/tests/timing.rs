//! ADR 004 / GOAL.md G5 without hardware: the acoustic timing reference must give the same
//! relative arrival time (±10 µs) whatever the stream latency and clock drift.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use atticus_dsp::{LogSweep, find_peak};
use atticus_io::DriverRole;
use atticus_measure::{CapturePlan, SweepRequest, analyse_capture};

const FS: f64 = 48_000.0;

/// One simulated capture. The reference tweeter is `d_ref_s` from the mic, the device under
/// test `d_dut_s` (and `gain` louder); the recording starts `latency_s` after playback (minus
/// nothing: latency already includes all buffering); the mic clock runs at FS·(1+drift).
fn simulate(
    plan: &CapturePlan,
    d_ref_s: f64,
    d_dut_s: f64,
    gain: f64,
    latency_s: f64,
    drift_ppm: f64,
) -> Vec<f64> {
    let eps = drift_ppm * 1e-6;
    let (r1, m, r2) = (
        plan.ref1_start() as f64 / FS,
        plan.meas_start() as f64 / FS,
        plan.ref2_start() as f64 / FS,
    );
    let len = plan.len_samples() + (0.3 * FS) as usize;
    (0..len)
        .map(|n| {
            // True playback time of recorded sample n.
            let t = n as f64 / (FS * (1.0 + eps)) - latency_s;
            plan.reference.value_at(t - r1 - d_ref_s)
                + plan.reference.value_at(t - r2 - d_ref_s)
                + gain * plan.measurement.value_at(t - m - d_dut_s)
        })
        .collect()
}

fn plan() -> CapturePlan {
    let meas = LogSweep::new(20.0, 20_000.0, 3.0, FS).unwrap();
    CapturePlan::new(meas)
}

#[test]
fn relative_arrival_is_reproducible_within_10_us_despite_latency_and_drift() {
    let p = plan();
    // Tweeter (reference) 2.90 ms from the mic, woofer 3.13 ms: the woofer arrives 230 µs later.
    let (d_ref, d_dut) = (2.90e-3, 3.13e-3);
    let mut arrivals = Vec::new();
    for (latency, drift) in [(0.0373, 15.0), (0.0819, -20.0), (0.01205, 5.0)] {
        let rec = simulate(&p, d_ref, d_dut, 3.0, latency, drift);
        let c = analyse_capture(&p, &rec).unwrap();
        assert!(
            (c.drift_ppm - drift).abs() < 0.5,
            "drift {} vs {drift}",
            c.drift_ppm
        );
        let peak = find_peak(&c.ir.samples).unwrap();
        let arrival_s = (peak.position - c.ir.t0_index as f64) / FS;
        eprintln!(
            "latency {latency} drift {drift}: est drift {:.3} ppm, arrival {:.2} µs (truth 230), ref arrival {:.3} ms",
            c.drift_ppm,
            arrival_s * 1e6,
            c.reference_arrival_s * 1e3
        );
        arrivals.push(arrival_s);
        // Matches the truth too, not just itself.
        assert!(
            (arrival_s - (d_dut - d_ref)).abs() < 10e-6,
            "latency {latency}, drift {drift}: {:.2} µs vs 230 µs",
            arrival_s * 1e6
        );
    }
    let spread = arrivals.iter().copied().fold(f64::MIN, f64::max)
        - arrivals.iter().copied().fold(f64::MAX, f64::min);
    assert!(spread < 10e-6, "spread {:.2} µs", spread * 1e6);
}

#[test]
fn playback_puts_sweeps_on_the_right_channels() {
    let p = plan();
    let out = p.playback();
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].len(), p.len_samples());
    let peak = |ch: &[f64], a: usize, b: usize| ch[a..b].iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let ref_len = p.reference.len_samples();
    // Reference channel: both reference sweeps, nothing during the measurement sweep.
    assert!(peak(&out[0], p.ref1_start(), p.ref1_start() + ref_len) > 0.0);
    assert!(peak(&out[0], p.ref2_start(), p.ref2_start() + ref_len) > 0.0);
    assert_eq!(peak(&out[0], p.meas_start(), p.ref2_start()), 0.0);
    // Measurement channel: only the measurement sweep.
    assert_eq!(peak(&out[1], 0, p.meas_start()), 0.0);
    assert!(peak(&out[1], p.meas_start(), p.ref2_start()) > 0.0);
    // Never louder than the default −30 dBFS.
    let max = out
        .iter()
        .flat_map(|c| c.iter())
        .fold(0.0f64, |m, v| m.max(v.abs()));
    assert!(max <= 10f64.powf(-30.0 / 20.0) + 1e-12);
}

#[test]
fn same_channel_when_the_tweeter_is_measured() {
    let mut p = plan();
    p.measurement_channel = p.reference_channel;
    let out = p.playback();
    assert!(out[1].iter().all(|v| *v == 0.0));
}

#[test]
fn tweeter_sweeps_stay_above_2_khz_unless_overridden() {
    let req = |role, f1, ov| SweepRequest {
        role,
        f1_hz: f1,
        f2_hz: 20_000.0,
        duration_s: 3.0,
        sample_rate_hz: FS,
        override_tweeter_limit: ov,
    };
    assert!(req(DriverRole::Tweeter, 500.0, false).sweep().is_err());
    assert!(req(DriverRole::Tweeter, 2000.0, false).sweep().is_ok());
    assert!(req(DriverRole::Tweeter, 500.0, true).sweep().is_ok());
    assert!(req(DriverRole::Woofer, 10.0, false).sweep().is_ok());
    // Always the default −30 dBFS.
    assert_eq!(
        req(DriverRole::Woofer, 10.0, false)
            .sweep()
            .unwrap()
            .level_dbfs,
        -30.0
    );
}
