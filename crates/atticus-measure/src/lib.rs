//! Measurement procedures for Atticus: acoustic driver responses, impedance, T/S parameter
//! fitting and near-field/far-field merging.
//!
//! The math parts are pure and testable without hardware.

mod ts;

pub use ts::{
    AddedMass, InductanceModel, MeasureError, TsFit, TsParams, added_mass_dual, added_mass_single,
    bl_tm, estimate_classic, fit_ts, zobel,
};
