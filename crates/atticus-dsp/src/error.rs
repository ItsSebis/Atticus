/// Errors from DSP functions: always a caller mistake (bad parameters or sizes).
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DspError {
    #[error("invalid parameter: {0}")]
    InvalidParameter(String),
    #[error("input of {len} samples exceeds the maximum of {max}")]
    TooLong { len: usize, max: usize },
}

pub(crate) fn invalid<T>(msg: impl Into<String>) -> Result<T, DspError> {
    Err(DspError::InvalidParameter(msg.into()))
}
