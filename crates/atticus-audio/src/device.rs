//! Device enumeration and recognising the two measurement devices.

use cpal::traits::{DeviceTrait, HostTrait};

use crate::engine::AudioError;

/// What a device is to Atticus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    /// miniDSP UMIK-1 measurement microphone.
    Umik1,
    /// Dayton Audio DATS V3 (shows up as a generic "USB Audio Codec", GOAL.md §2).
    Dats,
    Other,
}

/// Recognise a device from its name. The DATS match is by GOAL.md's "USB Audio Codec" name,
/// which other cheap USB codecs share; the UI shows it as "probably DATS V3".
pub fn classify(name: &str) -> DeviceKind {
    let n = name.to_ascii_lowercase();
    if n.contains("umik-1") || n.contains("umik1") {
        DeviceKind::Umik1
    } else if n.contains("usb audio codec") || n.contains("dats") {
        DeviceKind::Dats
    } else {
        DeviceKind::Other
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceInfo {
    /// Stable id, for `CaptureRequest`.
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub input_channels: u16,
    pub output_channels: u16,
    pub default_sample_rate_hz: Option<u32>,
}

/// All devices of the default host (CoreAudio on macOS).
pub fn list_devices() -> Result<Vec<DeviceInfo>, AudioError> {
    let host = cpal::default_host();
    let devices = host
        .devices()
        .map_err(|e| AudioError::Device(e.to_string()))?;
    let mut out = Vec::new();
    for d in devices {
        let Ok(id) = d.id() else { continue };
        let name = d
            .description()
            .map_or_else(|_| id.to_string(), |desc| desc.name().to_string());
        let input = d.default_input_config().ok();
        let output = d.default_output_config().ok();
        out.push(DeviceInfo {
            id: id.to_string(),
            kind: classify(&name),
            input_channels: input.as_ref().map_or(0, |c| c.channels()),
            output_channels: output.as_ref().map_or(0, |c| c.channels()),
            default_sample_rate_hz: output.or(input).map(|c| c.sample_rate()),
            name,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_measurement_devices() {
        assert_eq!(classify("Umik-1  Gain: 18dB"), DeviceKind::Umik1);
        assert_eq!(classify("UMIK-1"), DeviceKind::Umik1);
        assert_eq!(classify("USB Audio Codec"), DeviceKind::Dats);
        assert_eq!(classify("MacBook Pro Speakers"), DeviceKind::Other);
    }

    #[test]
    #[ignore = "needs CoreAudio devices; run with --ignored"]
    fn lists_devices_on_this_machine() {
        let d = list_devices().unwrap();
        for x in &d {
            eprintln!("{x:?}");
        }
        assert!(!d.is_empty());
    }
}
