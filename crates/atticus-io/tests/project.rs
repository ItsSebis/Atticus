//! Project folder tests (layout from docs/decisions/001-one-project-two-cabinets.md).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use std::path::PathBuf;

use atticus_io::{
    CabinetSide, DriverEntry, DriverRole, Error, MeasurementEntry, MeasurementKind, Project,
};

fn sample() -> Project {
    let mut p = Project::new("Kenwood S-92");
    p.drivers.push(DriverEntry {
        role: DriverRole::Woofer,
        model: "Visaton W 200 S 8 Ω".into(),
    });
    p.drivers.push(DriverEntry {
        role: DriverRole::Tweeter,
        model: "Dayton Audio ND25FA-4".into(),
    });
    p.cabinet_mut(CabinetSide::Left)
        .unwrap()
        .measurements
        .push(MeasurementEntry {
            file: PathBuf::from("cabinets/left/measurements/woofer-far.frd"),
            driver: Some(DriverRole::Woofer),
            note: "1 m, tweeter axis".into(),
            capture: Some(atticus_io::CaptureMeta {
                t0_index: 240,
                sample_rate_hz: 48_000.0,
                f1_hz: 10.0,
                f2_hz: 20_000.0,
                drift_ppm: 3.5,
                reference_arrival_s: 0.031,
            }),
        });
    p
}

#[test]
fn new_project_has_left_and_right_cabinets() {
    let p = Project::new("x");
    assert_eq!(p.format_version, Project::FORMAT_VERSION);
    let sides: Vec<_> = p.cabinets.iter().map(|c| c.side).collect();
    assert_eq!(sides, vec![CabinetSide::Left, CabinetSide::Right]);
}

#[test]
fn save_creates_folder_layout_and_load_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let p = sample();
    p.save(dir.path()).unwrap();
    for sub in [
        "project.toml",
        "cabinets/left/measurements",
        "cabinets/right/measurements",
        "designs",
    ] {
        assert!(dir.path().join(sub).exists(), "missing {sub}");
    }
    assert_eq!(Project::load(dir.path()).unwrap(), p);
}

#[test]
fn project_toml_is_human_readable() {
    let text = sample().to_toml().unwrap();
    assert!(text.contains("format_version = 1"));
    assert!(text.contains("role = \"woofer\""));
    assert!(text.contains("side = \"left\""));
}

#[test]
fn measurement_kind_comes_from_extension() {
    let m = |f: &str| MeasurementEntry {
        file: PathBuf::from(f),
        driver: None,
        note: String::new(),
        capture: None,
    };
    assert_eq!(m("a/b.frd").kind(), Some(MeasurementKind::Frd));
    assert_eq!(m("a/b.ZMA").kind(), Some(MeasurementKind::Zma));
    assert_eq!(m("a/b.wav").kind(), Some(MeasurementKind::Wav));
    assert_eq!(m("a/b.txt").kind(), None);
}

fn load_text(text: &str) -> Result<Project, Error> {
    Project::from_toml(text)
}

#[test]
fn rejects_future_format_version() {
    let text = "format_version = 99\nname = \"x\"\n";
    assert!(matches!(load_text(text), Err(Error::Project(_))));
}

#[test]
fn rejects_measurement_paths_outside_the_project() {
    for bad in ["../evil.frd", "/abs/path.frd", "cabinets/../../x.frd"] {
        let mut p = Project::new("x");
        p.cabinets[0].measurements.push(MeasurementEntry {
            file: PathBuf::from(bad),
            driver: None,
            note: String::new(),
            capture: None,
        });
        let text = p.to_toml().unwrap();
        assert!(matches!(load_text(&text), Err(Error::Project(_))), "{bad}");
    }
}

#[test]
fn rejects_unknown_measurement_extension() {
    let mut p = Project::new("x");
    p.cabinets[0].measurements.push(MeasurementEntry {
        file: PathBuf::from("cabinets/left/measurements/x.txt"),
        driver: None,
        note: String::new(),
        capture: None,
    });
    let text = p.to_toml().unwrap();
    assert!(matches!(load_text(&text), Err(Error::Project(_))));
}

#[test]
fn rejects_duplicate_cabinet_sides() {
    let text = "format_version = 1\nname = \"x\"\n[[cabinets]]\nside = \"left\"\n[[cabinets]]\nside = \"left\"\n";
    assert!(matches!(load_text(text), Err(Error::Project(_))));
}

#[test]
fn rejects_unknown_keys_to_catch_typos() {
    let text = "format_version = 1\nname = \"x\"\nnmae = \"typo\"\n";
    assert!(matches!(load_text(text), Err(Error::Toml(_))));
}
