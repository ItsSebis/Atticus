# STATUS

**Phase:** Phase 0 done locally (branch `phase-0`). CI not verified yet: the repo has no GitHub remote.

## Last done (2026-12-08)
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
- Phase 1: file formats and synthetic test data.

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

**When the hardware arrives:**
- UMIK-1 serial number + 0°/90° cal files → `testdata/umik1/`.

**Waiting on the owner:**
- Download Dayton's ND25FA-4 FRD/ZMA zip (approved) into `testdata/vendor/dayton/`. The agent's
  download was blocked by the permission classifier, so the owner does it by hand.
- Terminal type on the cabinets (SPEAKER.md §2).
- Mic stand still to buy; measurement setup (indoors, mid-room, 1 m) to be confirmed before Phase 5.
