//! Audio device layer for Atticus: enumerates CoreAudio devices, plays a buffer and returns
//! the recorded buffers. Knows nothing about measurements.
//!
//! Rules: no allocation, locking or logging inside audio callbacks; never start playback
//! without an explicit user action.
