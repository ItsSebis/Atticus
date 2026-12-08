/// Errors from building or simulating a crossover.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum XoverError {
    #[error("invalid element: {0}")]
    InvalidElement(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("{0} has no phase column; phase is needed for summation")]
    MissingPhase(&'static str),
    #[error("file: {0}")]
    File(String),
    #[error(transparent)]
    Dsp(#[from] atticus_dsp::DspError),
}
