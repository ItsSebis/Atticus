//! Crossover optimiser: Nelder–Mead on log-scaled component values towards a `Target`.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::circuit::Circuit;
use crate::element::Element;
use crate::error::XoverError;
use crate::parts::air_coil_dcr_ohm;
use crate::target::Target;
use atticus_dsp::nelder_mead_with_restarts;

/// Which value of an element a parameter controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Resistance (series/shunt R, Zobel R, notch R).
    R,
    /// Inductance (series/shunt L, notch L).
    L,
    /// Capacitance (series/shunt C, Zobel C, notch C).
    C,
    /// L-pad series resistor.
    Rs,
    /// L-pad parallel resistor.
    Rp,
    /// Coil resistance (inductor elements). Editable; not meant as an optimiser parameter.
    Dcr,
}

impl Element {
    /// The value behind `field`, or `None` if this element has no such value.
    pub fn value(&self, field: Field) -> Option<f64> {
        use Element::*;
        match (*self, field) {
            (SeriesR { r_ohm } | ShuntR { r_ohm } | Zobel { r_ohm, .. }, Field::R) => Some(r_ohm),
            (SeriesNotch { r_ohm, .. } | ShuntNotch { r_ohm, .. }, Field::R) => Some(r_ohm),
            (SeriesL { l_henry, .. } | ShuntL { l_henry, .. }, Field::L) => Some(l_henry),
            (SeriesNotch { l_henry, .. } | ShuntNotch { l_henry, .. }, Field::L) => Some(l_henry),
            (SeriesC { c_farad } | ShuntC { c_farad } | Zobel { c_farad, .. }, Field::C) => {
                Some(c_farad)
            }
            (SeriesNotch { c_farad, .. } | ShuntNotch { c_farad, .. }, Field::C) => Some(c_farad),
            (LPad { rs_ohm, .. }, Field::Rs) => Some(rs_ohm),
            (LPad { rp_ohm, .. }, Field::Rp) => Some(rp_ohm),
            (
                SeriesL { dcr_ohm, .. }
                | ShuntL { dcr_ohm, .. }
                | SeriesNotch { dcr_ohm, .. }
                | ShuntNotch { dcr_ohm, .. },
                Field::Dcr,
            ) => Some(dcr_ohm),
            _ => None,
        }
    }

    /// Copy with `field` set to `v`, or `None` if this element has no such value.
    pub fn with_value(&self, field: Field, v: f64) -> Option<Element> {
        self.value(field)?;
        let mut e = *self;
        use Element::*;
        match (&mut e, field) {
            (SeriesR { r_ohm } | ShuntR { r_ohm } | Zobel { r_ohm, .. }, Field::R)
            | (SeriesNotch { r_ohm, .. } | ShuntNotch { r_ohm, .. }, Field::R) => *r_ohm = v,
            (SeriesL { l_henry, .. } | ShuntL { l_henry, .. }, Field::L)
            | (SeriesNotch { l_henry, .. } | ShuntNotch { l_henry, .. }, Field::L) => *l_henry = v,
            (SeriesC { c_farad } | ShuntC { c_farad } | Zobel { c_farad, .. }, Field::C)
            | (SeriesNotch { c_farad, .. } | ShuntNotch { c_farad, .. }, Field::C) => *c_farad = v,
            (LPad { rs_ohm, .. }, Field::Rs) => *rs_ohm = v,
            (LPad { rp_ohm, .. }, Field::Rp) => *rp_ohm = v,
            (
                SeriesL { dcr_ohm, .. }
                | ShuntL { dcr_ohm, .. }
                | SeriesNotch { dcr_ohm, .. }
                | ShuntNotch { dcr_ohm, .. },
                Field::Dcr,
            ) => *dcr_ohm = v,
            _ => return None,
        }
        Some(e)
    }

