# STATUS

**Phase:** Phase 8 in progress: simulator side done, UI next (branch `phase-8`, stacked on
`phase-7` → `phase-2` → `phase-1` → `phase-0`). Phase 7 lacks only the VituixCAD comparison. Working human-on-the-loop in PLAN.md's recommended order. Phase 0's "CI green" is still unverified: no GitHub remote yet.

## Last done (2026-12-08)
- Phase 8, simulator side: targets (BW1–4, LR2/LR4, level and tilt), Nelder–Mead optimiser on
  log values with restarts, cancel and progress, locked parameters and bounds, a min-|Z|
  penalty, and coil DCR tied to L via wire diameter. G8 test: a perturbed LR4 2-way converges
  to < 0.5 dB in ≈ 0.1 s. E6/E12/E24 snapping (`SnapRules`), Brooks-coil DCR estimate,
  `designs/*.json` format (`Design`) and BOM export (CSV + Markdown).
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
- Push to a GitHub remote and confirm CI is green (Phase 0 exit criterion), then merge `phase-0`.
- Phase 8 UI: three-column crossover editor (UI.md §5 ④), live plots, Optimise and Snap with
  a before/after overlay, BOM and schematic export. Then the hardware-free maths of Phase 4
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
- Do you ever export with a decimal comma (German locale, e.g. `1000,5;85,2`)? Right now Atticus
  rejects that with a clear error. Supporting it is easy, but only if the format is unambiguous (`;` separator).
- UMIK-1 cal: only 2-column files are accepted; the header parser is based on the known
  `"Sens Factor =…dB, AGain =…dB, SERNO: …"` layout. Check against the real file.

- G7 VituixCAD golden test (±0.2 dB / ±3°): needs a VituixCAD export of one network with given
  FRD/ZMA (e.g. our `testdata/synthetic/woofer-model-w200s.zma` + a flat FRD, BW2 LP 8 Ω at
  1 kHz). Can you produce one on a Windows machine? Until then G7 stands on the analytic tests.

**Parts (affects snapping and BOM):**
- Which shop or brand will you buy crossover parts from (e.g. Intertechnik air coils and MKP caps
  via a German shop, Mundorf, Jantzen)? Right now coil DCR is a physics estimate (Brooks coil,
  ±20 %), coils snap to E12 values and capacitors to E12. With a supplier we can use their
  real value lists and DCR tables.

**When the hardware arrives:**
- UMIK-1 serial number + 0°/90° cal files → `testdata/umik1/`.

**Waiting on the owner:**
- Download Dayton's ND25FA-4 FRD/ZMA zip (approved) into `testdata/vendor/dayton/` and unzip it.
  The agent's download was blocked by the permission classifier. Once there, the round-trip test
  picks the files up automatically.
- Terminal type on the cabinets (SPEAKER.md §2).
- Mic stand still to buy; measurement setup (indoors, mid-room, 1 m) to be confirmed before Phase 5.
