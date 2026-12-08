//! WAV read/write for impulse responses and raw captures.

use std::path::Path;

use crate::error::Error;

/// Audio samples per channel, normalised to [-1, 1], with the sample rate.
#[derive(Debug, Clone, PartialEq)]
pub struct Wav {
    sample_rate_hz: u32,
    channels: Vec<Vec<f64>>,
}

impl Wav {
    /// Build from per-channel samples. Needs ≥ 1 channel, equal lengths and a rate > 0.
    pub fn new(sample_rate_hz: u32, channels: Vec<Vec<f64>>) -> Result<Self, Error> {
        if sample_rate_hz == 0 {
            return Err(Error::InvalidData("sample rate must be > 0".into()));
        }
        let Some(first) = channels.first() else {
            return Err(Error::InvalidData("no channels".into()));
        };
        if channels.iter().any(|c| c.len() != first.len()) {
            return Err(Error::InvalidData("channels have different lengths".into()));
        }
        if u16::try_from(channels.len()).is_err() {
            return Err(Error::InvalidData("too many channels".into()));
        }
        Ok(Self {
            sample_rate_hz,
            channels,
        })
    }

    /// Read a WAV file (16/24/32-bit int or 32-bit float). Integer samples are scaled by
    /// 2^(bits−1), so full-scale negative maps to −1.0.
    pub fn read(path: &Path) -> Result<Self, Error> {
        let mut reader = hound::WavReader::open(path).map_err(|e| match e {
            hound::Error::IoError(source) => Error::Io {
                path: path.to_path_buf(),
                source,
            },
            other => Error::Wav(other),
        })?;
        let spec = reader.spec();
        let n_ch = usize::from(spec.channels);
        let interleaved: Vec<f64> = match spec.sample_format {
            hound::SampleFormat::Float => reader
                .samples::<f32>()
                .map(|s| s.map(f64::from))
                .collect::<Result<_, _>>()?,
            hound::SampleFormat::Int => {
                let scale = f64::from(1u32 << (spec.bits_per_sample.clamp(1, 32) - 1));
                reader
                    .samples::<i32>()
                    .map(|s| s.map(|v| f64::from(v) / scale))
                    .collect::<Result<_, _>>()?
            }
        };
        let mut channels = vec![Vec::with_capacity(interleaved.len() / n_ch.max(1)); n_ch];
        for (i, s) in interleaved.into_iter().enumerate() {
            channels[i % n_ch].push(s);
        }
        Self::new(spec.sample_rate, channels)
    }

    /// Write as 32-bit float WAV. Values are rounded to f32; that is the precision of the
    /// format, not a bug.
    pub fn write(&self, path: &Path) -> Result<(), Error> {
        let spec = hound::WavSpec {
            // Checked in `new`.
            channels: u16::try_from(self.channels.len()).unwrap_or(u16::MAX),
            sample_rate: self.sample_rate_hz,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(path, spec)?;
        for i in 0..self.len() {
            for ch in &self.channels {
                // Narrowing to the file format's precision is intended.
                w.write_sample(ch[i] as f32)?;
            }
        }
        w.finalize()?;
        Ok(())
    }

    pub fn sample_rate_hz(&self) -> u32 {
        self.sample_rate_hz
    }

    pub fn channels(&self) -> &[Vec<f64>] {
        &self.channels
    }

    /// Samples per channel.
    pub fn len(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
