# VISION — Atticus

> A focused macOS app that takes one pair of loudspeakers from "drivers in a box"
> to "measured, crossed-over and verified", using a miniDSP UMIK-1 and a Dayton DATS V3.

Atticus is a working name; the project started with two Kenwood S-92 cabinets found in an attic.

---

## 1. Why this exists

The project is two Kenwood S-92 three-way cabinets being rebuilt as accurate home-cinema
front speakers:

- **Woofer:** new driver (the originals are defective).
- **Midrange:** original Kenwood driver, kept for now (one has a dent).
- **Tweeter:** new dome tweeter.
- **Cabinet and front:** the original enclosure and front are kept. Building cabinets is the
  hardest part, so it is the part that gets reused.
- **Existing crossover:** only a single electrolytic capacitor in series with the tweeter.
  A real 3-way passive crossover has to be designed from scratch.
- **Goal:** accuracy, not loudness.

The existing tools all work, but the workflow is split across them:

| Tool | Strength | Problem for this project |
|---|---|---|
| REW | Excellent measurement engine, runs on macOS | Dense UI, no guided workflow, no crossover design |
| Dayton DATS software | Made for the DATS V3 | Windows-only, does not run reliably on Apple Silicon |
| VituixCAD | Excellent crossover simulator | Windows-only, separate data shuffling (FRD/ZMA files) |

Atticus covers the **one path** from first impedance sweep to verified crossover, on a Mac,
in one window, with one project file.

## 2. What it is

- A **native macOS app** (Apple Silicon first) written in **Rust**.
- A **guided workflow**, not a toolbox. Every screen answers "what do I do next?".
- **Hardware support for exactly two measurement devices:**
  - **miniDSP UMIK-1** (USB measurement microphone) with its per-unit calibration file.
  - **Dayton Audio DATS V3** (USB impedance analyser, appears as a USB audio codec).
- An **integrated passive crossover designer** that simulates the network against real,
  measured driver data, including driver impedance, inductor resistance and the summed
  acoustic response with phase.
- A **verification loop**: measure the finished speaker and overlay it on the simulation.

## 3. What it is not (non-goals)

These are deliberate. Saying no keeps the project finishable.

- Not a REW replacement. No room EQ, no RT60, no waterfall-for-its-own-sake, no generator toolbox.
- Not a box designer. The S-92 cabinet volume and port are given; at most we report the
  driver's behaviour in that box.
- No active / DSP crossovers in v1 (FIR, miniDSP export). Possibly later.
- No support for arbitrary audio interfaces beyond what the workflow needs (macOS output device +
  UMIK-1 + DATS V3). Others may happen to work; they are not tested.
- No Windows or Linux builds in v1. The code should not *prevent* them, but nobody tests them.
- No cloud, no accounts, no telemetry.

## 4. Who it is for

Primarily the author: a programmer and DIY audio hobbyist rebuilding one pair of speakers.
Secondarily, other DIY builders on a Mac with the same two devices. The UI assumes a curious
person who is **not** an acoustics engineer. Every number shown should have a one-line
explanation available.

## 5. Principles

1. **Correct before pretty.** A beautiful graph of a wrong measurement is worse than no graph.
   Every DSP stage is tested against synthetic signals with known answers and cross-checked
   against REW / VituixCAD on real data.
2. **Workflow over features.** If a feature does not move the S-92 project forward, it waits.
3. **Never a dead end.** Import and export standard FRD and ZMA files from day one, so all
   data can go to or come from REW and VituixCAD at any point.
4. **Protect the hardware.** Tweeters die easily. Sweep levels default low, the app warns before
   full-range sweeps on a tweeter, and it suggests a protection capacitor.
5. **Explain the physics where it is used.** Gating, near-field merge, minimum phase, Qts and
   acoustic offset each get a short explanation in the UI, written for a smart non-expert.
6. **Project files are plain text.** Measurements and designs live in a human-readable project
   folder (JSON/TOML + FRD/ZMA), diff-able and version-controllable with git.

## 6. The workflow it enables

```
 ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐
 │ 1. Impedance │→ │ 2. Driver    │→ │ 3. Merge &   │→ │ 4. Crossover │→ │ 5. Verify    │
 │    & T/S     │  │    responses │  │    prepare   │  │    design    │  │    build     │
 │  (DATS V3)   │  │  (UMIK-1)    │  │              │  │              │  │ (UMIK-1)     │
 └──────────────┘  └──────────────┘  └──────────────┘  └──────────────┘  └──────────────┘
  free air + in    woofer/mid/tweeter  near-field +       simulate, tune,   measure result,
  S-92 box, Zobel  on baffle, fixed    gated far-field,   optimise, BOM     overlay with
  candidates       mic, same timing    baffle step,       with real parts   simulation
                   reference, off-axis min-phase check
```

## 7. What success looks like

- Both S-92 speakers are rebuilt with a crossover designed in Atticus.
- The measured on-axis response of the finished speaker matches the Atticus simulation within
  about ±1.5 dB from 200 Hz to 15 kHz (1/6-octave smoothing, same mic position).
- Atticus impedance and T/S results agree with REW + DATS on the same drivers within normal
  measurement scatter.
- The whole workflow, from empty project to crossover parts list, fits in one evening once the
  drivers are mounted.
- The app is something the author still enjoys opening, rather than something tolerated.

## 8. Possible futures (not promises)

- Active crossover export (biquads for miniDSP, FIR).
- Off-axis polar maps and power-response / directivity-index views.
- A small "driver library" built from your own measurements.
- Publishing the app for other Mac DIY builders.
