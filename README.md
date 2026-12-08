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
