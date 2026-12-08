# CLAUDE.md — instructions for Claude Code

This file is read at the start of every session. Keep it short and current.

## Project in one sentence
Atticus is a Rust macOS app that measures drivers (miniDSP UMIK-1, Dayton DATS V3) and designs a
passive 3-way crossover for the Kenwood S-92 rebuild. Read VISION.md, GOAL.md, PLAN.md,
SPEAKER.md and UI.md before starting a phase.

## Start of every session
1. Read `STATUS.md` (current phase, last done, next step, open questions).
2. Read the PLAN.md section for the current phase.
3. If STATUS.md and the code disagree, trust the code and fix STATUS.md.

## End of every session
- Update `STATUS.md`: phase, what was done, what's next, open questions for the human.
- Make sure the checks below pass, then commit.

## Commands
```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --workspace -- --ignored      # hardware tests, only when the human says hardware is connected
cargo run -p atticus-app
```

## Conventions
- Rust stable, edition 2021 or newer. Workspace layout as in PLAN.md §1.
- Pure math crates (`atticus-dsp`, `atticus-io`, `atticus-xover`, math parts of `atticus-measure`)
  have no UI, no audio I/O, no file dialogs, no global state.
- f64 in all math. Units in names where ambiguous: `freq_hz`, `delay_s`, `l_henry`, `c_farad`,
  `r_ohm`. UI shows µF / mH / Ω; internal values are SI.
- Errors: `thiserror` in libraries, `anyhow` only in the app binary. No `unwrap()`/`expect()` outside
  tests, except for documented invariants.
- No allocation, locking or logging inside audio callbacks.
- Tests: write the failing test with a known analytic answer **before** the implementation.
  Use `approx` for float asserts and state the tolerance with a reason.
- Golden files live in `testdata/`. Never "fix" a golden file to make a test pass. Ask first.
- Commits: conventional style (`feat(xover): …`), one logical change each, with the attribution
  trailer requested by the environment.
- Decisions about acoustics or architecture go in `docs/decisions/NNN-title.md` (context, decision,
  consequences).

## Safety rules (hardware)
- Default output level −30 dBFS. Never raise the default.
- A driver with role `tweeter` never gets a sweep starting below 2 kHz unless the user overrides it
  in the UI, and the UI reminds them about a series protection capacitor.
- Never write code that starts playback without an explicit user action.

## Stop and ask the human when…
- a fact about the S-92 or the drivers is missing from SPEAKER.md (don't invent dimensions or T/S values);
- a test needs real hardware or a real export from REW/VituixCAD that is not in `testdata/`;
- a UI decision is not covered by UI.md;
- an external format detail (UMIK-1 cal file, FRD/ZMA quirks, DATS V3 wiring) can't be verified from a
  real file or measurement;
- you want to add a dependency that pulls in a large framework, or change the workspace layout;
- something would go against a non-goal in VISION.md.

Write the question into STATUS.md under "Open questions" and continue with something unblocked.

## Things that are easy to get wrong
- UMIK-1 and the output device have **separate clocks**. No loopback. Timing comes from the acoustic
  timing reference (PLAN.md Phase 3). Don't assume sample-locked playback and capture.
- Phase comparisons between drivers are only valid if they share the same t0 and mic position.
- Smoothing: use power (magnitude) smoothing for display; don't smooth phase for the simulator.
- Inductor DCR matters for woofer paths. Always model it.
- FRD/ZMA columns: frequency, magnitude (dB or Ω), phase (degrees). Some exports omit phase.
