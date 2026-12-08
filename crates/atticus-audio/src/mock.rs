//! A simulated duplex device for tests: each output channel reaches the mic through its own
//! acoustic delay and gain; the recording starts after a latency and runs on a drifting clock.

use atticus_dsp::Resampler;

use crate::engine::{AudioError, Capture, CaptureRequest, Duplex};

/// The acoustic path from one output channel to the mic.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MockPath {
    pub delay_s: f64,
    pub gain: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MockDuplex {
    /// One path per output channel; missing channels are silent.
    pub paths: Vec<MockPath>,
    /// How long the recording runs before the first played sample leaves the output, s.
    /// Positive, as with `CpalEngine`, which starts the input stream first: sounds appear
    /// later in the recording than in the playback buffer.
    pub latency_s: f64,
    /// Mic clock error, ppm (positive = mic runs fast).
    pub drift_ppm: f64,
}

impl Duplex for MockDuplex {
    fn capture(&self, req: &CaptureRequest) -> Result<Capture, AudioError> {
        req.validate()?;
        let fs = f64::from(req.sample_rate_hz);
        let eps = self.drift_ppm * 1e-6;
        let chans: Vec<Vec<f64>> = req
            .playback
            .iter()
            .map(|c| c.iter().map(|&v| f64::from(v)).collect())
            .collect();
        let n_out = ((req.frames() as f64 / fs + req.record_after_s) * fs * (1.0 + eps)) as usize;
        let r = Resampler::default();
        let samples = (0..n_out)
            .map(|n| {
                // Playback time of recorded sample n.
                let t = n as f64 / (fs * (1.0 + eps)) - self.latency_s;
                chans
                    .iter()
                    .zip(&self.paths)
                    .map(|(c, p)| p.gain * r.value_at(c, (t - p.delay_s) * fs))
                    .sum()
            })
            .collect();
        Ok(Capture {
            samples,
            sample_rate_hz: req.sample_rate_hz,
            underruns: 0,
            overruns: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_an_impulse_by_path_delay_plus_latency() {
        let mut ch = vec![0.0f32; 4800];
        ch[100] = 0.03;
        let m = MockDuplex {
            paths: vec![MockPath {
                delay_s: 0.001,
                gain: 2.0,
            }],
            latency_s: 0.0005, // recording starts 0.5 ms before playback
            drift_ppm: 0.0,
        };
        let c = m
            .capture(&CaptureRequest::new("o", "i", 48_000, vec![ch]))
            .unwrap();
        // 100 samples + 1 ms (48) + 0.5 ms (24) = 172.
        let (i, v) = c
            .samples
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap();
        assert_eq!(i, 172);
        assert!((v - 0.06).abs() < 1e-6);
    }

    #[test]
    fn refuses_loud_playback() {
        let m = MockDuplex {
            paths: vec![],
            latency_s: 0.0,
            drift_ppm: 0.0,
        };
        assert!(
            m.capture(&CaptureRequest::new("o", "i", 48_000, vec![vec![0.5]]))
                .is_err()
        );
    }
}
