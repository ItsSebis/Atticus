# 004 — Acoustic timing reference with drift bracketing

## Context
The UMIK-1 is a USB microphone with its own clock; playback goes through a different device
(Mac output → Fosi amplifier). There is no shared clock and no electrical loopback
(GOAL.md §2). The latency between "start playback" and "first recorded sample" changes on
every run, and the two clocks differ by a few ppm. Relative phase between drivers (G5:
arrival times reproducible within ±10 µs) needs a common time base anyway.

Drift matters even within one capture. At 20 ppm, a capture of 6 s drifts by 120 µs,
twelve times the G5 budget.

## Decision
Every driver capture plays one buffer on a **stereo** output:

```
reference ch:  [ref sweep]                               [ref sweep]
measure ch:                [measurement sweep          ]
               |<-gap->|                          |<-gap->|
```

- The **reference** is a short sweep (default 2–20 kHz, 0.5 s, −30 dBFS) through a fixed
  reference driver: the **tweeter**, which never moves and is always connected to the
  reference channel through its protection capacitor. When the tweeter itself is the device
  under test, both sweeps play on the reference channel.
- **Drift:** the two reference IR peaks (sub-sample, sinc-interpolated) are a known number of
  playback samples apart. Their measured spacing gives the drift ε. The recording is
  resampled by 1 + ε (windowed sinc) before anything else.
- **t0** is the arrival of the first reference peak, **found again on the drift-corrected
  recording**. Before correction, the reference sweep itself is time-stretched by ε, and that
  shifts its peak by ≈ ε × its position in the sweep: −0.45 µs/ppm in the simulation, enough
  to break G5 at 20 ppm. With the peak found after correction, three simulated captures with
  different latency and ±20 ppm drift agree within 0.5 µs.
- The measurement IR is cut out so that its t0 sits at the same acoustic instant as the
  reference arrival, including the fractional sample. Every driver measured this way shares
  one time base, as long as the mic and the tweeter stay put.
- Everything above is pure maths in `atticus-measure` (`timing`). `atticus-audio` only plays a
  multichannel buffer and returns the recording, with no timing logic.

## Consequences
- The amplifier needs **two channels**: one stays on the tweeter (the reference), the other is
  switched to the driver under test. The Fosi amplifier must be stereo (open question in STATUS).
- Each capture is ~2 × (0.5 s + gap) longer than the bare sweep.
- The reference band starts at 2 kHz, the tweeter safety limit (CLAUDE.md), so the reference
  is safe for the tweeter at the default level.
- If the reference driver is moved or rewired between captures, earlier captures are no
  longer phase-comparable. The UI must say so.
- Rejected: one loopback channel on the Scarlett 2i2 (it would time the Scarlett, not the
  UMIK-1, which has its own clock); trusting stream start times (latency varies by several ms
  between runs on CoreAudio with two USB devices).
