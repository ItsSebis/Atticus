//! Glue between the audio engine and the measurement maths: play a `CapturePlan` through any
//! `Duplex` engine and analyse the recording (ADR 004). The UI calls this only from an
//! explicit user action.

use atticus_audio::{AudioError, CaptureRequest, Duplex};
use atticus_measure::{CapturePlan, MeasureError, TimedCapture, analyse_capture};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CaptureError {
    #[error(transparent)]
    Audio(#[from] AudioError),
    #[error(transparent)]
    Analysis(#[from] MeasureError),
    #[error("{0} input samples were dropped; the measurement is not usable")]
    Dropouts(usize),
}

/// Play `plan` on `output`, record `input`, return the timed impulse response.
pub fn capture_driver(
    engine: &dyn Duplex,
    plan: &CapturePlan,
    output: &str,
    input: &str,
) -> Result<TimedCapture, CaptureError> {
    let playback: Vec<Vec<f32>> = plan
        .playback()
        .into_iter()
        // Narrowing to the device's sample format.
        .map(|c| c.into_iter().map(|v| v as f32).collect())
        .collect();
    let fs = plan.measurement.sample_rate_hz.round() as u32;
    let mut req = CaptureRequest::new(output, input, fs, playback);
    req.record_after_s = plan.max_latency_s + 0.2;
    let rec = engine.capture(&req)?;
    if rec.overruns > 0 {
        return Err(CaptureError::Dropouts(rec.overruns));
    }
    Ok(analyse_capture(plan, &rec.samples)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atticus_audio::{MockDuplex, MockPath};
    use atticus_dsp::{LogSweep, find_peak};

    #[test]
    fn mock_capture_gives_the_same_relative_arrival_every_time() {
        let plan = CapturePlan::new(LogSweep::new(20.0, 20_000.0, 2.0, 48_000.0).unwrap());
        let mut arrivals = Vec::new();
        for (latency, drift) in [(0.031, 12.0), (0.077, -18.0), (0.009, 3.0)] {
            let engine = MockDuplex {
                // Channel 0: reference tweeter at 2.90 ms; channel 1: woofer at 3.13 ms.
                paths: vec![
                    MockPath {
                        delay_s: 2.90e-3,
                        gain: 1.0,
                    },
                    MockPath {
                        delay_s: 3.13e-3,
                        gain: 2.0,
                    },
                ],
                latency_s: latency,
                drift_ppm: drift,
            };
            let c = capture_driver(&engine, &plan, "out", "in").unwrap();
            let p = find_peak(&c.ir.samples).unwrap();
            arrivals.push((p.position - c.ir.t0_index as f64) / 48_000.0);
        }
        for a in &arrivals {
            // 230 µs later than the reference, ±10 µs (G5).
            assert!((a - 230e-6).abs() < 10e-6, "{} µs", a * 1e6);
        }
    }

    #[test]
    fn loud_plans_never_reach_the_engine() {
        let mut plan = CapturePlan::new(LogSweep::new(20.0, 20_000.0, 1.0, 48_000.0).unwrap());
        plan.measurement = plan.measurement.clone().with_level_dbfs(-6.0).unwrap();
        let engine = MockDuplex {
            paths: vec![],
            latency_s: 0.0,
            drift_ppm: 0.0,
        };
        assert!(matches!(
            capture_driver(&engine, &plan, "o", "i"),
            Err(CaptureError::Audio(AudioError::TooLoud { .. }))
        ));
    }
}
