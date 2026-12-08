//! Parse every golden file in `testdata/` and check analytic answers.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use std::path::PathBuf;

use approx::assert_abs_diff_eq;
use atticus_io::{Frd, UmikCalibration, Zma};

fn path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata")
        .join(rel)
}

fn index_of(freqs: &[f64], f: f64) -> usize {
    freqs.iter().position(|&x| x == f).unwrap()
}

/// Files are written with shortest round-trip formatting, so analytic values survive to
/// within a few ULP; 1e-9 is far above that and far below any real error.
const FORMAT_TOL: f64 = 1e-9;

#[test]
fn resistor_is_8_ohm_and_0_degrees_everywhere() {
    let z = Zma::read(&path("synthetic/resistor-8ohm.zma")).unwrap();
    assert_eq!(z.len(), 539);
    for (&m, &p) in z.impedance_ohm().iter().zip(z.phase_deg().unwrap()) {
        assert_abs_diff_eq!(m, 8.0, epsilon = FORMAT_TOL);
        assert_abs_diff_eq!(p, 0.0, epsilon = FORMAT_TOL);
    }
}

#[test]
fn bw2_at_corner_is_minus_3db_and_plus_minus_90_degrees() {
    let expected_db = 20.0 * (1.0 / 2f64.sqrt()).log10(); // −3.0103 dB
    for (file, phase) in [
        ("synthetic/bw2-highpass-1k.frd", 90.0),
        ("synthetic/bw2-lowpass-1k.frd", -90.0),
    ] {
        let h = Frd::read(&path(file)).unwrap();
        let i = index_of(h.freq_hz(), 1000.0);
        assert_abs_diff_eq!(h.spl_db()[i], expected_db, epsilon = FORMAT_TOL);
        assert_abs_diff_eq!(h.phase_deg().unwrap()[i], phase, epsilon = FORMAT_TOL);
    }
}

#[test]
fn bw2_highpass_falls_12db_per_octave_far_below_corner() {
    let h = Frd::read(&path("synthetic/bw2-highpass-1k.frd")).unwrap();
    // 1000·2^(−240/48) = 31.25 Hz and 1000·2^(−288/48) = 15.625 Hz are on the grid.
    let a = h.spl_db()[index_of(h.freq_hz(), 31.25)];
    let b = h.spl_db()[index_of(h.freq_hz(), 15.625)];
    // Exact 2nd-order asymptote is 12.04 dB/oct; at 1/32 of fc the deviation is < 0.01 dB.
    assert_abs_diff_eq!(a - b, 40.0 * 2f64.log10(), epsilon = 0.01);
}

#[test]
fn woofer_model_peaks_at_fs_with_re_plus_res() {
    let z = Zma::read(&path("synthetic/woofer-model-w200s.zma")).unwrap();
    // Search below 200 Hz: above a few kHz, ωLe (2.2 mH) makes |Z| exceed the resonance peak.
    let (i, &peak) = z
        .impedance_ohm()
        .iter()
        .enumerate()
        .take_while(|(i, _)| z.freq_hz()[*i] < 200.0)
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap();
    let f_peak = z.freq_hz()[i];
    // Grid step is 2^(1/48) ≈ 1.45 %, so the peak sample lies within one step of Fs = 30 Hz.
    assert!(
        (f_peak / 30.0).log2().abs() <= 1.0 / 48.0,
        "peak at {f_peak} Hz"
    );
    // Re + Res = 6.0 + 6.0·3.59/0.36 = 65.83 Ω. Off-grid sampling (≤ 0.7 % from Fs) and
    // ωLe at 30 Hz change |Z| by < 1 %.
    let expected = 6.0 + 6.0 * 3.59 / 0.36;
    assert!((peak - expected).abs() / expected < 0.01, "peak {peak} Ω");
    // Phase crosses zero near resonance.
    assert!(z.phase_deg().unwrap()[i].abs() < 10.0);
    // At high frequency the voice-coil inductance dominates: inductive (positive) phase.
    assert!(*z.phase_deg().unwrap().last().unwrap() > 45.0);
}

#[test]
fn hand_made_fixtures_parse() {
    let rew = Frd::read(&path("fixtures/rew-style.frd")).unwrap();
    assert_eq!(rew.len(), 8);
    assert_eq!(rew.spl_db()[0], 71.235);

    let vcad = Zma::read(&path("fixtures/vituixcad-style.zma")).unwrap();
    assert_eq!(vcad.len(), 6);
    assert_eq!(vcad.impedance_ohm()[2], 65.10);

    let csv = Frd::read(&path("fixtures/csv-crlf.frd")).unwrap();
    assert_eq!(csv.phase_deg().unwrap(), &[-12.5, -40.25, -95.0]);

    let two = Frd::read(&path("fixtures/two-column.frd")).unwrap();
    assert_eq!(two.phase_deg(), None);
}

#[test]
fn umik_fixtures_parse() {
    for f in ["umik1/fixture-0deg.txt", "umik1/fixture-90deg.txt"] {
        let cal = UmikCalibration::read(&path(f)).unwrap();
        assert_eq!(cal.serial(), Some("7000000"));
        assert_eq!(cal.sens_factor_db(), -1.378);
        assert_eq!(cal.freq_hz()[0], 10.054);
    }
}

/// All files below `dir`, recursively. Missing folders yield nothing (vendor/ may not exist).
fn files_below(dir: PathBuf) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in entries {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(files_below(p));
        } else {
            out.push(p);
        }
    }
    out
}

#[test]
fn every_frd_and_zma_in_testdata_round_trips_losslessly() {
    let mut count = 0;
    for p in files_below(path("")) {
        match p
            .extension()
            .and_then(|x| x.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("frd") => {
                let a = Frd::read(&p).unwrap();
                assert_eq!(Frd::parse(&a.to_text()).unwrap(), a, "{}", p.display());
            }
            Some("zma") => {
                let a = Zma::read(&p).unwrap();
                assert_eq!(Zma::parse(&a.to_text()).unwrap(), a, "{}", p.display());
            }
            _ => continue,
        }
        count += 1;
    }
    assert!(count >= 8, "only {count} files found");
}

#[test]
fn dayton_nd25fa4_vendor_data_parses_and_matches_its_datasheet() {
    // Real manufacturer files (testdata/vendor/dayton/README), measured at 2.83 V / 1 m.
    for angle in [0, 15, 30, 45] {
        let frd = Frd::read(&path(&format!("vendor/dayton/FRD/ND25FA-4@{angle}.frd"))).unwrap();
        assert!(frd.phase_deg().is_some(), "{angle}° has phase");
        assert_eq!(frd.freq_hz()[0], 500.0);
    }
    let on_axis = Frd::read(&path("vendor/dayton/FRD/ND25FA-4@0.frd")).unwrap();
    let band: Vec<f64> = on_axis
        .freq_hz()
        .iter()
        .zip(on_axis.spl_db())
        .filter(|(f, _)| (2000.0..=20_000.0).contains(*f))
        .map(|(_, s)| *s)
        .collect();
    let mean = band.iter().sum::<f64>() / band.len() as f64;
    // Datasheet: 90 dB at 2.83 V / 1 m.
    assert!((89.0..92.0).contains(&mean), "mean SPL {mean}");

    let zma = Zma::read(&path("vendor/dayton/ZMA/ND25FA-4.zma")).unwrap();
    let (i, _) = zma
        .impedance_ohm()
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap();
    // Datasheet Fs is 1,350 Hz; this sample peaks at 1,490 Hz. Allow the usual spread.
    assert!((1200.0..1700.0).contains(&zma.freq_hz()[i]));
}
