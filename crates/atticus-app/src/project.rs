//! Saving and opening a project folder (GOAL.md G10, ADR 001):
//!
//! ```text
//! project.toml
//! cabinets/{left,right}/measurements/   captured IRs (WAV + timing data), gated FRDs,
//!                                       impedance ZMAs, the merged woofer FRD
//! designs/crossover.json                the crossover, with its driver data in designs/data/
//! ```

use std::path::{Path, PathBuf};

use atticus_dsp::ImpulseResponse;
use atticus_io::{
    CabinetSide, CaptureMeta, DriverEntry, DriverRole, Frd, MeasurementEntry, Project, Wav, Zma,
};
use atticus_measure::TimedCapture;
use atticus_xover::Design;

use crate::crossover::CrossoverState;
use crate::drivers::{DriverCapture, DriversState, ROLES};
use crate::impedance::ImpedanceState;

const IMPEDANCE_NOTE: &str = "impedance, free air";
const MERGED_NOTE: &str = "merged near/far-field woofer";

fn side_dir(c: CabinetSide) -> &'static str {
    match c {
        CabinetSide::Left => "left",
        CabinetSide::Right => "right",
    }
}

fn role_file(r: DriverRole) -> &'static str {
    match r {
        DriverRole::Woofer => "woofer",
        DriverRole::Midrange => "midrange",
        DriverRole::Tweeter => "tweeter",
    }
}

fn model(r: DriverRole) -> &'static str {
    match r {
        DriverRole::Woofer => "Visaton W 200 S 8 Ω",
        DriverRole::Midrange => "Kenwood S-92 original midrange",
        DriverRole::Tweeter => "Dayton Audio ND25FA-4",
    }
}

/// What gets saved.
pub struct Snapshot<'a> {
    pub drivers: &'a DriversState,
    pub impedance: &'a ImpedanceState,
    pub merged_woofer: Option<&'a Frd>,
    pub crossover: &'a CrossoverState,
}

/// What was read back.
#[derive(Debug)]
pub struct Loaded {
    pub name: String,
    pub captures: Vec<DriverCapture>,
    pub impedance: Vec<(usize, PathBuf, Zma)>,
    pub merged_woofer: Option<Frd>,
    pub crossover: Option<CrossoverState>,
    /// Things that could not be read (reported, not fatal).
    pub problems: Vec<String>,
}

