# Making the VituixCAD reference files (G7)

**Goal:** simulate one small crossover in VituixCAD with the exact driver data Atticus uses,
then export two text files. A test then checks that Atticus and VituixCAD agree within
0.2 dB and 3°. You don't need any VituixCAD experience: this guide only uses the parts you need.

Time: about 30 minutes. Sources: the official VituixCAD manual and changelog
(kimmosaunisto.net). Points the manual does not spell out are marked **(check)**: look and
write down what you see.

## What you are building

```
 Generator ──[ L 1.8 mH, DCR 0.40 Ω ]──┬──────── Driver (+)
 2.83 V, 0 Ω                            │
                                    [ C 15 µF ]
                                        │
 Generator (−) ─────────────────────────┴──────── Driver (−)   (all to ground)
```

The driver is the synthetic Visaton W 200 S impedance model with a perfectly flat 90 dB,
0° response, so any difference comes from the simulators, not the data.

## 0. Files to copy to the Windows machine

From this repo:

| Repo file | Copy it as | Why |
|---|---|---|
| `testdata/synthetic/flat-90db.frd` | **`flat hor 0.frd`** | VituixCAD reads the angle from the filename (`hor 0`) |
| `testdata/synthetic/woofer-model-w200s.zma` | `woofer-model-w200s.zma` | name doesn't matter |

## 1. Install

1. Download VituixCAD from https://kimmosaunisto.net/Software/Software.html. The current
   version is **3**. Version 2 has ended and v2 auto-updates to v3, so just use v3.
   Needs Windows 7 SP1–11 and .NET Framework 4.8.
2. Run the installer and start VituixCAD.

## 2. New project

1. **File → New**. If it offers to create project subfolders, either answer is fine.
2. The **Crossover** tab (the schematic) opens by default.

## 3. Load the driver data (Drivers tab)

1. Open the **Drivers** tab. There is a driver called "Driver #1". Rename it `woofer`.
2. **Frequency response:** click the open button of the frequency-response list (or drag
   `flat hor 0.frd` into the list). The list should show it as **hor 0°**.
3. **Impedance:** click the folder button next to the impedance field (or drop
   `woofer-model-w200s.zma` into the text box).
4. Make sure these settings are **neutral**:

   | Setting (Drivers tab) | Set to |
   |---|---|
   | Scaling (dB) | 0 |
   | Smoothing | none |
   | Delay | 0 |
   | Polarity invert | off |
   | Mute | off |
   | **Minimum phase** checkbox | **off** (on would throw away the phase in the file) |
   | Reference angle | 0° hor |
   | Impedance scaling | 1 |
   | BS (baffle) checkbox | off |

5. **Options** menu: keep **Normalize SPL** checked (the default) and set **DSP system** to
   **Analog**. Leave the other settings alone.

## 4. Draw the circuit (Crossover tab)

Shortcut keys place parts: **L** inductor, **C** capacitor, **W** wire, **G** ground,
**D** driver. Hold **Shift** to place a part vertically. **Esc** or right-click cancels.
A **red dot** on a terminal means it is not connected yet.

1. There should be a **Generator** already **(check)**. If not, add one from the component menu.
2. Place an inductor **L** to the right of the generator's + terminal.
3. Place a driver **D** to the right of the inductor.
4. Place a capacitor **C** vertically (**Shift+C**) between the inductor and the driver, going
   down to a ground **G**.
5. Wire it up with **W**: generator + → L → (node) → driver +; the node → C → ground;
   driver − → ground; generator − → ground. Space, Enter or right-click ends a wire.
6. Click the driver symbol. In the list box **below the schematic**, pick the `woofer` model
   from step 3.

### Values (select a part, then edit the Parameters grid below the schematic)

Type values with metric prefixes (`1.8m` = 1.8 mH, `15u` = 15 µF).

| Part | Field | Value |
|---|---|---|
| Generator | Eg | `2.83` (V) |
| Generator | Rg | `0` **(check the default)** |
| Inductor | Value | `1.8m` |
| Inductor | DCR | `0.4` |
| Inductor | Rpar | `10M` or more (any value under 1 MΩ is simulated) |
| Inductor | Cpar | `0` (anything over 100 pF is simulated) |
| Capacitor | Value | `15u` |
| Capacitor | ESR | `0` |
| Driver | X, Y, Z, R, T | all `0` |

⚠ **Type the inductance first, then the DCR.** VituixCAD rescales the DCR automatically when
L is changed with the mouse wheel or arrow buttons. After typing, check that DCR still reads
0.4. Don't scroll over these fields.

## 5. Export the two files

**File → Export ▸** has a list of items. Do these two and save them with exactly these names:

| Export item | Save as |
|---|---|
| **Frequency response** | `bw2-lp-spl.frd` |
| **Load impedance of Generator** | `bw2-lp-impedance.zma` |

Then open both in Notepad and check that each line has three numbers (frequency, value,
phase) with a **decimal point**. Header lines are fine.

## 6. Bring them back

Put both files in `testdata/vituixcad/` in this repo (create the folder) and tell Claude.
The test `crates/atticus-xover/tests/vituixcad_golden.rs` is then switched on:

```sh
cargo test -p atticus-xover --test vituixcad_golden -- --ignored
```

If you get stuck, a screenshot of the Crossover tab and of the Drivers tab is the most useful
thing to send.
