//! Passive crossover simulator for Atticus: circuit model, ladder solver, acoustic summation.
//! The optimiser and snapping to purchasable parts come in Phase 8.
//!
//! Pure math: no UI, no audio I/O, no global state. Internal values are SI
//! (`l_henry`, `c_farad`, `r_ohm`). Each driver path is a ladder solved with ABCD
//! two-ports (docs/decisions/003-ladder-abcd-solver.md).

mod circuit;
mod driver;
mod element;
mod error;

pub use circuit::{Circuit, Path, PathResult, SimResult, group_delay_s};
pub use driver::{DriverModel, SPEED_OF_SOUND_M_S, delay_from_distance_s};
pub use element::Element;
pub use error::XoverError;
