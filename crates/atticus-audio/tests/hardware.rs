//! Hardware tests (GOAL.md G1). They play sound: run them only when the human says the
//! hardware is connected (CLAUDE.md):
//!
//! ```sh
//! cargo test -p atticus-audio --test hardware -- --ignored --nocapture
//! ```
//!
//! Uses the default output device and the first UMIK-1. Keep the amplifier volume low; the
//! sweep is −30 dBFS.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use atticus_audio::{CaptureRequest, CpalEngine, DeviceKind, Duplex, list_devices};
use atticus_dsp::LogSweep;

fn umik_and_default_output() -> (String, String) {
    use cpal::traits::{DeviceTrait, HostTrait};
    let devices = list_devices().unwrap();
    let umik = devices
        .iter()
        .find(|d| d.kind == DeviceKind::Umik1 && d.input_channels > 0)
        .expect("no UMIK-1 found");
    let out = cpal::default_host()
        .default_output_device()
        .expect("no default output");
    (out.id().unwrap().to_string(), umik.id.clone())
}

#[test]
#[ignore = "plays sound; needs UMIK-1 and an output device"]
fn g1_twenty_ten_second_sweeps_without_xruns() {
    let (out, inp) = umik_and_default_output();
    let sweep: Vec<f32> = LogSweep::new(20.0, 20_000.0, 10.0, 48_000.0)
        .unwrap()
        .generate()
        .iter()
        .map(|&v| v as f32)
        .collect();
    for run in 1..=20 {
        let req = CaptureRequest::new(&out, &inp, 48_000, vec![sweep.clone(), sweep.clone()]);
        let c = CpalEngine.capture(&req).unwrap();
        eprintln!(
            "run {run}: {} samples, {} stream errors, {} overruns",
            c.samples.len(),
            c.underruns,
            c.overruns
        );
        assert_eq!(c.underruns, 0, "stream errors in run {run}");
        assert_eq!(c.overruns, 0, "overruns in run {run}");
        assert!(
            c.samples.len() >= sweep.len(),
            "recording too short in run {run}"
        );
    }
}
