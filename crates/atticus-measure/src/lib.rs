//! Measurement procedures for Atticus: acoustic driver responses, impedance, T/S parameter
//! fitting and near-field/far-field merging.
//!
//! The math parts are pure and testable without hardware.

mod merge;
mod timing;
mod ts;

pub use timing::{CapturePlan, SweepRequest, TWEETER_MIN_HZ, TimedCapture, analyse_capture};

pub use merge::{
    MergeSettings, Merged, baffle_step, baffle_step_f3_hz, merge_near_far,
    nearfield_to_farfield_db, piston_radius_m, remove_series_cap, series_cap_transfer,
};

pub use ts::{
    AddedMass, InductanceModel, MeasureError, TsFit, TsParams, added_mass_dual, added_mass_single,
    bl_tm, estimate_classic, fit_ts, zobel,
};
