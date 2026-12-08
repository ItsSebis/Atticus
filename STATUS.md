# STATUS

**Phase:** all hardware-free work in PLAN.md is in `main`. Remaining work needs the hardware:
G1/G5 on the UMIK-1, the DATS V3 discovery (docs/dats-v3.md) and impedance measurement, G3
(calibration vs REW), real driver measurements, the S-92 crossover design, verification, and
the v1.0.0 tag (GOAL.md §5).

## Last done (2026-12-08)
- UMIK-1 calibration: "Calibration file…" in the Drivers step; the curve is subtracted (log-f
  interpolation, held beyond the file) from every response. Absolute SPL from the sensitivity
  factor is not done yet.
- First-run checklist ("Before you start", steps 1 and 2): UMIK-1, calibration file, DATS
  (detected automatically), DATS calibration (not possible yet), and ticks for the protection
  cap, low amp volume and wiring. Collapses once everything is done. Not seen on screen yet:
  the display was locked when I tried to screenshot it.
- Project folder (G10): Open… / Save (⌘S) / Save as… in the top bar, `--project dir` at startup.
  Saves captured IRs as WAV with their timing data (new optional `capture` table per measurement
  in project.toml, still format 1), gated FRDs, impedance ZMAs (filed under the left cabinet:
  impedance belongs to the driver), the merged woofer FRD, and designs/crossover.json with all
  its driver data copied into designs/data/ (self-contained). Round-trip tested.
- docs/measuring.md (user guide: safety, room, mic, wiring, the five steps, near-field,
  troubleshooting) and docs/dats-v3.md (discovery procedure, no findings yet).
- Tweeter protection capacitor: enter its value in the Drivers step, and its effect
  (V_t/V = Z/(Z + 1/jωC)) is removed from the tweeter's response, using the tweeter ZMA from the
  Impedance step or Re = 3.2 Ω as a fallback. 100 µF costs −0.3 dB / 15° at 2 kHz otherwise.
- App bundle: `scripts/bundle-macos.sh` → `target/bundle/Atticus.app` (release build, icon from
  `assets/icon.svg`, Info.plist with the microphone usage text, ad-hoc signature, verified).
- In-app explanations (UI.md §7): 14 short topics (gating, timing reference, drift, near-field,
  merge, baffle step, minimum phase, T/S, added mass, Zobel, LR4, acoustic offset, snapping,
  smoothing) behind "?" buttons on every screen, shown in a right side panel. A test checks every
  key used in the UI exists and every text stays short.
