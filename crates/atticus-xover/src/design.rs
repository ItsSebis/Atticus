//! A saved crossover design (`designs/*.json` in the project folder, GOAL.md G10) and its
//! parts list.

use std::fmt::Write as _;
use std::path::{Path as FsPath, PathBuf};

use atticus_io::{DriverRole, Frd, Zma};
use serde::{Deserialize, Serialize};

use crate::circuit::{Circuit, Path};
use crate::driver::DriverModel;
use crate::element::Element;
use crate::error::XoverError;
use crate::target::Target;

/// One part in a path, with design-time metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub element: Element,
    /// Locked parts are not touched by the optimiser.
    #[serde(default)]
    pub locked: bool,
    /// Coil wire diameter (mm) for inductors, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wire_mm: Option<f64>,
}

/// One driver path of a design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignPath {
    pub name: String,
    pub role: DriverRole,
    /// Driver data, relative to the project folder.
    pub frd: PathBuf,
    pub zma: PathBuf,
    /// Voltage the FRD was measured at.
    pub ref_voltage: f64,
    #[serde(default)]
    pub inverted: bool,
    #[serde(default)]
    pub delay_s: f64,
    #[serde(default)]
    pub parts: Vec<Part>,
}

/// A crossover design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub format_version: u32,
    pub name: String,
    pub paths: Vec<DesignPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
}

impl Design {
    pub const FORMAT_VERSION: u32 = 1;

    pub fn to_json(&self) -> Result<String, XoverError> {
        serde_json::to_string_pretty(self).map_err(|e| XoverError::File(e.to_string()))
    }

    pub fn from_json(text: &str) -> Result<Self, XoverError> {
        let d: Design = serde_json::from_str(text).map_err(|e| XoverError::File(e.to_string()))?;
        if d.format_version != Self::FORMAT_VERSION {
            return Err(XoverError::File(format!(
                "design format_version {} is not supported",
                d.format_version
            )));
        }
        for p in &d.paths {
            for part in &p.parts {
                part.element.validate()?;
            }
        }
        Ok(d)
    }

    /// Build a circuit on `freqs`, reading each path's FRD/ZMA relative to `project_dir`.
    pub fn to_circuit(&self, project_dir: &FsPath, freqs: &[f64]) -> Result<Circuit, XoverError> {
        let paths = self
            .paths
            .iter()
            .map(|p| {
                let file_err = |e: atticus_io::Error| XoverError::File(e.to_string());
                let frd = Frd::read(&project_dir.join(&p.frd)).map_err(file_err)?;
                let zma = Zma::read(&project_dir.join(&p.zma)).map_err(file_err)?;
                let driver = DriverModel::from_measurements(freqs, &frd, &zma, p.ref_voltage)?;
                let mut path = Path::new(
                    p.name.clone(),
                    p.parts.iter().map(|x| x.element).collect(),
                    driver,
                );
                path.inverted = p.inverted;
                path.delay_s = p.delay_s;
                Ok(path)
            })
            .collect::<Result<Vec<_>, XoverError>>()?;
        Circuit::new(freqs.to_vec(), paths)
    }

    /// Parts list rows, numbered R1…, L1…, C1… in path order.
    pub fn bom(&self) -> Vec<BomRow> {
        let mut counters = [0usize; 3]; // R, L, C
        let mut rows = Vec::new();
        for p in &self.paths {
            for part in &p.parts {
                for (kind, value, note) in components(&part.element) {
                    let idx = match kind {
                        Kind::R => 0,
                        Kind::L => 1,
                        Kind::C => 2,
                    };
                    counters[idx] += 1;
                    let mut note = note.to_string();
                    if kind == Kind::L {
                        if let Some(dcr) = coil_dcr(&part.element) {
                            note = join(&note, &format!("DCR {}", format_value(dcr, "Ω")));
                        }
                        if let Some(w) = part.wire_mm {
                            note = join(&note, &format!("{w} mm wire"));
                        }
                    }
                    rows.push(BomRow {
                        path: p.name.clone(),
                        designator: format!("{}{}", kind.letter(), counters[idx]),
                        value: kind.format(value),
                        note,
                    });
                }
            }
        }
        rows
    }

