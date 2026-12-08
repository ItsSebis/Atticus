//! Project folder: `project.toml` plus subfolders, laid out per
//! docs/decisions/001-one-project-two-cabinets.md:
//!
//! ```text
//! project.toml
//! cabinets/left/measurements/
//! cabinets/right/measurements/
//! designs/
//! ```

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Error;

/// Woofer, Midrange or Tweeter (GLOSSARY.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DriverRole {
    Woofer,
    Midrange,
    Tweeter,
}

/// Which Cabinet of the pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CabinetSide {
    Left,
    Right,
}

impl CabinetSide {
    fn dir_name(self) -> &'static str {
        match self {
            CabinetSide::Left => "left",
            CabinetSide::Right => "right",
        }
    }
}

/// File type of a measurement, from its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasurementKind {
    Frd,
    Zma,
    Wav,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverEntry {
    pub role: DriverRole,
    pub model: String,
}

/// How a captured impulse response was made (ADR 004), so it can be analysed again.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureMeta {
    /// Sample index of t0 (the timing reference's arrival) in the WAV.
    pub t0_index: usize,
    pub sample_rate_hz: f64,
    pub f1_hz: f64,
    pub f2_hz: f64,
    pub drift_ppm: f64,
    pub reference_arrival_s: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeasurementEntry {
    /// Path relative to the project folder.
    pub file: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<DriverRole>,
    #[serde(default)]
    pub note: String,
    /// Present for impulse responses captured by Atticus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<CaptureMeta>,
}

impl MeasurementEntry {
    /// Kind from the file extension (case-insensitive), `None` if unknown.
    pub fn kind(&self) -> Option<MeasurementKind> {
        let ext = self.file.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "frd" => Some(MeasurementKind::Frd),
            "zma" => Some(MeasurementKind::Zma),
            "wav" => Some(MeasurementKind::Wav),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CabinetEntry {
    pub side: CabinetSide,
    #[serde(default)]
    pub measurements: Vec<MeasurementEntry>,
}

/// Contents of `project.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub format_version: u32,
    pub name: String,
    #[serde(default)]
    pub drivers: Vec<DriverEntry>,
    #[serde(default)]
    pub cabinets: Vec<CabinetEntry>,
}

const PROJECT_FILE: &str = "project.toml";

impl Project {
    /// Current `project.toml` format version.
    pub const FORMAT_VERSION: u32 = 1;

    /// New project with a Left and a Right cabinet and no drivers or measurements.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            format_version: Self::FORMAT_VERSION,
            name: name.into(),
            drivers: Vec::new(),
            cabinets: [CabinetSide::Left, CabinetSide::Right]
                .into_iter()
                .map(|side| CabinetEntry {
                    side,
                    measurements: Vec::new(),
                })
                .collect(),
        }
    }

    pub fn cabinet_mut(&mut self, side: CabinetSide) -> Option<&mut CabinetEntry> {
        self.cabinets.iter_mut().find(|c| c.side == side)
    }

    /// Parse and validate `project.toml` contents.
    pub fn from_toml(text: &str) -> Result<Self, Error> {
        let p: Project = toml::from_str(text)?;
        p.validate()?;
        Ok(p)
    }

    /// Serialise to `project.toml` contents.
    pub fn to_toml(&self) -> Result<String, Error> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Load `<dir>/project.toml`.
    pub fn load(dir: &Path) -> Result<Self, Error> {
        Self::from_toml(&crate::read_text(&dir.join(PROJECT_FILE))?)
    }

    /// Validate, create the folder layout and write `<dir>/project.toml` atomically.
    pub fn save(&self, dir: &Path) -> Result<(), Error> {
        self.validate()?;
        let mut dirs = vec![dir.join("designs")];
        dirs.extend(self.cabinets.iter().map(|c| {
            dir.join("cabinets")
                .join(c.side.dir_name())
                .join("measurements")
        }));
        for d in dirs {
            std::fs::create_dir_all(&d).map_err(|source| Error::Io { path: d, source })?;
        }
        crate::write_text_atomic(&dir.join(PROJECT_FILE), &self.to_toml()?)
    }

    fn validate(&self) -> Result<(), Error> {
        let err = |m: String| Err(Error::Project(m));
        if self.format_version != Self::FORMAT_VERSION {
            return err(format!(
                "format_version {} is not supported (this Atticus reads version {})",
                self.format_version,
                Self::FORMAT_VERSION
            ));
        }
        let mut seen = HashSet::new();
        for c in &self.cabinets {
            if !seen.insert(c.side) {
                return err(format!("cabinet '{}' appears twice", c.side.dir_name()));
            }
            for m in &c.measurements {
                let inside = m
                    .file
                    .components()
                    .all(|comp| matches!(comp, Component::Normal(_) | Component::CurDir));
                if m.file.as_os_str().is_empty() || !inside {
                    return err(format!(
                        "measurement path '{}' must be relative and inside the project folder",
                        m.file.display()
                    ));
                }
                if m.kind().is_none() {
                    return err(format!(
                        "measurement '{}' must be .frd, .zma or .wav",
                        m.file.display()
                    ));
                }
            }
        }
        Ok(())
    }
}
