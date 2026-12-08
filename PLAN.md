# PLAN — Atticus

How we get from an empty repo to GOAL.md. Written for Claude Code: each phase has clear tasks,
deliverables, tests and an exit criterion. Work through the phases **in order**. Do not start a
phase before the previous phase's exit criterion is met, unless this file says otherwise.

---

## 0. Ground rules for Claude Code

- **Read VISION.md and GOAL.md before every phase.** If a task conflicts with them, stop and ask.
- **Small, reviewable steps.** One logical change per commit; conventional commit messages
  (`feat(dsp): …`, `fix(xover): …`, `test: …`, `docs: …`).
- **Tests first for all math.** DSP and circuit code gets a failing test with a known analytic
  answer before the implementation.
- **Always run before committing:** `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`.
- **No UI or audio I/O in `dsp`, `measure` math or `xover`.** Those crates must be pure and
  testable without hardware.
- **f64 everywhere in math code.** Convert to f32 only at the audio I/O and plotting boundary.
- **No hardware in CI.** Hardware-dependent tests are `#[ignore]` and run manually with
  `cargo test -- --ignored`.
- **When unsure about acoustics, write it down** in `docs/decisions/NNN-title.md`
  (short ADR: context, decision, consequences) instead of guessing silently.
- **Never play full-range sweeps at high level by default.** Default output level −30 dBFS;
  tweeter role clamps sweep start to ≥ 2 kHz unless the user overrides it explicitly.

## 1. Architecture

Cargo workspace:

```
atticus/
├── Cargo.toml                # workspace
├── VISION.md  GOAL.md  PLAN.md
├── crates/
│   ├── atticus-dsp/          # sweeps, deconvolution, windows, FFT, smoothing, min-phase, drift
│   ├── atticus-io/           # FRD/ZMA/WAV/UMIK cal file parsing & writing, project folder format
│   ├── atticus-measure/      # measurement procedures: acoustic, impedance, T/S fitting, merging
│   ├── atticus-xover/        # circuit model, nodal solver, summation, optimiser, part snapping
│   ├── atticus-audio/        # cpal/CoreAudio device layer, play+record engine
│   └── atticus-app/          # egui/eframe UI, workflow state machine, plotting
├── testdata/                 # golden files: synthetic IRs, REW exports, VituixCAD reference sims
└── docs/
    ├── dats-v3.md            # discovered DATS wiring/calibration procedure
    ├── measuring.md          # user-facing measurement guide
    └── decisions/            # ADRs
```

Dependency direction: `app → measure → (dsp, io)`, `app → xover → (dsp, io)`, `app → audio`.
`audio` knows nothing about measurements; it plays a buffer and returns recorded buffers.

**Suggested crates** (verify current versions when adding):
`cpal` (audio), `rustfft` / `realfft` (FFT), `num-complex`, `nalgebra` (small linear solves),
`argmin` (Nelder–Mead; or a hand-written NM if simpler), `hound` (WAV), `serde` + `toml` +
`serde_json`, `eframe` / `egui` / `egui_plot` (UI), `rfd` (file dialogs), `thiserror` / `anyhow`,
`approx` (float assertions in tests), `proptest` (optional, property tests).

**Core data types** (in `atticus-dsp` or a small shared module):

```rust
/// Frequency response on an arbitrary (usually log-spaced) grid.
pub struct FreqResponse { pub freqs: Vec<f64>, pub values: Vec<Complex64> }
/// Impulse response with sample rate and the index of the reference t=0.
pub struct ImpulseResponse { pub samples: Vec<f64>, pub sample_rate: f64, pub t0_index: usize }
/// Complex impedance (ohms) on a frequency grid.
pub struct Impedance(pub FreqResponse);
```

The canonical analysis grid is log-spaced, 10 Hz–24 kHz, 96 points per octave
(≈ 1,000 points); simulator grid may be coarser (e.g. 48 points/octave).

## 2. Phases

### Phase 0 — Workspace skeleton (½ day)
- Create the workspace and empty crates, CI workflow (GitHub Actions on `macos-latest`:
  fmt, clippy, test), `rust-toolchain.toml` (stable), `.gitignore`, README stub.
- `atticus-app` opens an empty eframe window with the five workflow steps as tabs.
- **Exit:** `cargo run -p atticus-app` shows the window; CI green.

### Phase 1 — File formats & synthetic test data (1–2 days)
*Done before the DSP so all later phases have golden data and an interop path.*
- `atticus-io`: FRD and ZMA reader/writer (whitespace or comma separated, comment lines with
  `*`/`#`/`"`, 2 or 3 columns), WAV read/write, UMIK-1 calibration parser
  (header `"Sens Factor =…dB, SERNO: …"`, then frequency/dB lines), project folder
  (`project.toml` + subfolders) load/save with serde.
- `testdata/`: generator script (a Rust `xtask` or test helper) creating synthetic FRD/ZMA:
  resistor, RLC woofer model (Re, Le, Fs, Qms, Qes), known filters.
