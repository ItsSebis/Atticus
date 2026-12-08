//! GOAL.md G7 analytic acceptance tests: textbook Butterworth and Linkwitz–Riley filters, 1st
//! to 4th order, into resistive loads must match their transfer functions within 0.01 dB.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use std::f64::consts::{PI, SQRT_2};

use atticus_dsp::{Complex64, log_grid};
use atticus_xover::{Circuit, DriverModel, Element, Path};

const R: f64 = 8.0;
const F0: f64 = 1000.0;
const W0: f64 = 2.0 * PI * F0;

/// Denominator coefficients a1..an of the normalised low-pass prototype
/// 1 / (1 + a1 s + a2 s² + … + an sⁿ).
fn prototype(name: &str) -> Vec<f64> {
    match name {
        "BW1" => vec![1.0],
        "BW2" => vec![SQRT_2, 1.0],
        "LR2" => vec![2.0, 1.0],
        "BW3" => vec![2.0, 2.0, 1.0],
        "BW4" => vec![
            2.613_125_929_752_753,
            3.414_213_562_373_095,
            2.613_125_929_752_753,
            1.0,
        ],
        "LR4" => vec![2.0 * SQRT_2, 4.0, 2.0 * SQRT_2, 1.0],
        _ => unreachable!(),
    }
}

/// Normalised element values g1.. (series, shunt, series, shunt) of a voltage-driven ladder
/// into 1 Ω with the given denominator. From expanding the ladder by hand:
///   n=4: Vin = 1 + s(L1+L3) + s²(C4(L1+L3) + L1C2) + s³L1C2L3 + s⁴L1C2L3C4.
fn ladder_values(a: &[f64]) -> Vec<f64> {
    match a.len() {
        1 => vec![a[0]],
        2 => vec![a[0], a[1] / a[0]],
        3 => {
            let l3 = a[2] / a[1];
            let l1 = a[0] - l3;
            vec![l1, a[1] / l1, l3]
        }
        4 => {
            let c4 = a[3] / a[2];
            let l1c2 = a[1] - c4 * a[0];
            let l3 = a[2] / l1c2;
            let l1 = a[0] - l3;
            vec![l1, l1c2 / l1, l3, c4]
        }
        _ => unreachable!(),
    }
}

/// Denormalised low-pass ladder: series L = g·R/ω0, shunt C = g/(R·ω0).
fn lowpass(name: &str) -> Vec<Element> {
    ladder_values(&prototype(name))
        .iter()
        .enumerate()
        .map(|(i, &g)| {
            if i % 2 == 0 {
                Element::SeriesL {
                    l_henry: g * R / W0,
                    dcr_ohm: 0.0,
                }
            } else {
                Element::ShuntC {
                    c_farad: g / (R * W0),
                }
            }
        })
        .collect()
}

/// Denormalised high-pass ladder (LP → HP transform): series C = 1/(g·R·ω0), shunt L = R/(g·ω0).
fn highpass(name: &str) -> Vec<Element> {
    ladder_values(&prototype(name))
        .iter()
        .enumerate()
        .map(|(i, &g)| {
            if i % 2 == 0 {
                Element::SeriesC {
                    c_farad: 1.0 / (g * R * W0),
                }
            } else {
                Element::ShuntL {
                    l_henry: R / (g * W0),
                    dcr_ohm: 0.0,
                }
            }
        })
        .collect()
}

fn analytic(name: &str, f: f64, highpass: bool) -> Complex64 {
    let s = Complex64::new(0.0, f / F0);
    let s = if highpass { 1.0 / s } else { s };
    let mut den = Complex64::new(1.0, 0.0);
    let mut sk = Complex64::new(1.0, 0.0);
    for a in prototype(name) {
        sk *= s;
        den += a * sk;
    }
    1.0 / den
}

fn grid() -> Vec<f64> {
    log_grid(20.0, 20_000.0, 48)
}

fn single(elements: Vec<Element>) -> Circuit {
    let freqs = grid();
    Circuit::new(
        freqs.clone(),
        vec![Path::new(
            "test",
            elements,
            DriverModel::resistor(&freqs, R),
        )],
    )
    .unwrap()
}

fn db(z: Complex64) -> f64 {
    20.0 * z.norm().log10()
}

#[test]
fn butterworth_and_lr_lowpass_and_highpass_match_analytic_within_0_01_db() {
    for name in ["BW1", "BW2", "LR2", "BW3", "BW4", "LR4"] {
        for hp in [false, true] {
            let elements = if hp { highpass(name) } else { lowpass(name) };
            let result = single(elements).simulate(2.83).unwrap();
            for (i, &f) in result.freqs.iter().enumerate() {
                let got = result.paths[0].voltage_transfer[i];
                let want = analytic(name, f, hp);
                // Only compare where the response is above −60 dB: the 0.01 dB criterion is
                // about the passband and transition band, not numerical noise deep in the stopband.
                if db(want) > -60.0 {
                    assert!(
                        (db(got) - db(want)).abs() < 0.01,
                        "{name} hp={hp} {f} Hz: {} vs {}",
                        db(got),
                        db(want)
                    );
                    let dphi = (got / want).arg().to_degrees().abs();
                    assert!(dphi < 0.01, "{name} hp={hp} {f} Hz phase off {dphi}°");
                }
            }
        }
    }
}

