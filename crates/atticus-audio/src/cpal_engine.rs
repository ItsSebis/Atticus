//! Real hardware via cpal/CoreAudio. Output and input are **separate devices with separate
//! clocks** (ADR 004); this engine only plays and records, timing is done later.
//!
//! Real-time rules: callbacks only pop/push lock-free ring buffers (rtrb) that are fully
//! allocated before the streams start, and touch atomics. No allocation, locks or logging.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::engine::{AudioError, Capture, CaptureRequest, Duplex};

/// The CoreAudio engine. Every `capture` call opens the streams, plays, records and closes
/// them again: simple and robust against hot-plugging between captures.
#[derive(Debug, Default, Clone, Copy)]
pub struct CpalEngine;

fn dev_err(e: impl std::fmt::Display) -> AudioError {
    AudioError::Device(e.to_string())
}

fn find_device(host: &cpal::Host, id: &str) -> Result<cpal::Device, AudioError> {
    let parsed: cpal::DeviceId = id
        .parse()
        .map_err(|_| AudioError::DeviceNotFound(id.to_string()))?;
    host.device_by_id(&parsed)
        .ok_or_else(|| AudioError::DeviceNotFound(id.to_string()))
}

impl Duplex for CpalEngine {
    fn capture(&self, req: &CaptureRequest) -> Result<Capture, AudioError> {
        req.validate()?;
        let host = cpal::default_host();
        let out_dev = find_device(&host, &req.output_device)?;
        let in_dev = find_device(&host, &req.input_device)?;
        let out_ch = out_dev.default_output_config().map_err(dev_err)?.channels();
        let in_ch = in_dev.default_input_config().map_err(dev_err)?.channels();
        if usize::from(out_ch) < req.playback.len() {
            return Err(AudioError::Invalid(format!(
                "output device has {out_ch} channels, the plan needs {}",
                req.playback.len()
            )));
        }
        if req.input_channel >= usize::from(in_ch) {
            return Err(AudioError::Invalid(format!(
                "input device has only {in_ch} channels"
            )));
        }
        let fs = req.sample_rate_hz;
        let frames = req.frames();

        // Playback ring, filled completely before the stream starts.
        let (mut play_tx, mut play_rx) = rtrb::RingBuffer::<f32>::new(frames * usize::from(out_ch));
        for i in 0..frames {
            for c in 0..usize::from(out_ch) {
                let v = req.playback.get(c).map_or(0.0, |ch| ch[i]);
                // Capacity is exactly frames × channels, so this cannot fail.
                let _ = play_tx.push(v);
            }
        }
        // Record ring: playback + record_after + 1 s margin.
        let rec_frames =
            ((frames as f64 / f64::from(fs) + req.record_after_s + 1.0) * f64::from(fs)) as usize;
        let (mut rec_tx, mut rec_rx) =
            rtrb::RingBuffer::<f32>::new(rec_frames * usize::from(in_ch));

        let played_all = Arc::new(AtomicBool::new(false));
        let overruns = Arc::new(AtomicUsize::new(0));
        let stream_errors = Arc::new(AtomicUsize::new(0));

        let cfg = |channels| cpal::StreamConfig {
            channels,
            sample_rate: fs,
            buffer_size: cpal::BufferSize::Default,
        };

        let (ov, er) = (Arc::clone(&overruns), Arc::clone(&stream_errors));
        let input = in_dev
            .build_input_stream(
                cfg(in_ch),
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    for &v in data {
                        if rec_tx.push(v).is_err() {
                            ov.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                },
                move |_err| {
                    er.fetch_add(1, Ordering::Relaxed);
                },
                None,
            )
            .map_err(dev_err)?;

        let (done, er) = (Arc::clone(&played_all), Arc::clone(&stream_errors));
        let output = out_dev
            .build_output_stream(
                cfg(out_ch),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    for s in data.iter_mut() {
                        *s = match play_rx.pop() {
                            Ok(v) => v,
                            Err(_) => {
                                done.store(true, Ordering::Relaxed);
                                0.0
                            }
                        };
                    }
                },
                move |_err| {
                    er.fetch_add(1, Ordering::Relaxed);
                },
                None,
            )
            .map_err(dev_err)?;

        // Input first so the recording starts before any sound can arrive.
        input.play().map_err(dev_err)?;
        output.play().map_err(dev_err)?;

        let deadline =
            Instant::now() + Duration::from_secs_f64(frames as f64 / f64::from(fs) + 5.0);
        while !played_all.load(Ordering::Relaxed) {
            if Instant::now() > deadline {
                return Err(AudioError::Timeout);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_secs_f64(req.record_after_s));
        drop(output);
        drop(input);

        let mut samples = Vec::with_capacity(rec_frames);
        let mut i = 0usize;
        while let Ok(v) = rec_rx.pop() {
            if i % usize::from(in_ch) == req.input_channel {
                samples.push(f64::from(v));
            }
            i += 1;
        }
        Ok(Capture {
            samples,
            sample_rate_hz: fs,
            underruns: stream_errors.load(Ordering::Relaxed),
            overruns: overruns.load(Ordering::Relaxed),
        })
    }
}
