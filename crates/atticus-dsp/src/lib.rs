//! Signal processing for Atticus: sweep generation, deconvolution, windowing, FFT,
//! fractional-octave smoothing, minimum phase and clock-drift handling.
//!
//! Pure math: no UI, no audio I/O, no file dialogs, no global state. All math in `f64`.

mod deconv;
mod error;
mod fft;
mod minphase;
mod optim;
mod peak;
mod resample;
mod smoothing;
mod sweep;
mod types;
mod window;

pub use deconv::Deconvolver;
pub use error::DspError;
pub use minphase::{MinPhaseOptions, excess_delay_s, min_phase, min_phase_uniform};
pub use num_complex::Complex64;
pub use optim::nelder_mead_with_restarts;
pub use peak::{Peak, find_peak};
pub use resample::Resampler;
pub use smoothing::{SmoothingMode, smooth};
pub use sweep::LogSweep;
pub use types::{FreqResponse, ImpulseResponse, log_grid, unwrap_phase};
pub use window::Window;