fn two_way(name: &str, invert_hp: bool) -> Circuit {
    let freqs = grid();
    let mut tw = Path::new("tweeter", highpass(name), DriverModel::resistor(&freqs, R));
    tw.inverted = invert_hp;
    Circuit::new(
        freqs.clone(),
        vec![
            Path::new("woofer", lowpass(name), DriverModel::resistor(&freqs, R)),
            tw,
        ],
    )
    .unwrap()
}

#[test]
fn lr4_sums_flat_and_lr2_sums_flat_with_inverted_tweeter() {
    for (name, invert) in [("LR4", false), ("LR2", true)] {
        let r = two_way(name, invert).simulate(2.83).unwrap();
        for (i, f) in r.freqs.iter().enumerate() {
            assert!(
                db(r.sum[i]).abs() < 0.01,
                "{name} sum at {f} Hz: {}",
                db(r.sum[i])
            );
        }
    }
    // LR2 without inversion has a deep notch at the crossover frequency.
    let r = two_way("LR2", false).simulate(2.83).unwrap();
    let i = r.freqs.iter().position(|&f| f == 1000.0).unwrap();
    assert!(db(r.sum[i]) < -60.0);
}

#[test]
fn first_order_complementary_crossover_has_constant_input_impedance() {
    let r = two_way("BW1", false).simulate(2.83).unwrap();
    for z in &r.system_impedance {
        assert!((z.norm() - R).abs() < 1e-9, "|Z| = {}", z.norm());
        assert!(z.arg().abs() < 1e-9);
    }
}

#[test]
fn power_is_conserved() {
    // Lossy parts everywhere: DCR, L-pad, Zobel. Input power must equal what the components
    // and the drivers dissipate.
    let freqs = grid();
    let mut elements = lowpass("BW2");
    elements[0] = Element::SeriesL {
        l_henry: SQRT_2 * R / W0,
        dcr_ohm: 0.4,
    };
    elements.push(Element::LPad {
        rs_ohm: 2.2,
        rp_ohm: 10.0,
    });
    elements.push(Element::Zobel {
        r_ohm: 8.2,
        c_farad: 10e-6,
    });
    let c = Circuit::new(
        freqs.clone(),
        vec![
            Path::new("woofer", elements, DriverModel::resistor(&freqs, R)),
            Path::new(
                "tweeter",
                highpass("BW3"),
                DriverModel::resistor(&freqs, 6.0),
            ),
        ],
    )
    .unwrap();
    let v = 2.83;
    let r = c.simulate(v).unwrap();
    for i in 0..r.freqs.len() {
        let p_in = (Complex64::new(v, 0.0) * (v / r.system_impedance[i]).conj()).re;
        let p_parts: f64 = r
            .paths
            .iter()
            .map(|p| p.element_power_w.iter().map(|e| e[i]).sum::<f64>() + p.driver_power_w[i])
            .sum();
        assert!(
            (p_in - p_parts).abs() < 1e-9 * p_in.max(1e-12),
            "{} Hz: in {p_in} W, parts {p_parts} W",
            r.freqs[i]
        );
    }
}

#[test]
fn polarity_and_delay() {
    let freqs = grid();
    let base = Path::new("d", vec![], DriverModel::resistor(&freqs, R));
    let mut inv = base.clone();
    inv.inverted = true;
    let mut late = base.clone();
    late.delay_s = 0.1e-3;
    let r = Circuit::new(freqs.clone(), vec![base, inv, late])
        .unwrap()
        .simulate(2.83)
        .unwrap();
    for (i, &f) in r.freqs.iter().enumerate() {
        let a = r.paths[0].acoustic[i];
        assert!((r.paths[1].acoustic[i] + a).norm() < 1e-12);
        let expected = a * Complex64::from_polar(1.0, -2.0 * PI * f * 0.1e-3);
        assert!((r.paths[2].acoustic[i] - expected).norm() < 1e-12);
    }
}

#[test]
fn acoustic_output_scales_with_input_voltage_relative_to_reference() {
    // Driver with a flat 90 dB response measured at 2.83 V, no crossover: at 2.83 V → 90 dB,
    // at 5.66 V → 96.02 dB.
    let freqs = grid();
    let drv = DriverModel::new(
        freqs.clone(),
        vec![Complex64::new(R, 0.0); freqs.len()],
        vec![Complex64::new(10f64.powf(90.0 / 20.0), 0.0); freqs.len()],
        2.83,
    )
    .unwrap();
    let c = Circuit::new(freqs, vec![Path::new("d", vec![], drv)]).unwrap();
    let r1 = c.simulate(2.83).unwrap();
    let r2 = c.simulate(5.66).unwrap();
    assert!((db(r1.sum[0]) - 90.0).abs() < 1e-9);
    assert!((db(r2.sum[0]) - (90.0 + 20.0 * 2f64.log10())).abs() < 1e-9);
}