    /// Set the coil resistance, if this element has an inductor.
    fn with_dcr(&self, dcr: f64) -> Element {
        let mut e = *self;
        use Element::*;
        if let SeriesL { dcr_ohm, .. }
        | ShuntL { dcr_ohm, .. }
        | SeriesNotch { dcr_ohm, .. }
        | ShuntNotch { dcr_ohm, .. } = &mut e
        {
            *dcr_ohm = dcr;
        }
        e
    }
}

/// One free value for the optimiser.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Param {
    pub path: usize,
    pub element: usize,
    pub field: Field,
    pub min: f64,
    pub max: f64,
    /// For inductors: wire diameter in mm; the coil DCR is then re-estimated from L
    /// (`air_coil_dcr_ohm`) whenever L changes.
    pub wire_mm: Option<f64>,
}

impl Param {
    pub fn new(path: usize, element: usize, field: Field, min: f64, max: f64) -> Self {
        Self {
            path,
            element,
            field,
            min,
            max,
            wire_mm: None,
        }
    }
}

/// What "good" means and how hard to try.
#[derive(Debug, Clone, PartialEq)]
pub struct OptimizeSettings {
    /// Band in which responses are compared to the target.
    pub f_lo_hz: f64,
    pub f_hi_hz: f64,
    /// Lowest allowed system impedance anywhere on the grid (GOAL.md default 3.2 Ω).
    pub min_impedance_ohm: f64,
    /// Path responses are compared only where their target is above `level + floor_db`;
    /// deep stop bands don't matter.
    pub floor_db: f64,
    /// Weight of the summed response relative to each path.
    pub sum_weight: f64,
    pub input_voltage: f64,
    pub max_evals: usize,
}

impl OptimizeSettings {
    pub fn new(f_lo_hz: f64, f_hi_hz: f64) -> Self {
        Self {
            f_lo_hz,
            f_hi_hz,
            min_impedance_ohm: 3.2,
            floor_db: -30.0,
            sum_weight: 1.0,
            input_voltage: 2.83,
            max_evals: 40_000,
        }
    }
}

/// How well a circuit meets a target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Score {
    /// Objective value (lower is better): mean squared dB error per path and of the sum,
    /// plus the impedance penalty.
    pub error: f64,
    /// Largest |dB difference| to the target in the band (paths above the floor, and sum).
    pub max_deviation_db: f64,
    /// Lowest |Z| over the whole grid.
    pub min_impedance_ohm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub evals: usize,
    pub best_error: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OptimizeResult {
    pub circuit: Circuit,
    pub score: Score,
    pub evals: usize,
    pub cancelled: bool,
}

/// Penalty weight for impedance below the limit, per Ω² of deficit. Large enough that the
/// limit behaves almost like a wall (deficit ≪ 0.1 Ω) without making the surface flat.
const IMPEDANCE_PENALTY: f64 = 1e5;

fn db(z: atticus_dsp::Complex64) -> f64 {
    (20.0 * z.norm().log10()).max(-300.0)
}

/// Score `circuit` against `target`.
pub fn evaluate(
    circuit: &Circuit,
    target: &Target,
    settings: &OptimizeSettings,
) -> Result<Score, XoverError> {
    let r = circuit.simulate(settings.input_voltage)?;
    let mut error = 0.0;
    let mut max_dev: f64 = 0.0;
    let in_band = |f: f64| (settings.f_lo_hz..=settings.f_hi_hz).contains(&f);
    let floor = target.level_db + settings.floor_db;
    for (pi, path) in r.paths.iter().enumerate() {
        let (mut sum_sq, mut n) = (0.0, 0usize);
        for (i, &f) in r.freqs.iter().enumerate() {
            let t = db(target.path_response(pi, f));
            if !in_band(f) || t < floor {
                continue;
            }
            let d = db(path.acoustic[i]) - t;
            sum_sq += d * d;
            n += 1;
            max_dev = max_dev.max(d.abs());
        }
        if n > 0 {
            error += sum_sq / n as f64;
        }
    }
    let (mut sum_sq, mut n) = (0.0, 0usize);
    for (i, &f) in r.freqs.iter().enumerate() {
        if in_band(f) {
            let d = db(r.sum[i]) - db(target.sum_response(f));
            sum_sq += d * d;
            n += 1;
            max_dev = max_dev.max(d.abs());
        }
    }
    if n > 0 {
        error += settings.sum_weight * sum_sq / n as f64;
    }
    let mut min_z = f64::INFINITY;
    let mut penalty = 0.0;
    for z in &r.system_impedance {
        let m = z.norm();
        min_z = min_z.min(m);
        let deficit = (settings.min_impedance_ohm - m).max(0.0);
        penalty += deficit * deficit;
    }
    error += IMPEDANCE_PENALTY * penalty / r.system_impedance.len() as f64;
    Ok(Score {
        error,
        max_deviation_db: max_dev,
        min_impedance_ohm: min_z,
    })
}

