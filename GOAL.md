# GOAL — Atticus v1

This file defines **what v1 must do** and **how we know it is done**. VISION.md explains why;
PLAN.md explains the order of work. If a task is not needed for a goal in this file, it is out of
scope for v1.

---

## 1. Primary goal

> Design, build and verify a passive 3-way crossover for the Kenwood S-92 rebuild (new woofer,
> original midrange, new dome tweeter) entirely with Atticus on an Apple Silicon MacBook,
> using a miniDSP UMIK-1 and a Dayton DATS V3.

## 2. Hardware and environment (fixed)

| Item | Role | Notes |
|---|---|---|
| MacBook Pro (Apple Silicon), current macOS | Host | Only supported platform in v1 |
| miniDSP UMIK-1 | Acoustic measurement | USB audio input device, own clock; per-serial calibration file from miniDSP |
| Dayton Audio DATS V3 | Impedance measurement | USB audio class device, shows up as "USB Audio Codec" in CoreAudio |
| Fosi Audio amplifier | Drives speaker during acoustic measurements | Fed from Mac output (or another interface) |
| Focusrite Scarlett 2i2 | Optional | Possible playback device / loopback reference; not required |

**Important constraint:** the UMIK-1 is a USB microphone with its own sample clock, and playback
goes through a *different* device. There is no shared clock and no electrical loopback. Timing
(and therefore relative phase between drivers) must come from an **acoustic timing reference**
(see PLAN.md, phase 3) and the analysis must tolerate small clock drift between devices.

## 3. Functional goals

Each goal has acceptance criteria. "Pass" means all criteria are met and covered by an
automated test where possible.

### G1 — Audio device layer
- Enumerate CoreAudio input/output devices; identify the UMIK-1 and DATS V3 by name/IDs.
- Play a generated signal and simultaneously record, with sample-accurate buffers and no dropouts
  at 48 kHz.
- **Accept:** a 10 s sweep record/playback runs 20 times in a row with zero xruns; device
  hot-plug does not crash the app.

### G2 — Measurement DSP core
- Exponential (log) sine sweep generation with fade-in/out and configurable range/length/level.
- Impulse response via inverse-filter deconvolution (Farina method).
- Time windowing/gating (rectangular + tapered), selectable gate start/end.
- FFT to magnitude + phase; fractional-octave smoothing (1/3, 1/6, 1/12, 1/24, 1/48).
- Minimum-phase computation from magnitude (Hilbert transform / cepstrum).
- Clock-drift robustness: tolerate ± a few ppm between playback and capture devices.
- **Accept:** synthetic tests where a known filter (e.g. 2nd-order high-pass at 1 kHz, a delay of
  N samples, a pure gain) is recovered within 0.1 dB magnitude / 2° phase in band; delay recovered
  to ±1 sample.

### G3 — UMIK-1 support
- Load the miniDSP calibration file (header with sensitivity, then frequency/dB pairs); support
  both the 0° and 90° variants.
- Apply calibration to all acoustic measurements; show absolute SPL using the sensitivity factor
  and a documented gain assumption.
- **Accept:** parsing tests against sample files; a measurement with calibration applied matches
  REW's calibrated result on the same capture within 0.3 dB (200 Hz–15 kHz).

### G4 — DATS V3 impedance + T/S parameters
- Calibrate the DATS with known resistors (open/short/reference, procedure discovered and
  documented in `docs/dats-v3.md`).
- Measure complex impedance |Z| and phase, 10 Hz–20 kHz.
- Extract Re, Fs, Qms, Qes, Qts, Le (or a semi-inductance model), and Vas via the
  added-mass method (single and dual added mass).
- Also measure impedance of the driver mounted in the S-92 box (box resonance / port tuning).
- **Accept:** on a known resistor the impedance error is < 1 % mid-band; on a real woofer, Fs and
  Qts are within 3 % and Vas within 10 % of REW + DATS on the same driver.

### G5 — Driver response capture workflow
- Guided capture of woofer, midrange and tweeter on the S-92 baffle with the mic **not moved**
  between drivers, using the same acoustic timing reference for all three.
- Tweeter safety: default low level, warning before full-range sweeps on a tweeter, sweep start
  frequency limit per driver role, suggestion to add a series protection capacitor.
- Optional off-axis captures (0°, 15°, 30°, 45° horizontal; 0° and ±15° vertical).
- **Accept:** relative arrival times between drivers are reproducible within ±10 µs across three
  repeated captures with an unchanged setup.

