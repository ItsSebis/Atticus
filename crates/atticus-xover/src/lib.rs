//! Passive crossover simulator for Atticus: circuit model, ladder solver, acoustic summation.
//!
//! Pure math: no UI, no audio I/O, no global state. Internal values are SI
//! (`l_henry`, `c_farad`, `r_ohm`). Each driver path is a ladder solved with ABCD
//! two-ports (docs/decisions/003-ladder-abcd-solver.md).

mod catalog;
mod circuit;
mod design;
mod driver;
mod element;
mod error;
mod optimize;
mod parts;
mod target;

pub use catalog::{Catalog, CatalogPart, CatalogRules, PartKind, PartSeries};
pub use circuit::{Circuit, Path, PathResult, SimResult, group_delay_s};
pub use design::{BomRow, Design, DesignPath, Part};
pub use driver::{DriverModel, SPEED_OF_SOUND_M_S, delay_from_distance_s};
pub use element::Element;
pub use error::XoverError;
pub use optimize::{
    Field, OptimizeResult, OptimizeSettings, Param, Progress, Score, evaluate, optimize,
    snap_and_reoptimise,
};
pub use parts::{COIL_WIRE_MM, ESeries, SnapRules, air_coil_dcr_ohm};
pub use target::{PathTarget, Slope, Target};
