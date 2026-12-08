//! GOAL.md G7: match VituixCAD for an identical network and identical FRD/ZMA within
//! 0.2 dB / 3°. The reference files come from the owner's VituixCAD run, following
//! docs/vituixcad-golden.md. Ignored until they exist in testdata/vituixcad/.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use std::path::PathBuf;

use atticus_dsp::Complex64;
use atticus_io::{Frd, Zma};
use atticus_xover::{Circuit, DriverModel, Element, Path};

fn testdata(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata")
        .join(rel)
}

/// The network from docs/vituixcad-golden.md: series 1.8 mH (0.40 Ω DCR), shunt 15 µF, into
/// the synthetic W 200 S impedance with a flat 90 dB / 0° response at 2.83 V.
fn circuit_on(freqs: &[f64]) -> Circuit {
    let frd = Frd::read(&testdata("synthetic/flat-90db.frd")).unwrap();
    let zma = Zma::read(&testdata("synthetic/woofer-model-w200s.zma")).unwrap();
    let driver = DriverModel::from_measurements(freqs, &frd, &zma, 2.83).unwrap();
    Circuit::new(
        freqs.to_vec(),
        vec![Path::new(
            "woofer",
            vec![
                Element::SeriesL {
                    l_henry: 1.8e-3,
                    dcr_ohm: 0.40,
                },
                Element::ShuntC { c_farad: 15e-6 },
            ],
            driver,
        )],
    )
    .unwrap()
}

fn phase_diff_deg(a: Complex64, b: Complex64) -> f64 {
    (a / b).arg().to_degrees().abs()
}

#[test]
#[ignore = "needs testdata/vituixcad/ exports from the owner (docs/vituixcad-golden.md)"]
fn matches_vituixcad_within_0_2_db_and_3_degrees() {
    let spl = Frd::read(&testdata("vituixcad/bw2-lp-spl.frd")).unwrap();
    let imp = Zma::read(&testdata("vituixcad/bw2-lp-impedance.zma")).unwrap();
    // Compare inside the synthetic data's range only (10.1 Hz–23.97 kHz).
    let freqs: Vec<f64> = spl
        .freq_hz()
        .iter()
        .copied()
        .filter(|f| (20.0..=20_000.0).contains(f))
        .collect();
    let r = circuit_on(&freqs).simulate(2.83).unwrap();

    let vcad = atticus_dsp::FreqResponse::from_db_deg(
        spl.freq_hz().to_vec(),
        spl.spl_db(),
        spl.phase_deg().expect("export SPL with phase"),
    )
    .interpolate(&freqs)
    .unwrap();
    for (i, f) in freqs.iter().enumerate() {
        let (ours, theirs) = (r.sum[i], vcad.values[i]);
        let ddb = 20.0 * (ours.norm() / theirs.norm()).log10();
        assert!(ddb.abs() < 0.2, "{f} Hz: SPL differs by {ddb:.3} dB");
        let dph = phase_diff_deg(ours, theirs);
        assert!(dph < 3.0, "{f} Hz: phase differs by {dph:.2}°");
    }

    let z_db: Vec<f64> = imp
        .impedance_ohm()
        .iter()
        .map(|z| 20.0 * z.log10())
        .collect();
    let vz = atticus_dsp::FreqResponse::from_db_deg(
        imp.freq_hz().to_vec(),
        &z_db,
        imp.phase_deg().expect("export impedance with phase"),
    );
    let fz: Vec<f64> = freqs
        .iter()
        .copied()
        .filter(|f| (imp.freq_hz()[0]..=*imp.freq_hz().last().unwrap()).contains(f))
        .collect();
    let vz = vz.interpolate(&fz).unwrap();
    let rz = circuit_on(&fz).simulate(2.83).unwrap();
    for (i, f) in fz.iter().enumerate() {
        let ddb = 20.0 * (rz.system_impedance[i].norm() / vz.values[i].norm()).log10();
        assert!(ddb.abs() < 0.2, "{f} Hz: |Z| differs by {ddb:.3} dB");
        let dph = phase_diff_deg(rz.system_impedance[i], vz.values[i]);
        assert!(dph < 3.0, "{f} Hz: impedance phase differs by {dph:.2}°");
    }
}