### G6 — Response preparation
- Gated far-field response per driver.
- Near-field woofer (and port, if present) measurement, scaled and merged with the far-field data
  at a user-chosen frequency, with a baffle-step correction for the S-92 baffle dimensions.
- Phase of merged responses derived consistently (minimum phase below merge, measured above, with
  excess delay preserved).
- **Accept:** merged woofer response is continuous at the merge point (no step > 0.5 dB) and
  matches the VituixCAD merger on the same input data within 1 dB.

### G7 — Crossover simulator
- Circuit model: ladder networks per driver path built from R, L (with DCR), C, plus L-pads,
  Zobel, series/parallel notch, polarity inversion.
- Each driver modelled by its **measured complex impedance** (ZMA) and **measured acoustic
  response with phase** (FRD).
- Solve by complex nodal analysis per frequency; output transfer function per driver, summed
  acoustic response (complex sum, including acoustic offset / extra delay per driver), total
  system impedance, and power dissipated per component at a chosen input voltage.
- **Accept:** simulator matches analytic results for textbook 1st- to 4th-order Butterworth and
  Linkwitz–Riley filters into resistive loads within 0.01 dB; matches VituixCAD for an identical
  network and identical FRD/ZMA within 0.2 dB / 3°.

### G8 — Crossover designer UI and optimiser
- Schematic-style editor for the three driver paths (add, remove and reorder elements by click,
  no free-form wiring needed for v1).
- Live plots: per-driver and summed SPL, phase, system impedance, group delay, optionally off-axis
  sum and listening-window average.
- Optimiser (Nelder–Mead or similar) that tunes selected component values towards a target
  (e.g. LR4 acoustic slopes at chosen crossover frequencies + flat sum), with constraints:
  minimum impedance (default ≥ 3.2 Ω), maximum component values, fixed values per part.
- Snap to purchasable values (E12/E24 capacitors, common inductor values, common resistors) with
  the result re-simulated after snapping.
- **Accept:** for a known textbook target the optimiser converges to within 0.5 dB of the target
  in under 5 s on the target machine; snapping is visible as a before/after overlay.

### G9 — Verification
- Measure the built speaker (same mic position as G5) and overlay it on the simulation.
- Difference curve and a short report (max deviation, band).
- **Accept:** the S-92 success criterion in VISION.md (±1.5 dB, 200 Hz–15 kHz) can be evaluated
  directly from this screen.

### G10 — Project files and interoperability
- One project folder per speaker project: `project.toml` + `cabinets/{left,right}/measurements/*.frd|*.zma|*.wav` +
  `designs/*.json` (see `docs/decisions/001-one-project-two-cabinets.md`).
- Import/export FRD (freq, dB, phase) and ZMA (freq, ohm, phase) compatible with REW and
  VituixCAD; export raw impulse responses as WAV.
- Export a crossover **parts list** (BOM) and a printable schematic (PNG/SVG/PDF).
- **Accept:** round-tripping REW FRD/ZMA files is lossless (within float formatting); VituixCAD
  opens exported files without warnings.

## 4. Non-functional goals

- **Platform:** macOS on Apple Silicon. App bundle runs without Rosetta.
- **Performance:** UI at 60 fps on plots with 4 curves × 2,000 points; crossover re-simulation
  < 16 ms per edit (640 frequency points, 3 paths).
- **Robustness:** no panics in normal use; device errors surface as readable messages.
- **Accuracy over speed:** DSP code favours f64 and clarity.
- **Testability:** all DSP and circuit code is pure Rust, independent of UI and audio I/O,
  with unit tests and golden-file tests.
- **Code quality:** `cargo fmt`, `cargo clippy -D warnings` and `cargo test` pass on every commit.

## 5. Definition of done (v1)

1. G1–G10 accepted.
2. Both S-92 speakers measured, crossover designed, built and verified in Atticus.
3. A `docs/` folder explains the measurement procedure (mic distance, gating, near-field
   technique, DATS calibration, tweeter safety) in plain language.
4. A tagged `v1.0.0` release with a signed (or at least ad-hoc signed) `.app` bundle.

## 6. Explicitly out of scope for v1

Room EQ, active/DSP crossovers, box design, distortion analysis, polar-map visualisation beyond a
few off-axis curves, Windows/Linux builds, plug-in/scripting systems, localisation (UI is
English; a German translation can come later).
