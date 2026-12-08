# Atticus

A focused macOS app that takes one pair of loudspeakers from "drivers in a box" to "measured,
crossed-over and verified", using a miniDSP UMIK-1 and a Dayton DATS V3. Built for the Kenwood
S-92 rebuild.

- Why: [VISION.md](VISION.md) · What v1 must do: [GOAL.md](GOAL.md) · Order of work: [PLAN.md](PLAN.md)
- The speaker: [SPEAKER.md](SPEAKER.md) · UI: [UI.md](UI.md) · Terms: [GLOSSARY.md](GLOSSARY.md)
- Current state: [STATUS.md](STATUS.md)

## Build

Rust stable, macOS on Apple Silicon.

```sh
cargo run -p atticus-app
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## App bundle

```sh
./scripts/bundle-macos.sh      # → target/bundle/Atticus.app (release build, icon, ad-hoc signed)
```

The bundle declares microphone use (`NSMicrophoneUsageDescription`), so macOS asks once for
permission to record the UMIK-1. It is signed ad-hoc, not notarised: on first launch use
right-click → Open.

## Developer flags

`--step N` (1–5) · `--demo-capture` (simulated, no sound) · `--zma role:file` · `--near file` ·
`--far file` · `--measured file` · `--design file.json` · `--explain key`

