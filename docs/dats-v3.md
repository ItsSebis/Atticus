# Dayton DATS V3: discovery procedure

**Status: not done yet.** This is the plan for working out how the DATS V3 behaves before
Atticus measures impedance with it (PLAN.md Phase 4). Nothing below is assumed to be true until
it has been measured. Results go into the "Findings" section with the date.

## What we know (GOAL.md §2, product facts)
- The DATS V3 appears on macOS as a USB audio class device named **"USB Audio Codec"**.
- It is an impedance analyser: it drives the speaker through an internal reference resistor
  and records voltages. **Which input channel carries which voltage, and the reference
  resistor's value, are not known**, and that is what this procedure finds out.

## Equipment
- Resistors with **1 % tolerance**, e.g. **4.7 Ω, 8.2 Ω and 22 Ω**, ideally measured with a
  good multimeter (4-wire if possible).
- The DATS test leads, short and untwisted the same way for every run.

## Procedure
1. Plug in the DATS. Note what Atticus' device list shows (name, input and output channel
   counts, default sample rate).
2. **Open circuit** (leads not connected): play a sweep through the DATS output at a low
   level, record both input channels. Save the WAVs.
3. **Short circuit** (leads clipped together): same.
4. **Each resistor**: same.
5. For each case compute per frequency: |ch0|, |ch1|, ch0/ch1 and ch1/ch0 (complex).
6. Decide from the data:
   - which channel follows the voltage across the load (≈ 0 for short, largest for open),
   - which is the drive or reference voltage,
   - the reference resistance R_ref from Z_load = R_ref · V_load / (V_ref − V_load), checked
     against all three resistors (must agree within ≈ 1 %).
7. Check the result on the 8.2 Ω resistor: impedance error < 1 % mid-band (G4).
8. Compare with REW + DATS on the same resistor and on the woofer (G4: Fs and Qts within 3 %,
   Vas within 10 %).

## Open/short/load calibration (after discovery)
Store per device: the open and short measurements and R_ref. Use them to remove lead resistance
and stray capacitance from every impedance measurement.

## Findings
_None yet. Fill in after running the procedure (date, device firmware if shown, channel roles,
R_ref, residual errors)._
