//! PLAN.md Phase 6 / GOAL.md G6 without hardware: near-field scaling, baffle step and the
//! near/far-field merge on synthetic data with a known answer.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use std::f64::consts::PI;

use atticus_dsp::{Complex64, FreqResponse, log_grid};
use atticus_measure::{
    MergeSettings, baffle_step, baffle_step_f3_hz, merge_near_far, nearfield_to_farfield_db,
    piston_radius_m,
};

const WIDTH_M: f64 = 0.271; // S-92 baffle width (SPEAKER.md §2)
const DELAY_S: f64 = 2.9e-3; // ≈ 1 m flight time
const A_M: f64 = 0.0825; // W 200 S: Sd 214 cm² → a = √(Sd/π)
const R_FF_M: f64 = 1.0;

/// 2nd-order Butterworth high-pass at 40 Hz: a stand-in for the woofer in its box.
fn hp40(f: f64) -> Complex64 {
    let s = Complex64::new(0.0, f / 40.0);
    s * s / (s * s + std::f64::consts::SQRT_2 * s + 1.0)
}

/// What the woofer really does at 1 m: box roll-off × baffle step × flight delay, 85 dB.
fn truth(f: f64) -> Complex64 {
    10f64.powf(85.0 / 20.0)
        * hp40(f)
        * baffle_step(f, WIDTH_M)
        * Complex64::from_polar(1.0, -2.0 * PI * f * DELAY_S)
}

fn grid() -> Vec<f64> {
    log_grid(10.0, 20_000.0, 48)
}

/// Near-field: half-space, no baffle step, no delay, much louder (+20·log10(2r/a)).
fn nearfield(freqs: &[f64]) -> FreqResponse {
    let gain = 2.0 * R_FF_M / A_M;
    FreqResponse {
        freqs: freqs.to_vec(),
        values: freqs
            .iter()
            .map(|&f| 10f64.powf(85.0 / 20.0) * gain * hp40(f))
            .collect(),
    }
}

/// Gated far-field: correct above ~200 Hz, wrong below (a gate cannot resolve the lows).
fn gated_farfield(freqs: &[f64]) -> FreqResponse {
    FreqResponse {
        freqs: freqs.to_vec(),
        values: freqs
            .iter()
            .map(|&f| {
                let t = truth(f);
                if f < 200.0 {
                    // Gate artefact: level falls away and the phase wanders.
                    t * Complex64::from_polar((f / 200.0).powi(2), 0.7 * (200.0 - f) / 200.0)
                } else {
                    t
                }
            })
            .collect(),
    }
}

fn db(z: Complex64) -> f64 {
    20.0 * z.norm().log10()
}

#[test]
fn baffle_step_is_minus_6_db_low_0_db_high_and_minus_3_at_f3() {
    let f3 = baffle_step_f3_hz(WIDTH_M);
    // 115 / W (Hz, m): 424 Hz for the 271 mm S-92 baffle.
    assert!((f3 - 115.0 / 0.271).abs() < 1e-9);
    assert!((db(baffle_step(1.0, WIDTH_M)) + 6.0206).abs() < 0.01);
    assert!(db(baffle_step(100_000.0, WIDTH_M)).abs() < 0.01);
    assert!((db(baffle_step(f3, WIDTH_M)) + 3.0).abs() < 0.3);
}

#[test]
fn nearfield_scaling_follows_keele() {
    // p_far / p_near = a / (2r).
    assert!((nearfield_to_farfield_db(A_M, 1.0) - 20.0 * (A_M / 2.0).log10()).abs() < 1e-12);
    assert!((piston_radius_m(214e-4) - A_M).abs() < 1e-4);
}

#[test]
fn merge_reconstructs_the_true_response() {
    let f = grid();
    let settings = MergeSettings {
        merge_hz: 300.0,
        width_octaves: 0.5,
        piston_radius_m: A_M,
        farfield_distance_m: R_FF_M,
        baffle_width_m: Some(WIDTH_M),
    };
    let m = merge_near_far(&nearfield(&f), &gated_farfield(&f), &settings).unwrap();

    // Level offset found from the overlap band: the near-field needed no extra correction
    // beyond Keele scaling + baffle step.
    assert!(
        m.level_offset_db.abs() < 0.1,
        "offset {} dB",
        m.level_offset_db
    );
    // Flight delay carried over from the far-field into the low end.
    assert!((m.delay_s - DELAY_S).abs() < 5e-6, "delay {} s", m.delay_s);

    for (i, &fr) in m.response.freqs.iter().enumerate() {
        if !(20.0..=5000.0).contains(&fr) {
            continue;
        }
        let (got, want) = (m.response.values[i], truth(fr));
        assert!(
            (db(got) - db(want)).abs() < 0.3,
            "{fr:.0} Hz: {:.2} dB vs {:.2}",
            db(got),
            db(want)
        );
        let dphi = (got / want).arg().to_degrees().abs();
        assert!(dphi < 5.0, "{fr:.0} Hz: phase off {dphi:.2}°");
    }

    // G6: no step at the merge (adjacent points differ by less than 0.5 dB).
    for w in m.response.values.windows(2) {
        assert!((db(w[1]) - db(w[0])).abs() < 0.5);
    }
}

#[test]
fn merge_rejects_bad_settings() {
    let f = grid();
    let mut s = MergeSettings {
        merge_hz: 300.0,
        width_octaves: 0.5,
        piston_radius_m: A_M,
        farfield_distance_m: R_FF_M,
        baffle_width_m: None,
    };
    s.merge_hz = 5.0; // below the data
    assert!(merge_near_far(&nearfield(&f), &gated_farfield(&f), &s).is_err());
}