fn io_err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Write everything into `dir` (created if needed). Existing files of the same names are
/// replaced; other files are left alone.
pub fn save(dir: &Path, name: &str, s: &Snapshot) -> Result<(), String> {
    let mut project = Project::new(name);
    project.drivers = ROLES
        .iter()
        .map(|&role| DriverEntry {
            role,
            model: model(role).into(),
        })
        .collect();
    project.save(dir).map_err(io_err)?; // creates the folder layout

    let mut add = |side: CabinetSide, entry: MeasurementEntry| {
        if let Some(c) = project.cabinet_mut(side) {
            c.measurements.retain(|m| m.file != entry.file);
            c.measurements.push(entry);
        }
    };

    for c in &s.drivers.captures {
        let rel = PathBuf::from("cabinets")
            .join(side_dir(c.cabinet))
            .join("measurements");
        let base = role_file(c.role);
        let ir = &c.timed.ir;
        let wav =
            Wav::new(ir.sample_rate_hz.round() as u32, vec![ir.samples.clone()]).map_err(io_err)?;
        wav.write(&dir.join(&rel).join(format!("{base}-ir.wav")))
            .map_err(io_err)?;
        add(
            c.cabinet,
            MeasurementEntry {
                file: rel.join(format!("{base}-ir.wav")),
                driver: Some(c.role),
                note: "impulse response, t0 = timing reference".into(),
                capture: Some(CaptureMeta {
                    t0_index: ir.t0_index,
                    sample_rate_hz: ir.sample_rate_hz,
                    f1_hz: c.f1_hz,
                    f2_hz: c.f2_hz,
                    drift_ppm: c.timed.drift_ppm,
                    reference_arrival_s: c.timed.reference_arrival_s,
                }),
            },
        );
        if let Ok(frd) = s.drivers.frd(c) {
            frd.write(&dir.join(&rel).join(format!("{base}.frd")))
                .map_err(io_err)?;
            add(
                c.cabinet,
                MeasurementEntry {
                    file: rel.join(format!("{base}.frd")),
                    driver: Some(c.role),
                    note: "gated response".into(),
                    capture: None,
                },
            );
        }
    }

    // Impedance belongs to the driver, not to a cabinet; it is filed under the left cabinet.
    let left = PathBuf::from("cabinets/left/measurements");
    for (i, d) in s.impedance.drivers.iter().enumerate() {
        if let Some(d) = d {
            let file = left.join(format!("{}.zma", role_file(ROLES[i])));
            d.zma.write(&dir.join(&file)).map_err(io_err)?;
            add(
                CabinetSide::Left,
                MeasurementEntry {
                    file,
                    driver: Some(ROLES[i]),
                    note: IMPEDANCE_NOTE.into(),
                    capture: None,
                },
            );
        }
    }
    if let Some(frd) = s.merged_woofer {
        let file = left.join("woofer-merged.frd");
        frd.write(&dir.join(&file)).map_err(io_err)?;
        add(
            CabinetSide::Left,
            MeasurementEntry {
                file,
                driver: Some(DriverRole::Woofer),
                note: MERGED_NOTE.into(),
                capture: None,
            },
        );
    }

    // Crossover: copy every driver's data into designs/data so the folder is self-contained.
    let designs = dir.join("designs");
    std::fs::create_dir_all(designs.join("data")).map_err(io_err)?;
    let mut design: Design = s.crossover.to_design(name, &designs);
    for (dp, p) in design.paths.iter_mut().zip(&s.crossover.paths) {
        let base = role_file(p.role);
        if let Some((_, frd)) = &p.frd {
            frd.write(&designs.join(format!("data/{base}.frd")))
                .map_err(io_err)?;
            dp.frd = PathBuf::from(format!("data/{base}.frd"));
        }
        if let Some((_, zma)) = &p.zma {
            zma.write(&designs.join(format!("data/{base}.zma")))
                .map_err(io_err)?;
            dp.zma = PathBuf::from(format!("data/{base}.zma"));
        }
    }
    std::fs::write(
        designs.join("crossover.json"),
        design.to_json().map_err(io_err)?,
    )
    .map_err(io_err)?;

    project.save(dir).map_err(io_err)
}