    /// Parts list as CSV (`path,designator,value,note`).
    pub fn bom_csv(&self) -> String {
        let mut s = String::from("path,designator,value,note\n");
        for r in self.bom() {
            let _ = writeln!(
                s,
                "{},{},{},{}",
                csv_field(&r.path),
                csv_field(&r.designator),
                csv_field(&r.value),
                csv_field(&r.note)
            );
        }
        s
    }

    /// Parts list as a Markdown table.
    pub fn bom_markdown(&self) -> String {
        let mut s = format!(
            "# Parts list: {}\n\n| Path | Part | Value | Note |\n|---|---|---|---|\n",
            self.name
        );
        for r in self.bom() {
            let _ = writeln!(
                s,
                "| {} | {} | {} | {} |",
                r.path, r.designator, r.value, r.note
            );
        }
        s
    }
}

/// One line of the parts list.
#[derive(Debug, Clone, PartialEq)]
pub struct BomRow {
    pub path: String,
    pub designator: String,
    pub value: String,
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    R,
    L,
    C,
}

impl Kind {
    fn letter(self) -> char {
        match self {
            Kind::R => 'R',
            Kind::L => 'L',
            Kind::C => 'C',
        }
    }

    /// UI units: Ω, mH, µF.
    fn format(self, si: f64) -> String {
        match self {
            Kind::R => format_value(si, "Ω"),
            Kind::L => format_value(si * 1e3, "mH"),
            Kind::C => format_value(si * 1e6, "µF"),
        }
    }
}

/// Up to 3 significant digits, no trailing zeros: 4.7 µF, 0.82 mH, 10 Ω, 0.268 Ω.
fn format_value(v: f64, unit: &str) -> String {
    if v == 0.0 || !v.is_finite() {
        return format!("{v} {unit}");
    }
    let decimals = (2 - v.abs().log10().floor() as i32).max(0) as usize;
    let s = format!("{v:.decimals$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    };
    format!("{s} {unit}")
}

fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{a}, {b}")
    }
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn coil_dcr(e: &Element) -> Option<f64> {
    match *e {
        Element::SeriesL { dcr_ohm, .. }
        | Element::ShuntL { dcr_ohm, .. }
        | Element::SeriesNotch { dcr_ohm, .. }
        | Element::ShuntNotch { dcr_ohm, .. } => Some(dcr_ohm),
        _ => None,
    }
}