- **Tests:** round-trip every format; parse sample REW exports and a sample UMIK-1 cal file
  (make realistic fixtures by hand if real ones are not yet available).
- **Exit:** G10 file-format criteria pass on fixtures.

### Phase 2 — DSP core (3–5 days)
- Log sweep generator (Farina), with fade-in/out, configurable f1/f2/length/level; matching
  inverse filter with amplitude compensation.
- Deconvolution via FFT (zero-padded), returning the linear IR and discarding harmonic IRs.
- Peak / t0 detection; windows (rect, Hann, Tukey, half-Hann taper); gating by start/end time.
- FFT → `FreqResponse`, interpolation onto the log grid.
- Fractional-octave smoothing (complex and power variants; document which one is used where).
- Minimum phase from magnitude (real cepstrum method), excess-phase / delay extraction.
- Clock-drift estimation and compensation (estimate drift from IR peak shift between two
  timing-reference sweeps, or from a long sweep's group-delay slope; resample with a windowed-sinc
  resampler).
- **Tests:** recover pure delay (±1 sample), gain (±0.01 dB), 2nd-order HP/LP (±0.1 dB, ±2°),
  synthetic drift of ±20 ppm compensated to < 1 sample error over 10 s; min-phase of a known
  min-phase filter matches its true phase within 1°.
- **Exit:** all G2 acceptance tests pass with no hardware involved.

### Phase 3 — Audio engine (2–4 days, needs hardware for final check)
- `atticus-audio`: device enumeration, find UMIK-1 / DATS V3 by name, choose output device.
- Duplex engine for **separate** input and output devices: start both streams, play buffer,
  record with pre-roll and post-roll, return captured samples plus metadata. Ring buffers,
  no allocation in audio callbacks.
- **Acoustic timing reference** (the key design decision, write an ADR):
  each capture plays a short reference sweep through a fixed reference driver (default:
  tweeter, high-passed, low level) *before* the measurement sweep. The IR peak of the reference
  defines t0, so all driver captures share a time base even without a loopback. Drift between
  the two sweeps is estimated and corrected (Phase 2).
- Level meter and a test-tone screen in the UI; output-level clamp and tweeter-safety rules.
- **Tests:** unit tests with a mock device that delays/drifts a buffer; `#[ignore]` hardware test
  doing 20 consecutive captures.
- **Exit:** G1 accepted on real hardware; G5 reproducibility test (±10 µs) passes on a
  bench setup.

### Phase 4 — Impedance & T/S with the DATS V3 (3–5 days)
- **Discovery task first:** with resistors of known value (e.g. 4.7 Ω, 8.2 Ω, 22 Ω, 1 % tolerance),
  find out which DATS channel carries which signal (reference vs. load voltage) and what the
  internal reference resistance is. Document in `docs/dats-v3.md`. If REW's DATS procedure is
  documented publicly, compare with it. Do **not** assume the wiring.
- Impedance from channel ratio, with open/short/reference-resistor calibration stored per device.
- T/S fitting: least-squares fit of the electro-mechanical model (Re, Le or L2R2 semi-inductance,
  Fs, Qms, Qes) to complex impedance; Vas from added-mass (single and dual), user enters mass and
  cone diameter (Sd).
- In-box measurement: show box/port resonance peaks and the driver's in-box Qtc / Fc.
- Zobel suggestion (Re, Le-based) for the woofer and midrange.
- **Tests:** synthetic impedance curves with known parameters recovered within 1 %; noise added
  → still within 3 %.
- **Exit:** G4 accepted, including comparison against REW + DATS on the real woofer.

### Phase 5 — Acoustic measurement workflow (3–5 days)
- UMIK-1 calibration applied to all captures; absolute SPL display with documented assumptions.
- Guided S-92 capture: pick mic distance (default 1 m, tweeter axis or between mid and tweeter,
  user choice recorded), capture woofer → mid → tweeter with the same timing reference, mic not
  moved. Per-role sweep ranges and level defaults.
- Gate selection UI: IR plot with draggable gate markers, first-reflection hint.
- Near-field capture for woofer (and port if present).
- Optional off-axis captures with a simple angle checklist.
- Save each capture as WAV (raw), IR, and FRD (+ metadata in `project.toml`).
- **Exit:** G3 and G5 accepted with real S-92 measurements saved in a project folder.

### Phase 6 — Response preparation (2–3 days)
- Baffle-step model for a rectangular baffle (S-92 dimensions entered in project settings;
  edge diffraction simple model is enough for v1 and should be documented as approximate).
- Near-field scaling (piston-area / distance), merge with far-field at a chosen frequency with
  a crossfade, phase reconstruction (min-phase below, measured above, delay preserved).
- **Tests:** synthetic merge continuity; compare against a VituixCAD-merged reference file in
  `testdata/`.
- **Exit:** G6 accepted.

