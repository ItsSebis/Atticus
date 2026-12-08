# SPEAKER.md — the Kenwood S-92 rebuild

Facts about the actual speaker. Claude Code must not invent anything here.
Fill in every `TODO`. Write "unknown" if you really don't know, and add how it could be measured.

## 1. Known so far

- Two Kenwood S-92 three-way cabinets, found in the attic.
- **Woofer:** original drivers defective, replaced by a new Visaton W 200 S, 8 Ω (ordered).
- **Midrange:** original Kenwood midrange, kept for now. One has a dent in the cone/dome.
- **Tweeter:** replaced by a new Dayton Audio ND25FA-4 dome tweeter (ordered).
- **Original crossover:** only a small electrolytic capacitor in series with the tweeter. No real
  woofer/mid network.
- Original cabinet and front are kept; the front should stay visible (no covering grille changes).
- New damping wool ordered.
- Use: home-cinema front L/R. Priority is accuracy, not loudness.
- Measurement amp: Fosi Audio amplifier, **stereo** (needed for the timing reference, ADR 004:
  tweeter on one channel, the driver under test on the other). Also available: t.amp 1200E, Focusrite Scarlett 2i2.
- Measurement gear: miniDSP UMIK-1 (on its way), Dayton DATS V3 (ordered), MacBook Pro M6.
- Original front label: "Maximum input power 120 W, frequency response 35 Hz–20 kHz, impedance 8 Ω".

## 2. Cabinet (per cabinet, both should be identical)

| Property | Value | How measured |
|---|---|---|
| Outer dimensions W × H × D (mm) | 271 × 481 × 210, **without** the 5 mm front panel | tape measure |
| Baffle thickness (mm) | 15 (10 mm plywood front wall + 5 mm front panel), assumed | owner's best guess; check at a cutout edge |
| Wall thickness / material | 10 mm plywood | tape measure |
| Internal net volume (litres) | ≈ 20.5 L (estimate) | gross 251 × 461 × 190 mm = 22.0 L (10 mm front and back walls); minus midrange body ≈ 0.2 L, woofer ≈ 1 L (guess), port tube ≈ 0.15 L |
| Box type (sealed / ported / passive radiator) | ported (bass reflex) | visual |
| Port: diameter, length, position (if ported) | Ø 50 mm, 70 mm long, on the back panel in the top corner opposite the tweeter (mirrored L/R) | tape measure; estimated tuning ≈ 52 Hz (20 L, end correction 1.46·r), to be confirmed by impedance measurement |
| Bracing | none | visual |
| Baffle edge shape (sharp / rounded radius) | box edges 90°; the front panel has a 45° chamfer around its edge (picture-frame look). TODO: chamfer width | visual, photo |
| Terminal type | TODO | |

## 3. Driver layout on the baffle

Measure from the **bottom-left corner of the front baffle**, to the driver centre, in mm.

| Driver | X (mm) | Y (mm) | Cutout Ø (mm) | Depth of acoustic centre / dome vs. baffle (mm) |
|---|---|---|---|---|
| Woofer | 135.5 (centre) | 130 | TODO | new driver: TODO (from datasheet) |
| Midrange | 112 | 311 | TODO | dust cap ≈ 10 mm behind baffle surface |
| Tweeter | 112 | 417 | TODO | dome ≈ level with baffle surface |

The coordinates are for the cabinet with the mid and tweeter left of centre when viewed from the front
(the left one in the photo). The other cabinet is mirrored: mid and tweeter at X = 159 mm. The port
is at the back, in the top corner on the side opposite the tweeter.

Centre-to-centre distances: woofer → mid 182 mm, mid → tweeter 106 mm.

Does the midrange have its own sealed back chamber? No separate chamber in the cabinet: the midrange is a **sealed-back driver** (closed can ≈ Ø 67 mm × 52 mm deep, ≈ 0.18 L), so the woofer/port box does not load it.

Photo of the front: `docs/img/s92-front.jpg` (original: `s92-front.HEIC`). Left cabinet still has the original mid and tweeter fitted.

## 4. Drivers

### Woofer (new)
- Manufacturer / model: Visaton W 200 S, 8 Ω (Art. No. 9030)
- Datasheet: `docs/datasheets/visaton-w200s-8.pdf` (one sheet covers the 4 Ω and 8 Ω versions);
  T/S from https://www.visaton.de/en/products/drivers/woofers/w-200-s-8-ohm
- Nominal impedance: 8 Ω
- Datasheet T/S: Re 6.0 Ω, Fs 30 Hz, Qts 0.33, Qes 0.36, Qms 3.59, Vas 70 L, Sd 214 cm²,
  Xmax not stated (only x_mech ±10 mm), Le 2.2 mH, Mms 26 g, BL 9.0 Tm
- Sensitivity 88 dB 1 W/1 m (= 2.83 V at 8 Ω). Power 75 W rated / 115 W max. Range up to 6 kHz (−10 dB).
- Visaton box suggestion: bass reflex 20 L / fb 45 Hz. The S-92 (≈ 20 L, ≈ 52 Hz est.) is close.
- Mechanics: flange Ø 232 mm, cutout Ø 184 mm, screw holes Ø 5 mm on a Ø 218 mm circle,
  mounting depth 88 mm behind a 7 mm flange.
