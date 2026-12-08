//! File formats for Atticus: FRD, ZMA, WAV, the miniDSP UMIK-1 calibration file and the
//! project folder (`project.toml` + measurements + designs).
//!
//! No UI, no audio I/O, no global state.

mod error;
mod project;
mod response;
mod table;
mod umik;
mod wav;

pub use error::{Error, ParseErrorKind};
pub use project::{
    CabinetEntry, CabinetSide, CaptureMeta, DriverEntry, DriverRole, MeasurementEntry,
    MeasurementKind, Project,
};
pub use response::{Frd, Zma};
pub use umik::UmikCalibration;
pub use wav::Wav;

use std::path::Path;

/// Read a whole text file, attaching the path to I/O errors.
pub(crate) fn read_text(path: &Path) -> Result<String, Error> {
    std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Write a whole text file via a temporary sibling and rename, so a crash never leaves a
/// half-written file behind.
pub(crate) fn write_text_atomic(path: &Path, text: &str) -> Result<(), Error> {
    let io_err = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(io_err)?;
    std::fs::rename(&tmp, path).map_err(io_err)
}
