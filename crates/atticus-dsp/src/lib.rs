//! Signal processing for Atticus: sweep generation, deconvolution, windowing, FFT,
//! fractional-octave smoothing, minimum phase and clock-drift handling.
//!
//! Pure math: no UI, no audio I/O, no file dialogs, no global state. All math in `f64`.
