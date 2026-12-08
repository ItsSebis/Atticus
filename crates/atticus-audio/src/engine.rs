//! The engine interface: play a multichannel buffer on one device, record one channel of
//! another, return the samples.

/// Playback is refused above this peak level unless the request raises the limit on purpose
/// (CLAUDE.md: default output level −30 dBFS; never raise the default).
pub const DEFAULT_LEVEL_LIMIT_DBFS: f64 = -30.0;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AudioError {
    #[error("audio device not found: {0}")]
    DeviceNotFound(String),
    #[error("audio device error: {0}")]
    Device(String),
    #[error("playback peak {peak_dbfs:.1} dBFS is above the limit of {limit_dbfs:.1} dBFS")]
    TooLoud { peak_dbfs: f64, limit_dbfs: f64 },
    #[error("invalid capture request: {0}")]
    Invalid(String),
    #[error("capture timed out")]
    Timeout,
}

/// One play-and-record job.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureRequest {
    /// Device ids as returned by `list_devices`.
    pub output_device: String,
    pub input_device: String,
    pub sample_rate_hz: u32,
    /// One Vec per output channel, all the same length, full scale = 1.0.
    pub playback: Vec<Vec<f32>>,
    /// Which input channel to keep (UMIK-1: 0).
    pub input_channel: usize,
    /// Keep recording this long after the playback buffer has been sent, s.
    pub record_after_s: f64,
    /// Highest allowed playback peak, dBFS.
    pub level_limit_dbfs: f64,
}

impl CaptureRequest {
    pub fn new(
        output_device: impl Into<String>,
        input_device: impl Into<String>,
        sample_rate_hz: u32,
        playback: Vec<Vec<f32>>,
    ) -> Self {
        Self {
            output_device: output_device.into(),
            input_device: input_device.into(),
            sample_rate_hz,
            playback,
            input_channel: 0,
            record_after_s: 0.5,
            level_limit_dbfs: DEFAULT_LEVEL_LIMIT_DBFS,
        }
    }

    /// Frames (samples per channel) of playback.
    pub fn frames(&self) -> usize {
        self.playback.first().map_or(0, Vec::len)
    }

    /// Check shape and level. Every engine calls this before touching a device.
    pub fn validate(&self) -> Result<(), AudioError> {
        if self.playback.is_empty() || self.frames() == 0 {
            return Err(AudioError::Invalid("empty playback buffer".into()));
        }
        if self.playback.iter().any(|c| c.len() != self.frames()) {
            return Err(AudioError::Invalid(
                "playback channels differ in length".into(),
            ));
        }
        if self.sample_rate_hz == 0 || self.record_after_s.is_nan() || self.record_after_s < 0.0 {
            return Err(AudioError::Invalid("bad sample rate or record time".into()));
        }
        let peak = self.playback.iter().flatten().fold(0.0f32, |m, v| {
            if v.is_finite() {
                m.max(v.abs())
            } else {
                f32::INFINITY
            }
        });
        let peak_dbfs = 20.0 * f64::from(peak).log10();
        // 0.01 dB of slack for float rounding of a sweep generated at exactly the limit.
        if peak_dbfs > self.level_limit_dbfs + 0.01 {
            return Err(AudioError::TooLoud {
                peak_dbfs,
                limit_dbfs: self.level_limit_dbfs,
            });
        }
        Ok(())
    }
}

/// A finished recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Capture {
    /// The chosen input channel, full scale = 1.0.
    pub samples: Vec<f64>,
    pub sample_rate_hz: u32,
    /// Output callback ran out of data before the buffer ended (should stay 0).
    pub underruns: usize,
    /// Input samples dropped because the record buffer was full (should stay 0).
    pub overruns: usize,
}

/// Plays a buffer and records. Implemented by real hardware and by a simulation.
pub trait Duplex {
    fn capture(&self, request: &CaptureRequest) -> Result<Capture, AudioError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(level: f32) -> CaptureRequest {
        CaptureRequest::new("out", "in", 48_000, vec![vec![0.0, level, -level]; 2])
    }

    #[test]
    fn level_guard_refuses_anything_above_minus_30_dbfs_by_default() {
        assert!(req(0.0316).validate().is_ok()); // −30.0 dBFS
        assert!(matches!(
            req(0.05).validate(),
            Err(AudioError::TooLoud { .. })
        ));
        let mut loud = req(0.5);
        loud.level_limit_dbfs = -3.0; // explicit, deliberate
        assert!(loud.validate().is_ok());
        assert!(matches!(
            req(f32::NAN).validate(),
            Err(AudioError::TooLoud { .. })
        ));
    }

    #[test]
    fn shape_checks() {
        let mut r = req(0.01);
        r.playback[1].pop();
        assert!(r.validate().is_err());
        assert!(
            CaptureRequest::new("o", "i", 48_000, vec![])
                .validate()
                .is_err()
        );
    }
}