/// Physical components of an element: (kind, SI value, role note).
fn components(e: &Element) -> Vec<(Kind, f64, &'static str)> {
    match *e {
        Element::SeriesR { r_ohm } => vec![(Kind::R, r_ohm, "series")],
        Element::ShuntR { r_ohm } => vec![(Kind::R, r_ohm, "shunt")],
        Element::SeriesL { l_henry, .. } => vec![(Kind::L, l_henry, "series")],
        Element::ShuntL { l_henry, .. } => vec![(Kind::L, l_henry, "shunt")],
        Element::SeriesC { c_farad } => vec![(Kind::C, c_farad, "series")],
        Element::ShuntC { c_farad } => vec![(Kind::C, c_farad, "shunt")],
        Element::LPad { rs_ohm, rp_ohm } => {
            vec![
                (Kind::R, rs_ohm, "L-pad series"),
                (Kind::R, rp_ohm, "L-pad shunt"),
            ]
        }
        Element::Zobel { r_ohm, c_farad } => {
            vec![(Kind::R, r_ohm, "Zobel"), (Kind::C, c_farad, "Zobel")]
        }
        Element::SeriesNotch {
            r_ohm,
            l_henry,
            c_farad,
            ..
        } => vec![
            (Kind::R, r_ohm, "series notch"),
            (Kind::L, l_henry, "series notch"),
            (Kind::C, c_farad, "series notch"),
        ],
        Element::ShuntNotch {
            r_ohm,
            l_henry,
            c_farad,
            ..
        } => vec![
            (Kind::R, r_ohm, "shunt notch"),
            (Kind::L, l_henry, "shunt notch"),
            (Kind::C, c_farad, "shunt notch"),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Design {
        Design {
            format_version: 1,
            name: "S-92 test".into(),
            paths: vec![
                DesignPath {
                    name: "woofer".into(),
                    role: DriverRole::Woofer,
                    frd: "cabinets/left/measurements/woofer.frd".into(),
                    zma: "cabinets/left/measurements/woofer.zma".into(),
                    ref_voltage: 2.83,
                    inverted: false,
                    delay_s: 0.0,
                    parts: vec![
                        Part {
                            element: Element::SeriesL {
                                l_henry: 2.7e-3,
                                dcr_ohm: 0.6,
                            },
                            locked: false,
                            wire_mm: Some(1.0),
                        },
                        Part {
                            element: Element::Zobel {
                                r_ohm: 6.8,
                                c_farad: 15e-6,
                            },
                            locked: true,
                            wire_mm: None,
                        },
                    ],
                },
                DesignPath {
                    name: "tweeter".into(),
                    role: DriverRole::Tweeter,
                    frd: "t.frd".into(),
                    zma: "t.zma".into(),
                    ref_voltage: 2.83,
                    inverted: true,
                    delay_s: 0.0,
                    parts: vec![
                        Part {
                            element: Element::SeriesC { c_farad: 4.7e-6 },
                            locked: false,
                            wire_mm: None,
                        },
                        Part {
                            element: Element::LPad {
                                rs_ohm: 3.3,
                                rp_ohm: 0.82,
                            },
                            locked: false,
                            wire_mm: None,
                        },
                    ],
                },
            ],
            target: None,
        }
    }

    #[test]
    fn json_round_trip() {
        let d = sample();
        let text = d.to_json().unwrap();
        assert!(text.contains("\"type\": \"series_l\""));
        assert_eq!(Design::from_json(&text).unwrap(), d);
    }

    #[test]
    fn json_rejects_bad_values_and_versions() {
        let mut d = sample();
        d.paths[0].parts[0].element = Element::SeriesL {
            l_henry: -1.0,
            dcr_ohm: 0.0,
        };
        assert!(Design::from_json(&d.to_json().unwrap()).is_err());
        let mut d = sample();
        d.format_version = 7;
        assert!(Design::from_json(&d.to_json().unwrap()).is_err());
    }

    #[test]
    fn bom_markdown() {
        let expected = "\
# Parts list: S-92 test

| Path | Part | Value | Note |
|---|---|---|---|
| woofer | L1 | 2.7 mH | series, DCR 0.6 Ω, 1 mm wire |
| woofer | R1 | 6.8 Ω | Zobel |
| woofer | C1 | 15 µF | Zobel |
| tweeter | C2 | 4.7 µF | series |
| tweeter | R2 | 3.3 Ω | L-pad series |
| tweeter | R3 | 0.82 Ω | L-pad shunt |
";
        assert_eq!(sample().bom_markdown(), expected);
    }

    #[test]
    fn bom_csv_quotes_fields_with_commas() {
        let csv = sample().bom_csv();
        assert!(csv.starts_with("path,designator,value,note\n"));
        assert!(csv.contains("woofer,L1,2.7 mH,\"series, DCR 0.6 Ω, 1 mm wire\"\n"));
    }

    #[test]
    fn value_formatting() {
        assert_eq!(format_value(4.7, "µF"), "4.7 µF");
        assert_eq!(format_value(10.0, "Ω"), "10 Ω");
        assert_eq!(format_value(0.268_4, "Ω"), "0.268 Ω");
        assert_eq!(format_value(150.0, "µF"), "150 µF");
    }
}
