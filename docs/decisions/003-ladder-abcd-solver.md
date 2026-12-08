# 003 — Crossover paths solved as ABCD ladders, not by general nodal analysis

## Context
PLAN.md Phase 7 suggests a complex nodal admittance matrix solved with LU (`nalgebra`) at each
frequency. G8, however, limits v1 to "add, remove and reorder elements, no free-form wiring":
every driver path is a **ladder** of series and shunt elements from the amplifier to the
driver, and all paths sit in parallel on an ideal voltage source.

## Decision
Each element is a two-port with a 2×2 transmission (ABCD) matrix: series impedance Z →
[[1, Z], [0, 1]], shunt admittance Y → [[1, 0], [Y, 1]]. A path is the product of its
elements terminated by the driver impedance. Voltages and currents for the driver transfer,
the input impedance and the power per component come from walking back from the load. No
`nalgebra`, no matrix inversion.

## Consequences
- Exact for ladders and very fast: 3 paths × 640 points is microseconds, far inside the
  16 ms budget.
- Topologies that are not per-path ladders (a component shared between paths, series-type
  crossovers, bridged-T networks) cannot be expressed. Supporting them later means adding a
  nodal solver behind the same `Circuit::simulate` interface. The element model stays.
- The amplifier is an ideal voltage source (0 Ω output impedance), the usual simulator assumption.