- Crossover: acoustic offset (µs) per path is now editable; part rows wrap inside their column
  (they spilled into the next column); "×" instead of "✕" (missing glyph in egui's font).
- Dev flags: `--design file.json`, `--explain key` (besides `--step`, `--demo-capture`, `--zma`,
  `--near`/`--far`, `--measured`).
- Verify screen (UI.md §5 ⑤, G9): Measure built speaker (speaker on the left channel; uses the
  Drivers devices, simulation works) or import an FRD, per cabinet; measured vs simulated
  (1/6 oct, 50 dB window), difference curve with ±1.5 dB lines and the 200 Hz–15 kHz band,
  PASS/FAIL with the largest deviation and where; optional level alignment, shown as a number.
  `--measured file` loads a measurement at startup.
- Prepare screen (UI.md §5 ③): near-field and far-field import (or the far-field straight from a
  Drivers capture), merge frequency (click the plot to move it), crossfade, Sd, distance,
  baffle step on/off, overlay of far-field, scaled near-field and merged response, baffle-step
  preview, level match and flight delay readout, **Accept merged response** → Use in
  crossover / Export FRD. `--near file --far file` load inputs at startup.
  `FreqResponse::interpolate_extended` moved into atticus-dsp (shared with xover).
- Impedance screen (UI.md §5 ①): Woofer/Mid/Tweeter selector, Import ZMA (Measure impedance
  is shown but disabled until the DATS procedure exists), Le or Le + L2‖R2 model, |Z| and
  phase with the fitted model dashed, T/S table with datasheet (SPEAKER.md) vs measured and
  differences over 10 % highlighted, added mass → Mms/Vas/BL, Zobel suggestion.
  `--zma role:file` loads a ZMA at startup. With Dayton's real tweeter curve the table shows
  this sample differs from Dayton's datasheet (Fs +10 %, Qms −46 %) while agreeing with
  DATS's own analysis of the same curve.
- Drivers screen (UI.md §5 ②): device pickers (UMIK-1 preselected when plugged in, plus a
  "Simulation (no sound)" device), wiring note, Left/Right cabinet, sweep length at −30 dBFS,
  per-role range with the tweeter 2 kHz guard and protection-cap reminder, persistent "don't
  move the mic" warning, **Measure next driver** in a background thread, checklist
  (✓ + drift per capture, Use in crossover, FRD export, Re-measure), impulse response with
  gate markers, gated response (1/6 oct, fixed 50 dB window). Status bar shows the devices.
  `--demo-capture` runs one simulated capture at startup (simulation only: no sound).
  Not yet: UMIK-1 calibration (Phase 5, G3), saving captures into the project folder,
  draggable gate markers.
- Owner: the Fosi amplifier is stereo, so the ADR 004 wiring works (tweeter on one channel as
  the reference, the other channel switched to the driver under test).
- Phase 3: ADR 004 (acoustic timing reference, two reference sweeps bracketing the
  measurement). `atticus-measure::timing`: capture plan, drift from the reference spacing,
  resampling, t0 = reference arrival found again after correction (that fixed a −0.45 µs/ppm
  bias). Simulated captures with ±20 ppm drift: relative arrival within 0.5 µs (G5: 10 µs).
  `SweepRequest` enforces the 2 kHz tweeter limit. `atticus-audio`: device listing (works on
  this Mac), UMIK-1/DATS recognition, `CpalEngine` (separate in/out devices, rtrb ring
  buffers, atomics only in callbacks, −30 dBFS level guard), `MockDuplex`. App glue
  `capture_driver` tested end to end on the mock.
- Phase 6 maths (`atticus-measure::merge`): baffle step as a first-order min-phase shelf
  (f3 = 115/W; approximate, no diffraction ripple or chamfer), Keele near-field scaling
  (a/2r), near/far merge with automatic level match, raised-cosine crossfade, and phase =
  min phase + far-field excess delay below the merge. Synthetic woofer reconstructed within
  0.3 dB / 5° from 20 Hz to 5 kHz, delay within 5 µs, no step at the merge.
- `min_phase` now continues roll-offs beyond the data instead of holding them flat
  (20 Hz phase error of a 40 Hz high-pass: 38° → 2.5°).
- Phase 4 maths (`atticus-measure`): T/S fit of complex impedance (Re, Le or Le + L2‖R2, Fs,
  Qms, Qes) by classic estimate + Nelder–Mead on the complex log error; added mass, single
  and dual (Mms, Cms, Vas); BL; Zobel suggestion. Synthetic W 200 S curves come back within
  1 %, and within 3 % with 1 % noise. Real Dayton ND25FA-4 curve vs DATS's own export: Fs
  −0.7 %, Re +0.1 %, Qes +1.3 %, Qts −4.4 %. Nelder–Mead moved to `atticus-dsp` (shared).
- Snapping with re-optimisation (`snap_and_reoptimise`): snaps one part at a time and
  re-tunes the rest. Dayton 3-way test: plain snap 4.06 dB → 3.22 dB. Default on in the UI.
- Designs: Open/Save (`designs/*.json`, driver paths relative to the design file);
  schematic export as SVG (series parts on the top wire, shunt parts down, coils with DCR,
  designators matching the parts list). PNG/PDF: print the SVG from a browser.
- Crossover screen (UI.md §5 ④): target panel, textbook start values, Optimise in a background
  thread with progress and Stop, snapping to soundimports.eu series with a dashed before
  overlay, parts-list export, SPL/phase/group-delay plot (1/6 oct display smoothing) over the
  impedance plot with the min-|Z| line, three part columns (type or scroll ±2 %, lock, reorder,
  remove, add), FRD/ZMA loading per driver, ⌘Z/⌘⇧Z. `--step N` opens a step directly.
- Optimiser now works in two stages: each path alone, then all together. Driver data is
  extended beyond its measured range (`from_measurements_extended`). End-to-end test with the
  real Dayton tweeter: optimised 3-way within 1.8 dB of an LR4 target, 4.1 dB after
  snapping to real parts.
- Phase 8, simulator side: targets (BW1–4, LR2/LR4, level and tilt), Nelder–Mead optimiser on
  log values with restarts, cancel and progress, locked parameters and bounds, a min-|Z|
  penalty, and coil DCR tied to L via wire diameter. G8 test: a perturbed LR4 2-way converges
  to < 0.5 dB in ≈ 0.1 s. E6/E12/E24 snapping (`SnapRules`), Brooks-coil DCR estimate,
  `designs/*.json` format (`Design`) and BOM export (CSV + Markdown).
- soundimports.eu parts catalogue with catalogue snapping; decimal-comma support in FRD/ZMA;
  Dayton ND25FA-4 vendor data in `testdata/vendor/dayton/`; VituixCAD guide for the owner
  (`docs/vituixcad-golden.md`). CI now runs on every push (github.com/ItsSebis/Atticus); first run green on 2026-12-08, so
  Phase 0's exit criterion is met.
- Phase 7: `atticus-xover`. Elements (R, L with DCR, C, series and shunt; L-pad, Zobel,
  series and shunt notch), polarity, acoustic offset (delay, with an mm helper), driver models
  from FRD+ZMA. Each path is solved as an ABCD ladder (ADR 003, not nodal LU: v1 has no
  free-form wiring). Outputs: per-path transfer, acoustic, input impedance, power per element
  and driver; summed response, system impedance, group delay.
  G7 analytic tests pass: BW1–4 and LR2/LR4, LP and HP into 8 Ω, within 0.01 dB / 0.01°.
  LR4 and LR2 (inverted) sums are flat, 1st-order input impedance is constant, power is
  conserved. Two deliberate code breakages were caught by the tests.
- Phase 2: `atticus-dsp`. Log sweep (−30 dBFS default, analytic `value_at`), deconvolution by
  regularised spectral inversion (ADR 002), sub-sample peak finder, windows and gating,
  IR → FreqResponse, log grid and interpolation, power/complex fractional-octave smoothing,
  cepstral minimum phase and excess delay, Kaiser-sinc resampler for drift compensation.
  All G2 acceptance tests pass (`crates/atticus-dsp/tests/g2_acceptance.rs`): delay ±1 sample,
  gain ±0.01 dB, BW2 HP/LP ±0.1 dB/±2°, ±20 ppm drift over 10 s → < 1 sample, min phase < 1°.
- Found while testing: accuracy near the sweep's low end needs a long enough pre-roll, so use
  ≥ 5 s sweeps for 20 Hz work. ADR 002 has the numbers.
- Phase 1: `atticus-io` reads and writes FRD/ZMA (lossless round trip via shortest float
  formatting), UMIK-1 cal files, WAV (int 16/24/32 in, float32 out) and the project folder
  (`project.toml` + `cabinets/{left,right}/measurements/` + `designs/`, ADR 001). Accepted
  separators: whitespace, `,` or `;`. Comment lines: `*`, `#`, `"`. Handles a BOM and CRLF.
  Uncommented header lines before the data are skipped. Decimal commas are rejected with a
  clear message.
- `cargo xtask gen-testdata` writes `testdata/synthetic/` (8 Ω resistor, W 200 S impedance
  model, BW2 HP/LP 1 kHz). Tests check the analytic answers, and an xtask test fails if a
  golden file drifts from the generator.
- Hand-made fixtures in `testdata/fixtures/` and `testdata/umik1/`; see `testdata/README.md`.
- Phase 0: Cargo workspace (edition 2024) with six crates, CI workflow (macos-latest: fmt, clippy,
  test), `rust-toolchain.toml`, README. `atticus-app` opens an eframe 0.38 window with the five
  step tabs (⌘1–⌘5), step panel, plot placeholder and status bar (−30 dBFS). Workflow `Step`
  tests pass.
- Workspace clippy lints deny `unwrap`/`expect` outside tests (clippy.toml allows them in tests).
- Internal crate dependencies are not declared yet (cargo warns about unused ones). Add them
  when a phase first uses them, following PLAN.md §1.
- Note: local Rust is Homebrew (no rustup), so `rust-toolchain.toml` only affects CI and rustup users.
- Filled in SPEAKER.md: cabinet, port, driver layout, datasheet T/S for the woofer and tweeter
  (PDFs in `docs/datasheets/`), midrange facts, measurement room, design constraints.
- UI.md completed: REW pain points → requirements, layout, per-screen, plot and explanation defaults.
- New: GLOSSARY.md, `docs/decisions/001-one-project-two-cabinets.md`.
- Tweeter sweep-start limit raised from 1.5 kHz to 2 kHz (ND25FA-4 Fs = 1,350 Hz). Changed in CLAUDE.md and PLAN.md.

## Next
- Phase 8 exit also needs "a first full S-92 crossover design in the project": that waits
  for measured drivers.
- G6's "matches the VituixCAD merger within 1 dB" needs a VituixCAD merge of the same inputs
  (add to the VituixCAD session in `docs/vituixcad-golden.md` once real near/far data exists).
- Not yet done in Phase 6: port near-field summation (needs a real port measurement to
  validate the sign/area convention; S-92 has a rear port). Then the hardware-free maths of Phase 4
  (T/S fitting on synthetic impedance) and Phase 6 (baffle step, near-field merge).

## Open questions for the human
**Ask when the new drivers arrive:**
- Does the Visaton W 200 S fit the original woofer cutout (needs 184 mm cutout, 218 mm screw circle)?
  Measure the old hole Ø and the octagonal recess; ring adapter needed?
- ND25FA-4 mounting: adapter plate for the old square tweeter opening (45 mm cutout, 66 mm faceplate)?
  Keep the centre at X 112 / Y 417.
- Woofer dust-cap depth vs. baffle (for the acoustic-centre column in SPEAKER.md §3).

**When convenient (tape measure):**
- Width of the 45° chamfer on the front panel; confirm a 15 mm baffle (10 mm wall + 5 mm panel).
- Cutout Ø of the midrange and the original tweeter opening.
- Mid A/B: markings on the back; size of the dent in Mid B.

**Format details only a real file can confirm (CLAUDE.md "stop and ask"):**
- A real REW FRD/ZMA export (any measurement) → `testdata/fixtures/`. The current ones are hand-made.
- G10 "VituixCAD opens exported files without warnings" needs VituixCAD (Windows). Can you test
  an exported file there once, or should we accept this criterion as checked by format only?
- UMIK-1 cal: Atticus **subtracts** the file's values (as REW does, to my knowledge). Check against
  REW on the same capture (G3). Only 2-column files are accepted; the header parser is based on the known
  `"Sens Factor =…dB, AGain =…dB, SERNO: …"` layout. Check against the real file.

- G7 VituixCAD golden test (±0.2 dB / ±3°): the owner will do it on Windows (first time using
  VituixCAD). A step-by-step guide goes in `docs/vituixcad-golden.md`.

**Parts:** supplier is soundimports.eu. The built-in catalogue
(`crates/atticus-xover/data/soundimports-2026-12-08.toml`) has real values, DCR and prices:
Mundorf L71/L100, Dayton LW18, Mundorf BH100 (ferrite); Jantzen Cross Cap, Dayton DMPC,
Audyn Q4, Jantzen EleCap; Intertechnik MOX10/WAX10, Dayton DNR. `CatalogRules` snaps to them.
Prices and stock change: refresh the file before ordering.

**T/S accuracy (check when the DATS arrives):**
- On Dayton's tweeter curve, Atticus' Qts is 4.4 % below DATS's (G4 asks 3 %, for a woofer).
  Tweeter Q values are poorly conditioned (peak only 1.67 × Re; ±10 % with the fitting band).
  DATS's export lists Kr/Xr/Ki/Xi, i.e. probably the Wright inductance model, whose exact
  form I could not verify. The real G4 check is the W 200 S in DATS vs. Atticus.

**When the hardware arrives:**
- G1: `cargo test -p atticus-audio --test hardware -- --ignored --nocapture` (plays 20 sweeps
  at −30 dBFS through the default output; keep the amp low).
- UMIK-1 serial number + 0°/90° cal files → `testdata/umik1/`.

**Waiting on the owner:**
- Dayton ND25FA-4 FRD/ZMA: `testdata/vendor/dayton/ND25FA-4_data.zip` is Dayton's bot-protection
  HTML page (1 KB), not the zip. Download it in a browser, unzip into that folder, and delete the
  HTML file. It is not committed.
- Terminal type on the cabinets (SPEAKER.md §2).
- Mic stand still to buy; measurement setup (indoors, mid-room, 1 m) to be confirmed before Phase 5.
