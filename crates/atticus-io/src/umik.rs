//! miniDSP UMIK-1 calibration file.
//!
//! Format as understood so far (hand-made fixtures; to be checked against the owner's real
//! file, see STATUS.md): the first line is a header such as
//! `"Sens Factor =-1.378dB, AGain =18dB, SERNO: 7000000"` (quotes and `AGain` optional),
//! followed by `frequency dB` rows. The 0° and 90° files share the format.

use std::path::Path;

use crate::error::Error;
use crate::table::{self, Options};

/// A parsed UMIK-1 calibration file. How the correction is applied (sign, interpolation)
/// is decided in `atticus-measure`, not here.
#[derive(Debug, Clone, PartialEq)]
pub struct UmikCalibration {
    sens_factor_db: f64,
    a_gain_db: Option<f64>,
    serial: Option<String>,
    freq_hz: Vec<f64>,
    correction_db: Vec<f64>,
}

/// Find `key`, then `=`, and parse the number that follows up to `dB`.
fn header_db(header: &str, key: &str) -> Result<Option<f64>, Error> {
    let lower = header.to_ascii_lowercase();
    let Some(pos) = lower.find(&key.to_ascii_lowercase()) else {
        return Ok(None);
    };
    let rest = &header[pos + key.len()..];
    let rest = rest.trim_start();
    let rest = rest
        .strip_prefix('=')
        .ok_or_else(|| Error::CalibrationHeader(format!("no '=' after '{key}'")))?;
    let end = rest
        .to_ascii_lowercase()
        .find("db")
        .ok_or_else(|| Error::CalibrationHeader(format!("no 'dB' after '{key}'")))?;
    let num = rest[..end].trim();
    num.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(Some)
        .ok_or_else(|| Error::CalibrationHeader(format!("'{num}' is not a number")))
}

fn header_serial(header: &str) -> Option<String> {
    let pos = header.to_ascii_uppercase().find("SERNO")?;
    let rest = header[pos + "SERNO".len()..].trim_start();
    let rest = rest.strip_prefix(':').unwrap_or(rest).trim_start();
    let serial: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    (!serial.is_empty()).then_some(serial)
}

impl UmikCalibration {
    /// Parse file contents.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let (header_line_idx, header) = text
            .lines()
            .enumerate()
            .find(|(_, l)| !l.trim().is_empty())
            .ok_or(Error::Empty)?;
        let sens_factor_db = header_db(header, "Sens Factor")?
            .ok_or_else(|| Error::CalibrationHeader("missing 'Sens Factor'".into()))?;
        let a_gain_db = header_db(header, "AGain")?;
        let serial = header_serial(header);

        // Parse the rest, keeping line numbers relative to the whole file.
        let rest: String = text
            .lines()
            .enumerate()
            .map(|(i, l)| if i <= header_line_idx { "" } else { l })
            .collect::<Vec<_>>()
            .join("\n");
        let t = table::parse(
            &rest,
            &Options {
                max_columns: 2,
                non_negative_values: false,
            },
        )?;
        Ok(Self {
            sens_factor_db,
            a_gain_db,
            serial,
            freq_hz: t.freq_hz,
            correction_db: t.values,
        })
    }

    /// Read and parse a file.
    pub fn read(path: &Path) -> Result<Self, Error> {
        Self::parse(&crate::read_text(path)?)
    }

    /// Sensitivity factor from the header, dB.
    pub fn sens_factor_db(&self) -> f64 {
        self.sens_factor_db
    }

    /// Analog gain the calibration refers to, dB, if stated.
    pub fn a_gain_db(&self) -> Option<f64> {
        self.a_gain_db
    }

    /// Microphone serial number, if stated.
    pub fn serial(&self) -> Option<&str> {
        self.serial.as_deref()
    }

    pub fn freq_hz(&self) -> &[f64] {
        &self.freq_hz
    }

    /// Calibration value per frequency, dB, exactly as in the file.
    pub fn correction_db(&self) -> &[f64] {
        &self.correction_db
    }
}
