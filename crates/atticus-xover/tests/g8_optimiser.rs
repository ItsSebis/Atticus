//! GOAL.md G8 optimiser acceptance: for a known textbook target the optimiser converges to
//! within 0.5 dB of the target in under 5 s.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use std::f64::consts::PI;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use atticus_dsp::log_grid;
use atticus_xover::{
    Circuit, DriverModel, Element, Field, OptimizeSettings, Param, Path, PathTarget, Slope, Target,
    optimize,
};

const R: f64 = 8.0;
const FC: f64 = 2000.0;

/// LR4 ladder values for 8 Ω at 2 kHz (normalised g = 1.88562, 1.59099, 0.94281, 0.35355;
/// see g7_analytic.rs for the derivation).
fn lr4_values() -> [f64; 4] {
    [1.885_618, 1.590_990, 0.942_809, 0.353_553]
}

fn perturbed_two_way(factors: [f64; 8]) -> Circuit {
    let w0 = 2.0 * PI * FC;
    let g = lr4_values();
    let lp = vec![
        Element::SeriesL {
            l_henry: g[0] * R / w0 * factors[0],
            dcr_ohm: 0.0,
        },
        Element::ShuntC {
            c_farad: g[1] / (R * w0) * factors[1],
        },
        Element::SeriesL {
            l_henry: g[2] * R / w0 * factors[2],
            dcr_ohm: 0.0,
        },
        Element::ShuntC {
            c_farad: g[3] / (R * w0) * factors[3],
        },
    ];
    let hp = vec![
        Element::SeriesC {
            c_farad: 1.0 / (g[0] * R * w0) * factors[4],
        },
        Element::ShuntL {
            l_henry: R / (g[1] * w0) * factors[5],
            dcr_ohm: 0.0,
        },
        Element::SeriesC {
            c_farad: 1.0 / (g[2] * R * w0) * factors[6],
        },
        Element::ShuntL {
            l_henry: R / (g[3] * w0) * factors[7],
            dcr_ohm: 0.0,
        },
    ];
    let freqs = log_grid(20.0, 20_000.0, 24);
    Circuit::new(
        freqs.clone(),
        vec![
            Path::new("woofer", lp, DriverModel::resistor(&freqs, R)),
            Path::new("tweeter", hp, DriverModel::resistor(&freqs, R)),
        ],
    )
    .unwrap()
}

fn all_free(c: &Circuit) -> Vec<Param> {
    let mut params = Vec::new();
    for (p, path) in c.paths.iter().enumerate() {
        for (e, el) in path.elements.iter().enumerate() {
            let field = match el {
                Element::SeriesL { .. } | Element::ShuntL { .. } => Field::L,
                _ => Field::C,
            };
            let v = el.value(field).unwrap();
            params.push(Param::new(p, e, field, v / 10.0, v * 10.0));
        }
    }
    params
}

fn target() -> Target {
    Target {
        level_db: 0.0,
        tilt_db_per_decade: 0.0,
        paths: vec![
            PathTarget {
                highpass: None,
                lowpass: Some((Slope::Lr4, FC)),
            },
            PathTarget {
                highpass: Some((Slope::Lr4, FC)),
                lowpass: None,
            },
        ],
    }
}

#[test]
fn converges_to_lr4_from_perturbed_start_within_0_5_db_in_under_5_s() {
    let start = perturbed_two_way([1.4, 0.7, 1.3, 0.8, 0.75, 1.35, 0.8, 1.25]);
    let settings = OptimizeSettings::new(200.0, 10_000.0);
    let before = atticus_xover::evaluate(&start, &target(), &settings).unwrap();
    assert!(
        before.max_deviation_db > 2.0,
        "start is too easy: {}",
        before.max_deviation_db
    );

    let t = Instant::now();
    let cancel = AtomicBool::new(false);
    let result = optimize(
        &start,
        &all_free(&start),
        &target(),
        &settings,
        &cancel,
        &mut |_| {},
    )
    .unwrap();
    let elapsed = t.elapsed();

    assert!(!result.cancelled);
    assert!(
        result.score.max_deviation_db < 0.5,
        "max deviation {} dB",
        result.score.max_deviation_db
    );
    assert!(elapsed.as_secs_f64() < 5.0, "took {elapsed:?}");
}

