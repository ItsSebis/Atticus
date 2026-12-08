# UI.md — what "better than REW" means

Claude Code builds the UI from this file. Anything not written here is a decision to ask about,
not to guess. Fill in the `TODO`s; sketches (even phone photos of paper drawings) go in
`docs/ui/` and are referenced here.

## 1. What annoys me about REW (and the DATS software)

List concrete moments, not general feelings. These become the design requirements.

Owner's notes (has not used REW much, partly because learning it felt like too much work):

1. **Old-looking interface.** → Atticus looks like a current macOS app.
2. **Pop-out windows** everywhere. → One window. Panels sit inside the layout and never float.
3. **Features sorted in no natural order.** → Features appear only in the workflow step where they
   are used, in the order you need them.
4. **Too technical.** → Plain words first, the technical term second; every number has a one-line
   explanation (VISION §4/§5).
5. **Steep learning curve.** → The step panel always says what to do next; defaults just work.

## 2. What I like and want to keep

Nothing specific from REW; the owner has not used it enough to have favourites.

## 3. Apps whose look/feel I like

Clean native macOS look: calm colours, dense but not crowded. Reference: Logic Pro's mixer.

## 4. Global layout (proposal — change freely)

```
┌───────────────────────────────────────────────────────────────────┐
│  Project: S-92  [L|R]      ① Impedance ② Drivers ③ Prepare ④ Crossover ⑤ Verify │
├──────────────┬────────────────────────────────────────────────────┤
│              │                                                    │
│  Step panel  │                  Main plot area                    │
│  (what to do │                                                    │
│   now, inputs│                                                    │
│   big button)│                                                    │
│              ├────────────────────────────────────────────────────┤
│              │  Secondary plot / data table / explanation panel   │
├──────────────┴────────────────────────────────────────────────────┤
│  Devices: UMIK-1 ● DATS ● Output: Fosi via … ●   Level −30 dBFS   │
└───────────────────────────────────────────────────────────────────┘
```

- Steps are a guided sequence but always clickable (no forced wizard). **Agreed.**
- Left vs. right speaker: **one project with two cabinets** (Left, Right): one shared crossover design,
  measurements per cabinet, plus a check that L and R driver responses match. See `docs/decisions/001-one-project-two-cabinets.md`.
- Light mode, dark mode, or follow macOS? **Follow macOS.**

## 5. Per-screen requirements

Every screen: step panel on the left with **one** primary action button; plots on the right.

### ① Impedance & T/S
- Must show: |Z| + phase plot; T/S table with **datasheet** and **measured** columns side by side,
  differences highlighted.
- Primary action: **Measure impedance**.

### ② Driver responses
- Must show: checklist of woofer / mid / tweeter × Left / Right cabinet; impulse response with gate
  markers; a visible "don't move the mic" reminder.
- Primary action: **Measure next driver**.

### ③ Prepare (merge, baffle step)
- Must show: near-field and far-field overlay with a draggable merge-frequency marker;
  baffle-step preview.
- Primary action: **Accept merged response**.

### ④ Crossover
- Schematic style: **three vertical columns** (woofer / mid / tweeter), each a list of parts.
- Editing values: **type the value, or scroll over it to nudge**. Units µF / mH / Ω.
- Plots: summed + per-driver SPL on top, system impedance below; phase and group delay one click away.
- Snapped-to-real-parts result: **before/after overlay** on the same plot.
- Primary action: **Optimise**, then **Snap to real parts**.

### ⑤ Verify
- Must show: measured vs. simulated overlay, difference curve, pass/fail line for ±1.5 dB
  200 Hz–15 kHz, per cabinet.
- Primary action: **Measure built speaker**.

## 6. Plot behaviour

- Default Y range for SPL: 50 dB window, autoscale off.
- Default smoothing shown: 1/6 octave.
- Mouse: scroll = zoom, drag = pan, hover = read-out of all curves at that frequency,
  double-click = reset view.
- Curve colours: fixed per driver (woofer / mid / tweeter / sum), the same on every screen.
- Keyboard shortcuts: ⌘1–⌘5 = workflow steps, Space = start/stop measurement,
  ⌘Z / ⌘⇧Z = undo/redo in the crossover editor.

## 7. Explanations

- Where: a small **"?"** next to each concept opens a short explanation in the secondary panel.
  Never a pop-up window.
- Tone: short and practical, with a link to `docs/measuring.md` for details.

## 8. Language

- UI language for v1: English (GOAL.md). German later: **yes**.