### Phase 7 — Crossover simulator (4–6 days)
*May start in parallel with Phases 3–6 because it only needs FRD/ZMA files.*
*If drivers arrive before Phase 5 is done, measure with REW + DATS and import that data here.*
- Circuit model: each driver path is an ordered list of `Element`s
  (`SeriesR`, `SeriesL{l, dcr}`, `SeriesC`, `ShuntR`, `ShuntL`, `ShuntC`, `LPad{rs, rp}`,
  `Zobel{r, c}`, `SeriesNotch{..}`, `ShuntNotch{..}`) terminated by the driver's measured ZMA;
  all paths are in parallel on the amplifier output.
- Per frequency: build the admittance matrix, solve with complex LU (`nalgebra`), get voltage
  across each driver; acoustic output = driver FRD × voltage transfer; apply per-driver polarity
  and acoustic offset (extra delay in µs / mm); complex sum.
- Outputs: per-driver and summed SPL & phase, system |Z| and phase, group delay, power per
  component at a chosen input voltage (e.g. 2.83 V and 20 V).
- **Tests:** analytic Butterworth/LR 1st–4th order into resistive loads (±0.01 dB); energy
  sanity checks; golden comparison against VituixCAD exports (±0.2 dB, ±3°).
- **Exit:** G7 accepted.

### Phase 8 — Crossover designer UI & optimiser (4–6 days)
- Three-column schematic editor (woofer / mid / tweeter), add/remove/reorder elements, edit values
  with scroll-to-nudge and units (µF, mH, Ω).
- Plots: summed + per-driver SPL, phase, impedance, group delay; toggle off-axis and
  listening-window average. Re-simulate on every edit.
- Target builder: crossover frequencies, slope type (LR2/LR4/BW3…), target sum (flat or user tilt).
- Optimiser: selected parameters free, others fixed; constraints (min |Z|, value ranges);
  weighted error in a frequency band; run in a background thread with progress and cancel.
- Part snapping (E12/E24 caps, common inductor values with typical DCR per wire gauge,
  E24 resistors) with before/after overlay.
- BOM export (CSV + Markdown) and schematic export (SVG/PNG).
- **Exit:** G8 accepted; a first full S-92 crossover design exists in the project.

### Phase 9 — Verification & polish (2–4 days)
- Verify screen: new capture with the stored mic position, overlay on simulation, difference
  curve, summary numbers.
- Onboarding: first-run checklist (devices, cal file, DATS calibration, safety notes).
- In-app explanations (tooltips / side panel) for gating, merge, min-phase, T/S, acoustic offset.
- App bundle: `cargo bundle` or a small packaging script, ad-hoc code signing, app icon.
- `docs/measuring.md` user guide.
- **Exit:** GOAL.md definition of done.

## 3. Milestones

| Milestone | Contains | Usable for the S-92? |
|---|---|---|
| M1 "Numbers" | Phases 0–2 | No (library only) |
| M2 "Simulator first" | Phase 7 with FRD/ZMA import | **Yes:** design with REW-measured data |
| M3 "Measures" | Phases 3–5 | Yes: own impedance + acoustic data |
| M4 "Designer" | Phases 6, 8 | Yes: full design in-app |
| M5 "v1.0" | Phase 9 | Done |

Recommended order if the drivers arrive early: **0 → 1 → 2 → 7 → (3, 4, 5) → 6 → 8 → 9**.
The S-92 project should never wait on the app. REW + DATS + FRD/ZMA import keeps it moving.

## 4. Risks and mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| DATS V3 wiring/calibration differs from assumptions | Wrong impedance → wrong T/S and crossover | Phase 4 discovery task with known resistors; compare with REW + DATS |
| No shared clock between UMIK-1 and output device | Unstable relative phase between drivers | Acoustic timing reference + drift compensation (ADR in Phase 3) |
| Simulator subtly wrong | Built crossover disappoints | Analytic tests + VituixCAD golden comparisons before trusting it |
| Room reflections in a normal room | Unreliable low-mid data | Gating + near-field merge; document minimum mic distance and floor-bounce maths |
| Tweeter damage during sweeps | Hardware loss | Level clamps, role-based sweep limits, protection-cap reminder |
| Scope creep ("just add room EQ") | Never finished | VISION non-goals; new ideas go to `docs/ideas.md`, not into code |
| cpal / CoreAudio quirks with two USB devices | Dropouts, glitches | Mock-device tests, generous buffers, aggregate-device fallback documented |

## 5. Working with Claude Code: suggested session prompts

- *"Read VISION.md, GOAL.md and PLAN.md. Do Phase 0. Stop when the exit criterion is met
  and summarise what you did."*
- *"Phase 2: start with the sweep generator and inverse filter. Write the delay-recovery test
  first, then implement until it passes."*
- *"Phase 7: implement the nodal solver for a single path with SeriesL + ShuntC into a resistive
  load, with the analytic LR2 test. Do not add UI yet."*
- *"Write an ADR for the acoustic timing reference approach before implementing Phase 3."*

At the end of every session: update a short `STATUS.md` (phase, done, next, open questions),
so the next session can pick up without re-reading the whole history.
