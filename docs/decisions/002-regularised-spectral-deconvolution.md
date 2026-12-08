# 002 — Deconvolution by regularised spectral inversion of the generated sweep

## Context
PLAN.md Phase 2 asks for Farina's log-sweep method: a time-reversed sweep with a −6 dB/oct
amplitude envelope as the inverse filter. That analytic inverse is only approximately flat
(ripple near the band edges and wherever the fades act). G2 asks for gain recovery within
±0.01 dB, so this matters.

## Decision
The inverse filter is computed in the frequency domain from the **exact generated sweep**
`x[n]`: `Inv(f) = conj(X) / (|X|² + ε) · B(f)`. `ε` is 10⁻¹² of the peak `|X|²` (numerical
safety only), and `B(f)` is 1 inside [f1, f2] and falls to 0 with a half-Hann taper: over **two octaves below
f1** and half an octave above f2. Inside the band this is exact for any linear system. It keeps
the Farina property that matters: harmonic distortion products land at negative time, before
t0, and are cut off by the pre-roll limit (`Deconvolver::max_pre_roll`).

## Consequences
- In-band magnitude and phase are exact up to float precision. The G2 tests use tight
  tolerances because of this.
- Out of band the response is deliberately forced to zero. Never read the IR's spectrum outside
  [f1, f2].
- The Deconvolver must be built for the exact sweep that was played (same fades and level).
  A stored measurement therefore has to record the sweep parameters.
- `B` is zero-phase, so the recovered IR rings a little **before t0**. Always extract it with a
  pre-roll (`Deconvolver::max_pre_roll`, half the 2nd-harmonic offset). Without one, even the
  mid band is off by ~0.15 dB.
- Accuracy near f1 depends on the sweep length, because a longer sweep allows a longer pre-roll.
  Measured worst gain error over 20 Hz–20 kHz for a 10 Hz–22 kHz sweep, IR ≥ 32k samples:

  | Low-edge taper | 2 s sweep | 5 s sweep |
  |---|---|---|
  | ½ octave | 0.26 dB | 0.037 dB |
  | 1 octave | 0.19 dB | 0.023 dB |
  | **2 octaves (chosen)** | 0.065 dB | **0.004 dB** |

  Rule of thumb: start the sweep an octave below the lowest frequency you need, and use ≥ 5 s
  when that frequency is ≤ 20 Hz. The wider taper amplifies sub-f1 noise more, but that band
  is out of band and never read.
