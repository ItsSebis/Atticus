//! Developer tasks. Usage:
//!
//! ```sh
//! cargo xtask gen-testdata    # (re)write testdata/synthetic/
//! ```
//!
//! The synthetic files have analytic answers that the tests in `atticus-io` check. A test in
//! this crate fails if the files on disk differ from what the generator produces, so a golden
//! file can never drift silently.

use std::f64::consts::{PI, SQRT_2};
use std::path::{Path, PathBuf};

use atticus_io::{Frd, Zma};
use num_complex::Complex64;

/// Log grid anchored at 1 kHz, 48 points per octave, 10 Hz–24 kHz. 1 kHz is exactly on it.
fn grid() -> Vec<f64> {
    (-318..=220)
        .map(|k| 1000.0 * 2f64.powf(f64::from(k) / 48.0))
        .collect()
}

fn s_of(f_hz: f64) -> Complex64 {
    Complex64::new(0.0, 2.0 * PI * f_hz)
}

/// Lumped-parameter driver impedance: Re + jωLe in series with the motional parallel RLC.
fn driver_impedance(f_hz: f64, re: f64, le: f64, fs: f64, qms: f64, qes: f64) -> Complex64 {
    let ws = 2.0 * PI * fs;
    let cmes = qes / (ws * re);
    let lces = 1.0 / (ws * ws * cmes);
    let res = re * qms / qes;
    let s = s_of(f_hz);
    let y_mot = 1.0 / res + 1.0 / (s * lces) + s * cmes;
    re + s * le + 1.0 / y_mot
}

fn bw2(f_hz: f64, f0: f64, highpass: bool) -> Complex64 {
    let w0 = 2.0 * PI * f0;
    let s = s_of(f_hz);
    let den = s * s + SQRT_2 * w0 * s + w0 * w0;
    if highpass { s * s / den } else { w0 * w0 / den }
}

fn frd_from(h: impl Fn(f64) -> Complex64) -> Result<Frd, atticus_io::Error> {
    let f = grid();
    let v: Vec<Complex64> = f.iter().map(|&x| h(x)).collect();
    Frd::new(
        f,
        v.iter().map(|z| 20.0 * z.norm().log10()).collect(),
        Some(v.iter().map(|z| z.arg().to_degrees()).collect()),
    )
}

fn zma_from(z: impl Fn(f64) -> Complex64) -> Result<Zma, atticus_io::Error> {
    let f = grid();
    let v: Vec<Complex64> = f.iter().map(|&x| z(x)).collect();
    Zma::new(
        f,
        v.iter().map(|z| z.norm()).collect(),
        Some(v.iter().map(|z| z.arg().to_degrees()).collect()),
    )
}

/// All synthetic files: (file name, contents).
fn synthetic() -> Result<Vec<(&'static str, String)>, atticus_io::Error> {
    Ok(vec![
        (
            "resistor-8ohm.zma",
            zma_from(|_| Complex64::new(8.0, 0.0))?.to_text(),
        ),
        (
            // Visaton W 200 S datasheet T/S (SPEAKER.md §4): Re 6.0 Ω, Le 2.2 mH, Fs 30 Hz,
            // Qms 3.59, Qes 0.36.
            "woofer-model-w200s.zma",
            zma_from(|f| driver_impedance(f, 6.0, 2.2e-3, 30.0, 3.59, 0.36))?.to_text(),
        ),
        (
            // Flat 90 dB, 0° driver response for the VituixCAD comparison
            // (docs/vituixcad-golden.md).
            "flat-90db.frd",
            frd_from(|_| Complex64::new(10f64.powf(90.0 / 20.0), 0.0))?.to_text(),
        ),
        (
            "bw2-highpass-1k.frd",
            frd_from(|f| bw2(f, 1000.0, true))?.to_text(),
        ),
        (
            "bw2-lowpass-1k.frd",
            frd_from(|f| bw2(f, 1000.0, false))?.to_text(),
        ),
    ])
}

fn synthetic_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/synthetic")
}

fn gen_testdata() -> Result<(), Box<dyn std::error::Error>> {
    let dir = synthetic_dir();
    std::fs::create_dir_all(&dir)?;
    for (name, text) in synthetic()? {
        std::fs::write(dir.join(name), text)?;
        println!("wrote testdata/synthetic/{name}");
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("gen-testdata") => gen_testdata(),
        _ => {
            eprintln!("usage: cargo xtask gen-testdata");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers only, so the check ignores header text.
    fn numbers(text: &str) -> Vec<f64> {
        text.lines()
            .filter(|l| !l.starts_with('*'))
            .flat_map(|l| l.split_whitespace().map(|t| t.parse::<f64>().unwrap()))
            .collect()
    }

    #[test]
    fn synthetic_testdata_on_disk_is_up_to_date() {
        for (name, text) in synthetic().unwrap() {
            let on_disk = std::fs::read_to_string(synthetic_dir().join(name))
                .unwrap_or_else(|_| panic!("{name} missing: run `cargo xtask gen-testdata`"));
            let (a, b) = (numbers(&on_disk), numbers(&text));
            assert_eq!(a.len(), b.len(), "{name}: row count differs");
            for (x, y) in a.iter().zip(&b) {
                // Relative 1e-12: allows last-digit libm differences between machines,
                // catches any real change to a golden file.
                assert!(
                    (x - y).abs() <= 1e-12 * x.abs().max(y.abs()).max(1e-300),
                    "{name}: {x} vs {y}; regenerate only if the generator change is intended"
                );
            }
        }
    }

    #[test]
    fn grid_contains_1khz_exactly_and_spans_10hz_to_24khz() {
        let g = grid();
        assert!(g.contains(&1000.0));
        assert!(g[0] >= 10.0 && g[0] < 10.2);
        assert!(*g.last().unwrap() <= 24_000.0);
    }
}
