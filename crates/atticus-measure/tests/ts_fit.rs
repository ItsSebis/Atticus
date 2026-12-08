//! PLAN.md Phase 4 tests without hardware: T/S parameters from synthetic impedance curves
//! with known values must come back within 1 %, and within 3 % with noise added.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use atticus_dsp::{Complex64, log_grid};
use atticus_measure::{InductanceModel, TsParams, added_mass_dual, added_mass_single, fit_ts};

/// Visaton W 200 S datasheet values (SPEAKER.md §4).
fn w200s() -> TsParams {
    TsParams {
        re_ohm: 6.0,
        le_henry: 2.2e-3,
        l2_henry: 0.0,
        r2_ohm: 0.0,
        fs_hz: 30.0,
        qms: 3.59,
        qes: 0.36,
    }
}

fn curve(p: &TsParams) -> (Vec<f64>, Vec<Complex64>) {
    let f = log_grid(10.0, 20_000.0, 48);
    let z = f.iter().map(|&x| p.impedance(x)).collect();
    (f, z)
}

fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs()
}

#[test]
fn recovers_simple_le_model_within_1_percent() {
    let truth = w200s();
    let (f, z) = curve(&truth);
    let fit = fit_ts(&f, &z, InductanceModel::Le).unwrap();
    let p = fit.params;
    for (name, got, want) in [
        ("Re", p.re_ohm, truth.re_ohm),
        ("Fs", p.fs_hz, truth.fs_hz),
        ("Qms", p.qms, truth.qms),
        ("Qes", p.qes, truth.qes),
        ("Qts", p.qts(), truth.qts()),
        ("Le", p.le_henry, truth.le_henry),
    ] {
        assert!(rel(got, want) < 0.01, "{name}: {got} vs {want}");
    }
}

#[test]
fn recovers_semi_inductance_model() {
    // A more realistic voice coil: Le with an L2‖R2 section (eddy-current losses).
    let truth = TsParams {
        le_henry: 0.6e-3,
        l2_henry: 2.0e-3,
        r2_ohm: 12.0,
        ..w200s()
    };
    let (f, z) = curve(&truth);
    let fit = fit_ts(&f, &z, InductanceModel::LeL2R2).unwrap();
    let p = fit.params;
    for (name, got, want) in [
        ("Re", p.re_ohm, truth.re_ohm),
        ("Fs", p.fs_hz, truth.fs_hz),
        ("Qms", p.qms, truth.qms),
        ("Qes", p.qes, truth.qes),
    ] {
        assert!(rel(got, want) < 0.01, "{name}: {got} vs {want}");
    }
    // The fitted curve itself matches to well under 0.1 dB everywhere.
    assert!(fit.rms_error_db < 0.05, "rms {} dB", fit.rms_error_db);
}

#[test]
fn with_one_percent_noise_stays_within_3_percent() {
    let truth = w200s();
    let (f, mut z) = curve(&truth);
    // Deterministic pseudo-random noise: ±1 % magnitude, ±0.5° phase.
    let mut seed: u64 = 0x5eed;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    };
    for v in &mut z {
        *v *= Complex64::from_polar(1.0 + 0.01 * rnd(), (0.5 * rnd()).to_radians());
    }
    let p = fit_ts(&f, &z, InductanceModel::Le).unwrap().params;
    for (name, got, want) in [
        ("Re", p.re_ohm, truth.re_ohm),
        ("Fs", p.fs_hz, truth.fs_hz),
        ("Qms", p.qms, truth.qms),
        ("Qes", p.qes, truth.qes),
        ("Qts", p.qts(), truth.qts()),
    ] {
        assert!(rel(got, want) < 0.03, "{name}: {got} vs {want}");
    }
}

#[test]
fn rejects_curves_without_a_resonance() {
    let f = log_grid(10.0, 20_000.0, 24);
    let z = vec![Complex64::new(8.0, 0.0); f.len()];
    assert!(fit_ts(&f, &z, InductanceModel::Le).is_err());
}

#[test]
fn added_mass_gives_mms_and_vas() {
    // W 200 S: Mms 26 g, Sd 214 cm², Fs 30 Hz → Cms = 1/((2π·30)²·0.026),
    // Vas = ρ c² Sd² Cms with ρ = 1.18 kg/m³, c = 343 m/s.
    let (fs, mms, sd): (f64, f64, f64) = (30.0, 0.026, 214e-4);
    let mass = 0.020; // 20 g added
    let fs_added = fs * (mms / (mms + mass)).sqrt();
    let r = added_mass_single(fs, fs_added, mass, sd).unwrap();
    assert!(rel(r.mms_kg, mms) < 1e-9);
    let cms = 1.0 / ((2.0 * std::f64::consts::PI * fs).powi(2) * mms);
    assert!(rel(r.cms_m_per_n, cms) < 1e-9);
    let vas = 1.18 * 343.0f64.powi(2) * sd * sd * cms;
    assert!(rel(r.vas_m3, vas) < 1e-9);
    // The datasheet's 70 L is the same driver: ≈ 70 L within datasheet rounding.
    assert!(
        (r.vas_m3 * 1000.0 - 70.0).abs() < 7.0,
        "{} L",
        r.vas_m3 * 1000.0
    );

    // Dual added mass: two masses, regression through 1/ω² = Cms·(Mms + M).
    let f_of = |m: f64| fs * (mms / (mms + m)).sqrt();
    let d = added_mass_dual(fs, [(0.010, f_of(0.010)), (0.025, f_of(0.025))], sd).unwrap();
    assert!(rel(d.mms_kg, mms) < 1e-9 && rel(d.cms_m_per_n, cms) < 1e-9);
    assert!(
        added_mass_single(30.0, 31.0, 0.01, sd).is_err(),
        "added mass must lower Fs"
    );
}

#[test]
fn dayton_nd25fa4_real_impedance_agrees_with_dats() {
    // Real free-air curve from Dayton's data package; DATS's own export of the same curve
    // (testdata/vendor/dayton/TEXT/ND25FA-4_dats.txt) reports Fs 1497 Hz, Re 2.965 Ω, Qms 2.256,
    // Qes 3.357, Qts 1.349. The peak is only 1.67 × Re, so the Q values are poorly
    // conditioned (they move ±10 % with the fitting band); Fs and Re are solid.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/vendor/dayton/ZMA/ND25FA-4.zma");
    let zma = atticus_io::Zma::read(&path).unwrap();
    let z: Vec<Complex64> = zma
        .impedance_ohm()
        .iter()
        .zip(zma.phase_deg().unwrap())
        .map(|(m, p)| Complex64::from_polar(*m, p.to_radians()))
        .collect();
    let fit = fit_ts(zma.freq_hz(), &z, InductanceModel::LeL2R2).unwrap();
    let p = fit.params;
    assert!(rel(p.fs_hz, 1497.0) < 0.01, "Fs {}", p.fs_hz);
    assert!(rel(p.re_ohm, 2.965) < 0.01, "Re {}", p.re_ohm);
    assert!(rel(p.qes, 3.357) < 0.03, "Qes {}", p.qes);
    assert!(rel(p.qts(), 1.349) < 0.05, "Qts {}", p.qts());
    assert!(fit.rms_error_db < 0.2, "rms {}", fit.rms_error_db);
}
