//! Audio device layer for Atticus: enumerates CoreAudio devices, plays a buffer and returns
//! the recorded buffers. Knows nothing about measurements.
//!
//! Rules: no allocation, locking or logging inside audio callbacks; never start playback
//! without an explicit user action.

mod cpal_engine;
mod device;
mod engine;
mod mock;

pub use cpal_engine::CpalEngine;
pub use device::{DeviceInfo, DeviceKind, classify, list_devices};
pub use engine::{AudioError, Capture, CaptureRequest, DEFAULT_LEVEL_LIMIT_DBFS, Duplex};
pub use mock::{MockDuplex, MockPath};
