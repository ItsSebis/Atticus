# Measuring with Atticus

A practical guide for the S-92 rebuild: from the first impedance curve to the verified
crossover. The in-app "?" buttons give the short version of each idea; this is the long one.

## 1. Safety first

- **Level.** Every sweep plays at **−30 dBFS** by default. Start with the amplifier volume
  low, play one sweep, then raise the amplifier (not Atticus) until the sweep is clearly
  above the room noise. Never raise it so far that the woofer audibly strains.
- **Tweeter.** A tweeter dies quickly from low frequencies. Atticus never sweeps a tweeter
  below **2 kHz** unless you tick the override, and the ND25FA-4 resonates at ≈ 1.5 kHz.
  Always put a **series protection capacitor** in front of the tweeter while measuring
  without a crossover. A bipolar electrolytic of about **100 µF** works well. With the
  ≈ 3 Ω tweeter it is a 6 dB/oct high-pass at ≈ 530 Hz: it stops anything deep and costs
  only −0.3 dB / 15° at 2 kHz. Atticus can take its effect back out of the tweeter
  measurement (Drivers step) if you enter its value.
- **No surprises.** Atticus only plays sound when you press a measure button.

## 2. Where and how

- **Room.** In the 5.2 × 4.2 × 2.55 m room, put the speaker on a stand in the middle, tweeter at
  about half the ceiling height (≈ 1.25 m). The first reflection (floor/ceiling) then arrives
  ≈ 5 ms after the direct sound, so gated data is good **above ≈ 200 Hz**.
- **Microphone.** UMIK-1 on a mic stand, **1 m** in front of the baffle, on the **tweeter
  axis**, pointing at the speaker (use the 0° calibration file). Don't touch it until all
  three drivers of a cabinet are measured.
- **Quiet.** Fridge, fan and traffic noise show up at the low end; measure in a quiet moment.

## 3. Wiring (timing reference)

The UMIK-1 and the Mac's output have separate clocks and there is no loopback, so Atticus times
every capture with a short sweep through the tweeter
(docs/decisions/004-acoustic-timing-reference.md):

| Amplifier channel | Connected to | Stays connected? |
|---|---|---|
| **Left** | Tweeter (through the protection capacitor) | Yes, for all drivers of a cabinet |
| **Right** | The driver you are measuring (woofer or midrange) | Switched per driver |

When the tweeter itself is measured, both sweeps play on the left channel. Keep the tweeter and
the mic where they are between drivers: that is what makes the drivers' timing comparable.

## 4. The five steps

### ① Impedance & T/S
- With the DATS V3 (once its procedure exists, see docs/dats-v3.md) or by importing a ZMA.
- Measure each driver **in free air** (lying on a soft cloth, cone up, nothing touching it).
- For Mms/Vas/BL: fix a known mass to the cone (10–20 g for the woofer), measure again, and
  enter the mass and the new resonance.
- Then measure the woofer **in the cabinet** to see the box/port tuning (≈ 50 Hz expected).

### ② Drivers
- Choose output and microphone (the UMIK-1 is selected automatically when plugged in).
- Sweep length **5 s** (needed for accurate data down to 20 Hz). Woofer from 10 Hz,
  midrange from 100 Hz, tweeter from 2 kHz.
- Press **Measure next driver**: woofer → midrange → tweeter, then switch to the other cabinet.
- Check each impulse response: one clear peak, nothing big before it. Set the gate end just
  before the first reflection (5 ms by default).

### Near-field (woofer)
- Mic **≈ 5 mm** in front of the woofer's dust cap, pointing straight at it, same level.
- The near-field response is valid at low frequencies only. Merge it in the Prepare step.
- The S-92's rear port also radiates bass. Measuring it near-field and adding it is not in
  Atticus yet.

### ③ Prepare
- Load the near-field and the gated far-field (or take the far-field from the Drivers step).
- Click the plot where both curves are trustworthy (≈ 250–400 Hz): that is the merge point.
- The baffle step is on by default (271 mm baffle). **Accept merged response**, then send it
  to the crossover.

### ④ Crossover
- Load each driver's FRD and ZMA (or use the ones from the earlier steps).
- Add parts per driver, press **Textbook start values**, then **Optimise**.
- Pick SoundImports series and **Snap to real parts** (re-optimising while snapping).
- Save the design, export the parts list and the schematic.

### ⑤ Verify
- Build the crossover, connect the speaker to the **left** channel, keep the same mic
  position, and press **Measure built speaker**.
- The goal (VISION.md): within **±1.5 dB of the simulation, 200 Hz–15 kHz**, 1/6 octave.

## 5. When something looks wrong

| Symptom | Likely cause |
|---|---|
| "Measurement failed: … too short" | Recording started late; try again, close other audio apps |
| Large clock drift (> 50 ppm) | Unusual for USB devices; check the sample rate is 48 kHz on both |
| Impulse with several peaks | Reflection inside the gate, or the mic was moved |
| Woofer phase jumps between captures | Tweeter or mic moved: re-measure all drivers of that cabinet |
| Dropouts reported | Close other audio software; restart the UMIK-1 |