- Note: some distributors list Fs 46 Hz / 50 W. Those figures belong to the plain W 200, not the W 200 S.
- Does it fit the original cutout without modification? TODO (compare 184 mm cutout / 218 mm hole circle with the octagonal recess)
- Datasheet values are to be verified with the DATS V3.

### Midrange (original Kenwood)
- Markings / part number: TODO
- DC resistance (multimeter): 4.7 Ω (so probably 6 Ω nominal; the cabinet label says 8 Ω system)
- Nominal impedance: unknown; measure with DATS V3 once it arrives
- The two units are labelled **Mid A** (no dent) and **Mid B** (dent in the dust cap). Both are used,
  one per cabinet. Size of the dent: TODO. Atticus must check that A and B match closely enough.
- Construction: cone with dust cap, sealed back (can ≈ Ø 67 × 52 mm).
- Usable range guess: TODO (to be measured)

### Tweeter (new dome)
- Manufacturer / model: Dayton Audio ND25FA-4 (1" soft dome, neodymium)
- Datasheet: `docs/datasheets/dayton-nd25fa-4.pdf`; Dayton also publishes FRD/ZMA:
  https://daytonaudio.com/images/resources/data-files/ND25FA-4_data.zip
- Nominal impedance 4 Ω, Re 3.2 Ω, Fs 1,350 Hz, Qts 1.56 (Qes 2.61, Qms 3.87), Le 0.03 mH, Sd 7.5 cm².
  Vas, Mms, BL and Xmax: not stated.
- Sensitivity 90 dB at 2.83 V/1 m (≈ 2 W into 4 Ω). Comparable to the woofer's 1 W figure that is
  ≈ 87 dB/1 W. Power 20 W RMS / 40 W max.
- Recommended min. crossover frequency: not stated. Range given as 2.5–20 kHz; "flat above 3 kHz".
  Rule of thumb ≥ 2 × Fs ≈ 2.7 kHz with a steep (LR4) slope.
- Has ferrofluid? Yes (ferrofluid cooling).
- Dayton's own measured data package (`testdata/vendor/dayton/`, 2015; FRD at 0/15/30/45°
  from 500 Hz, 2.83 V / 1 m, near-field below 450 Hz, 1/24 oct; ZMA at 0.28 V free air):
  mean SPL 2–20 kHz 90.4 dB; impedance peak **4.96 Ω at 1,490 Hz** (datasheet Fs 1,350 Hz);
  Re ≈ 2.8–3.0 Ω (datasheet 3.2 Ω). Our own DATS measurement will decide.
- Mechanics: round faceplate Ø 66 mm, cutout Ø 45 mm, 4 × Ø 4.2 mm holes on Ø 56 mm circle,
  total depth 35.9 mm.
- Mounting: fits original cutout / adapter plate needed? TODO. The original square tweeter
  opening looks larger than 45 mm, so an adapter plate is likely.

## 5. Design constraints and wishes

Owner's brief: "high quality, DIY home cinema". Defaults below agreed 2026-12-08.

- Target crossover topology: LR4 **acoustic** target slopes; the optimiser picks the electrical order.
- Rough crossover points: woofer → mid ≈ 400–600 Hz, mid → tweeter ≈ 3–4 kHz (tweeter Fs 1,350 Hz,
  so not below ≈ 2.7 kHz). Final values come from the measurements.
- Minimum allowed system impedance: 3.2 Ω.
- Target sensitivity / acceptable level padding: pad down to the least sensitive driver. Accuracy over loudness.
- Budget for crossover parts per speaker: €150, soft limit (reported in the BOM, not enforced).
- Inductor preference: air core for mid and tweeter; a cored low-DCR coil is allowed on the woofer
  series L if it saves more than ≈ 0.3 Ω DCR.
- Where the crossover will be mounted: on a board inside the cabinet, away from the woofer magnet.
- Placement: home-cinema front L/R, ≈ 50 cm from the front wall and fairly close to the side walls,
  on stands (still to build or buy). Target tweeter height ≈ 0.95–1.05 m (stand ≈ 55–63 cm; lower
  is OK for looks). At 3 m that puts the ear at most ≈ 2° above the tweeter axis, inside the ±10° vertical window.
  → **partial baffle-step compensation, ≈ 3 dB** as the starting point.
- Listening setup: the owner wants freedom over where to sit. Design target = **listening-window
  average** (0°, ±15°, ±30° horizontal; ±10° vertical), weighting vertical evenness because of the
  106 mm mid–tweeter spacing. Reference axis = tweeter axis.
- Bi-amp/bi-wire terminals wanted? No.

## 6. Measurement environment

- Room for measurements (size, ceiling height): 5.2 × 4.2 m, ceiling 2.55 m. Plan: measure indoors (outdoors is possible but gains little); final setup decided before Phase 5.
- Speaker stand height / can it be placed on a stand in the middle of the room? Yes, middle of the room is possible; stand to be organised.
- Nearest reflecting surface distance from mic/speaker: floor and ceiling. With source and mic at 1.275 m height (half the ceiling) and 1 m apart, the first reflection arrives about 5.1 ms after the direct sound, so gated data is reliable down to about 200 Hz.
  (sets the usable gate length → lowest reliable gated frequency)
- Mic stand available? Not yet.
- UMIK-1 serial number (for calibration file): TODO, mic not delivered yet. Calibration files go in `testdata/umik1/`.

## 7. Measurement log

Add a line every time something is measured, so the app's results can be compared to it.

| Date | What | Tool | File | Notes |
|---|---|---|---|---|
| | | | | |