/// Apply parameter values (already within bounds) to a copy of `base`.
fn apply(base: &Circuit, params: &[Param], values: &[f64]) -> Circuit {
    let mut c = base.clone();
    for (p, &v) in params.iter().zip(values) {
        let el = &mut c.paths[p.path].elements[p.element];
        if let Some(mut e) = el.with_value(p.field, v) {
            if let (Field::L, Some(wire)) = (p.field, p.wire_mm) {
                e = e.with_dcr(air_coil_dcr_ohm(v, wire));
            }
            *el = e;
        }
    }
    c
}

fn validate(circuit: &Circuit, params: &[Param]) -> Result<(), XoverError> {
    for p in params {
        let el = circuit
            .paths
            .get(p.path)
            .and_then(|path| path.elements.get(p.element))
            .ok_or_else(|| {
                XoverError::Invalid(format!("parameter points at missing element {p:?}"))
            })?;
        if el.value(p.field).is_none() {
            return Err(XoverError::Invalid(format!(
                "{el:?} has no {:?} value",
                p.field
            )));
        }
        if !(p.min > 0.0 && p.max >= p.min && p.max.is_finite()) {
            return Err(XoverError::Invalid(format!(
                "bad bounds {}–{}",
                p.min, p.max
            )));
        }
    }
    Ok(())
}

/// Optimise the free `params` of `circuit` towards `target`. Checks `cancel` between
/// evaluations and reports progress every 200 evaluations.
pub fn optimize(
    circuit: &Circuit,
    params: &[Param],
    target: &Target,
    settings: &OptimizeSettings,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<OptimizeResult, XoverError> {
    validate(circuit, params)?;
    // Search in log space; values are clamped into bounds on the way in.
    let to_values = |x: &[f64]| -> Vec<f64> {
        x.iter()
            .zip(params)
            .map(|(xi, p)| xi.exp().clamp(p.min, p.max))
            .collect()
    };
    let x0: Vec<f64> = params
        .iter()
        .map(|p| {
            let v = circuit.paths[p.path].elements[p.element]
                .value(p.field)
                .unwrap_or(p.min);
            v.clamp(p.min, p.max).ln()
        })
        .collect();

    let mut evals = 0usize;
    let mut cancelled = false;
    let mut best_error = f64::INFINITY;
    // Optimise the parameters at `subset` (indices into `params`) with the others fixed at
    // `x_full`; writes the result back into `x_full`.
    let mut run = |subset: &[usize], x_full: &mut Vec<f64>, s: &OptimizeSettings, budget: usize| {
        let base = x_full.clone();
        let mut objective = |x: &[f64]| -> Option<f64> {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                return None;
            }
            evals += 1;
            let mut full = base.clone();
            for (k, &i) in subset.iter().enumerate() {
                full[i] = x[k];
            }
            let c = apply(circuit, params, &to_values(&full));
            let e = evaluate(&c, target, s).map_or(f64::INFINITY, |sc| sc.error);
            if e < best_error {
                best_error = e;
            }
            if evals.is_multiple_of(200) {
                progress(Progress { evals, best_error });
            }
            Some(e)
        };
        let x0: Vec<f64> = subset.iter().map(|&i| base[i]).collect();
        let x = nelder_mead_with_restarts(&mut objective, x0, budget);
        for (k, &i) in subset.iter().enumerate() {
            x_full[i] = x[k];
        }
    };

    let mut x_best = x0;
    let mut paths: Vec<usize> = params.iter().map(|p| p.path).collect();
    paths.dedup();
    let all: Vec<usize> = (0..params.len()).collect();
    if paths.len() > 1 {
        // Stage 1: each path alone towards its own target (the sum is ignored). Small
        // problems that Nelder–Mead solves well; together they are a good start for stage 2.
        let solo = OptimizeSettings {
            sum_weight: 0.0,
            ..settings.clone()
        };
        let budget = settings.max_evals / (2 * paths.len());
        for &path in &paths {
            let subset: Vec<usize> = all
                .iter()
                .copied()
                .filter(|&i| params[i].path == path)
                .collect();
            run(&subset, &mut x_best, &solo, budget);
        }
        // Stage 2: everything together, including the summed response.
        run(&all, &mut x_best, settings, settings.max_evals / 2);
    } else if !params.is_empty() {
        run(&all, &mut x_best, settings, settings.max_evals);
    }
    let final_circuit = apply(circuit, params, &to_values(&x_best));
    let score = evaluate(&final_circuit, target, settings)?;
    Ok(OptimizeResult {
        circuit: final_circuit,
        score,
        evals,
        cancelled,
    })
}