/// Read a project folder written by `save`.
pub fn load(dir: &Path) -> Result<Loaded, String> {
    let project = Project::load(dir).map_err(io_err)?;
    let mut out = Loaded {
        name: project.name.clone(),
        captures: Vec::new(),
        impedance: Vec::new(),
        merged_woofer: None,
        crossover: None,
        problems: Vec::new(),
    };
    for cab in &project.cabinets {
        for m in &cab.measurements {
            let path = dir.join(&m.file);
            match (m.capture, m.driver) {
                (Some(meta), Some(role)) => match Wav::read(&path) {
                    Ok(w) => out.captures.push(DriverCapture {
                        role,
                        cabinet: cab.side,
                        f1_hz: meta.f1_hz,
                        f2_hz: meta.f2_hz,
                        timed: TimedCapture {
                            ir: ImpulseResponse {
                                samples: w.channels().first().cloned().unwrap_or_default(),
                                sample_rate_hz: meta.sample_rate_hz,
                                t0_index: meta.t0_index,
                            },
                            drift_ppm: meta.drift_ppm,
                            reference_arrival_s: meta.reference_arrival_s,
                        },
                    }),
                    Err(e) => out.problems.push(format!("{}: {e}", m.file.display())),
                },
                (None, Some(role)) if m.note == IMPEDANCE_NOTE => match Zma::read(&path) {
                    Ok(z) => {
                        let i = ROLES.iter().position(|r| *r == role).unwrap_or(0);
                        out.impedance.push((i, path, z));
                    }
                    Err(e) => out.problems.push(format!("{}: {e}", m.file.display())),
                },
                (None, Some(DriverRole::Woofer)) if m.note == MERGED_NOTE => match Frd::read(&path)
                {
                    Ok(f) => out.merged_woofer = Some(f),
                    Err(e) => out.problems.push(format!("{}: {e}", m.file.display())),
                },
                _ => {} // gated FRDs are derived from the IRs again
            }
        }
    }
    let design_file = dir.join("designs/crossover.json");
    if design_file.exists() {
        match std::fs::read_to_string(&design_file)
            .map_err(io_err)
            .and_then(|t| Design::from_json(&t).map_err(io_err))
        {
            Ok(d) => {
                let (state, problems) = CrossoverState::from_design(&d, &dir.join("designs"));
                out.problems.extend(problems);
                out.crossover = Some(state);
            }
            Err(e) => out.problems.push(format!("designs/crossover.json: {e}")),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atticus_audio::{MockDuplex, MockPath};

    use crate::capture::capture_driver;
    use crate::crossover::NEW_PARTS;

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut drivers = DriversState {
            sweep_s: 1.0,
            ..DriversState::default()
        };
        let engine = MockDuplex {
            paths: vec![
                MockPath {
                    delay_s: 2.9e-3,
                    gain: 1.0,
                },
                MockPath {
                    delay_s: 3.1e-3,
                    gain: 1.0,
                },
            ],
            latency_s: 0.02,
            drift_ppm: 4.0,
        };
        for role in [DriverRole::Woofer, DriverRole::Tweeter] {
            let t = capture_driver(&engine, &drivers.plan(role).unwrap(), "o", "i").unwrap();
            drivers.store(role, t);
        }
        let mut impedance = ImpedanceState {
            selected: 2,
            ..ImpedanceState::default()
        };
        let zpath = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../testdata/vendor/dayton/ZMA/ND25FA-4.zma");
        impedance.load(zpath.clone(), Zma::read(&zpath).unwrap());
        let mut crossover = CrossoverState::default();
        crossover.add_part(0, NEW_PARTS[0].1);
        let woofer_frd = drivers.frd(&drivers.captures[0]).unwrap();
        crossover.paths[0].frd =
            Some((PathBuf::from("measured woofer (left)"), woofer_frd.clone()));
        crossover.paths[0].zma = Some((zpath.clone(), Zma::read(&zpath).unwrap()));

        save(
            dir.path(),
            "S-92",
            &Snapshot {
                drivers: &drivers,
                impedance: &impedance,
                merged_woofer: Some(&woofer_frd),
                crossover: &crossover,
            },
        )
        .unwrap();
        let l = load(dir.path()).unwrap();
        assert!(l.problems.is_empty(), "{:?}", l.problems);
        assert_eq!(l.name, "S-92");
        assert_eq!(l.captures.len(), 2);
        let a = &drivers.captures[0];
        let b = l
            .captures
            .iter()
            .find(|c| c.role == a.role && c.cabinet == a.cabinet)
            .unwrap();
        assert_eq!(b.timed.ir.t0_index, a.timed.ir.t0_index);
        assert_eq!(b.timed.drift_ppm, a.timed.drift_ppm);
        // WAV stores float32: the IR comes back to ~1e-7 relative.
        for (x, y) in a.timed.ir.samples.iter().zip(&b.timed.ir.samples) {
            assert!((x - y).abs() < 1e-6);
        }
        assert_eq!(l.impedance.len(), 1);
        assert_eq!(l.impedance[0].0, 2);
        assert!(l.merged_woofer.is_some());
        let x = l.crossover.unwrap();
        assert_eq!(x.paths[0].parts, crossover.paths[0].parts);
        // The in-memory "measured woofer" became a real file inside the project.
        let (p, frd) = x.paths[0].frd.as_ref().unwrap();
        assert!(p.starts_with(dir.path()), "{}", p.display());
        assert_eq!(frd.len(), woofer_frd.len());
    }
}