#[test]
fn locked_parameters_stay_put_and_bounds_hold() {
    let start = perturbed_two_way([1.2, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
    let mut params = all_free(&start);
    // Only the first woofer coil is free, bounded to ±5 % of its start value.
    let l0 = start.paths[0].elements[0].value(Field::L).unwrap();
    params.truncate(1);
    params[0].min = l0 * 0.95;
    params[0].max = l0 * 1.05;
    let settings = OptimizeSettings::new(200.0, 10_000.0);
    let cancel = AtomicBool::new(false);
    let r = optimize(&start, &params, &target(), &settings, &cancel, &mut |_| {}).unwrap();
    let l = r.circuit.paths[0].elements[0].value(Field::L).unwrap();
    assert!(l >= l0 * 0.95 - 1e-15 && l <= l0 * 1.05 + 1e-15);
    // It wants to go down to the LR4 value (l0 / 1.2), so it ends at the lower bound.
    assert!(
        (l - l0 * 0.95).abs() / l0 < 1e-3,
        "{l} vs bound {}",
        l0 * 0.95
    );
    for (a, b) in r.circuit.paths[1]
        .elements
        .iter()
        .zip(&start.paths[1].elements)
    {
        assert_eq!(a, b);
    }
}

#[test]
fn coil_dcr_follows_inductance_when_wire_is_set() {
    let start = perturbed_two_way([1.4, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
    let mut params = all_free(&start);
    params.truncate(1);
    params[0].wire_mm = Some(1.0);
    let settings = OptimizeSettings::new(200.0, 10_000.0);
    let cancel = AtomicBool::new(false);
    let r = optimize(&start, &params, &target(), &settings, &cancel, &mut |_| {}).unwrap();
    let Element::SeriesL { l_henry, dcr_ohm } = r.circuit.paths[0].elements[0] else {
        panic!("element changed type")
    };
    assert!((dcr_ohm - atticus_xover::air_coil_dcr_ohm(l_henry, 1.0)).abs() < 1e-12);
}

#[test]
fn cancel_stops_early() {
    let start = perturbed_two_way([1.4, 0.7, 1.3, 0.8, 0.75, 1.35, 0.8, 1.25]);
    let cancel = AtomicBool::new(true);
    let r = optimize(
        &start,
        &all_free(&start),
        &target(),
        &OptimizeSettings::new(200.0, 10_000.0),
        &cancel,
        &mut |_| {},
    )
    .unwrap();
    assert!(r.cancelled);
}

#[test]
fn minimum_impedance_constraint_is_respected() {
    // L-pad with Rs locked at 1 Ω and Rp free. A −6 dB target needs Rp‖8 = Rs = 1 Ω, i.e.
    // |Z| = 2 Ω. With Zmin = 6 Ω the target cannot be met; the result must respect Zmin
    // (within 0.1 Ω: the limit is a steep penalty, not a hard wall).
    let freqs = log_grid(20.0, 20_000.0, 24);
    let c = Circuit::new(
        freqs.clone(),
        vec![Path::new(
            "d",
            vec![Element::LPad {
                rs_ohm: 1.0,
                rp_ohm: 100.0,
            }],
            DriverModel::resistor(&freqs, 8.0),
        )],
    )
    .unwrap();
    let t = Target {
        level_db: -6.0,
        tilt_db_per_decade: 0.0,
        paths: vec![PathTarget {
            highpass: None,
            lowpass: None,
        }],
    };
    let params = vec![Param::new(0, 0, Field::Rp, 0.5, 100.0)];
    let cancel = AtomicBool::new(false);

    let mut free = OptimizeSettings::new(100.0, 10_000.0);
    free.min_impedance_ohm = 0.0;
    let r = optimize(&c, &params, &t, &free, &cancel, &mut |_| {}).unwrap();
    assert!(
        r.score.min_impedance_ohm < 2.1,
        "unconstrained: {}",
        r.score.min_impedance_ohm
    );

    let mut limited = OptimizeSettings::new(100.0, 10_000.0);
    limited.min_impedance_ohm = 6.0;
    let r = optimize(&c, &params, &t, &limited, &cancel, &mut |_| {}).unwrap();
    assert!(
        r.score.min_impedance_ohm >= 5.9,
        "{}",
        r.score.min_impedance_ohm
    );
}