/// Snap parts to purchasable values one element at a time (in path order), re-optimising the
/// still-unsnapped parameters after each snap so they absorb the snapping error.
/// `snap` maps an element to its purchasable version (e.g. `CatalogRules::snap_element`).
/// Elements without parameters (locked parts) are left exactly as they are. On cancel, the
/// remaining elements are still snapped, just not re-optimised.
pub fn snap_and_reoptimise(
    circuit: &Circuit,
    params: &[Param],
    snap: &dyn Fn(&Element) -> Element,
    target: &Target,
    settings: &OptimizeSettings,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<OptimizeResult, XoverError> {
    validate(circuit, params)?;
    let mut order: Vec<(usize, usize)> = Vec::new();
    for p in params {
        if !order.contains(&(p.path, p.element)) {
            order.push((p.path, p.element));
        }
    }
    let round = OptimizeSettings {
        max_evals: (settings.max_evals / 4).max(2_000),
        ..settings.clone()
    };
    let mut c = circuit.clone();
    let mut evals = 0;
    let mut cancelled = false;
    for k in 0..order.len() {
        let (pi, ei) = order[k];
        c.paths[pi].elements[ei] = snap(&c.paths[pi].elements[ei]);
        if cancelled {
            continue;
        }
        let rest: Vec<Param> = params
            .iter()
            .filter(|q| order[k + 1..].contains(&(q.path, q.element)))
            .copied()
            .collect();
        if rest.is_empty() {
            continue;
        }
        let r = optimize(&c, &rest, target, &round, cancel, progress)?;
        evals += r.evals;
        cancelled |= r.cancelled;
        c = r.circuit;
    }
    let score = evaluate(&c, target, settings)?;
    Ok(OptimizeResult {
        circuit: c,
        score,
        evals,
        cancelled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_and_with_value_round_trip() {
        let e = Element::LPad {
            rs_ohm: 1.0,
            rp_ohm: 2.0,
        };
        assert_eq!(e.value(Field::Rp), Some(2.0));
        assert_eq!(e.value(Field::L), None);
        assert_eq!(
            e.with_value(Field::Rs, 3.0),
            Some(Element::LPad {
                rs_ohm: 3.0,
                rp_ohm: 2.0
            })
        );
        let z = Element::Zobel {
            r_ohm: 6.8,
            c_farad: 1e-5,
        };
        assert_eq!(z.value(Field::C), Some(1e-5));
    }
}
