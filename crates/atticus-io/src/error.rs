use std::path::PathBuf;

/// Errors from reading or writing Atticus files.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot access {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("line {line}: {kind}")]
    Parse { line: usize, kind: ParseErrorKind },
    #[error("file contains no data rows")]
    Empty,
    #[error("invalid data: {0}")]
    InvalidData(String),
    #[error("UMIK-1 calibration header: {0}")]
    CalibrationHeader(String),
    #[error("WAV: {0}")]
    Wav(#[from] hound::Error),
    #[error("project.toml: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("project.toml could not be written: {0}")]
    TomlWrite(#[from] toml::ser::Error),
    #[error("project: {0}")]
    Project(String),
}

/// What went wrong on one line of a numeric text file (FRD, ZMA, calibration).
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ParseErrorKind {
    #[error("'{token}' is not a number")]
    NotANumber { token: String },
    #[error("expected {expected} columns like the first data row, found {found}")]
    ColumnCount { expected: usize, found: usize },
    #[error("{0} columns; expected frequency, magnitude and optional phase")]
    UnsupportedColumnCount(usize),
    #[error("frequency must be strictly increasing")]
    FrequencyNotIncreasing,
    #[error("frequency must be greater than 0 Hz")]
    FrequencyNotPositive,
    #[error("NaN or infinite value")]
    NonFinite,
    #[error("negative magnitude")]
    NegativeMagnitude,
    #[error(
        "looks like a decimal comma (e.g. '85,2'); export with a decimal point or change the locale"
    )]
    DecimalComma,
}
