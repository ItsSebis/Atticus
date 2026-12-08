# 001 — One project, two cabinets, one shared crossover design

## Context
The S-92 pair is two mirrored cabinets with nominally identical drivers. The midranges are not
quite identical, though: Mid B has a dented dust cap. We could model this as two independent
projects (one per speaker), or as one project that holds both.

## Decision
One Project holds both Cabinets (Left and Right). Each Cabinet has its own measurements
(impedance, driver responses, verification). There is **one** Crossover design, built from one
chosen set of measurements and applied to both Cabinets. Atticus compares the L and R driver
responses and flags a mismatch that is too large to share a design.

## Consequences
- The project file format has a cabinet level from the start (`cabinets/left/…`, `cabinets/right/…`).
  Changing this later would mean migrating project files.
- If Mid A and Mid B differ too much, we will need per-cabinet tweaks to the design (for example a
  different L-pad). That is not supported yet and would be a new decision.
- Verification (G9) runs per Cabinet against the shared simulation.
