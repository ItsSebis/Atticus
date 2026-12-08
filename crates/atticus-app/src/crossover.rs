//! State of the crossover step (UI.md §5 ④), kept free of UI code so it can be tested:
//! three driver paths, their parts, driver data, target settings and undo/redo.

use std::path::PathBuf;

use atticus_dsp::{Complex64, log_grid};
use atticus_io::{DriverRole, Frd, Zma};
use atticus_xover::{
    Circuit, Design, DesignPath, DriverModel, Element, Field, Param, Part, Path, PathTarget, Slope,
    Target, XoverError,
};

/// Nominal impedance of the stand-in driver used until real data is loaded.
const PLACEHOLDER_OHM: f64 = 8.0;

/// Simulation grid: 20 Hz–20 kHz, 48 points per octave (≈ 480 points).
pub fn sim_grid() -> Vec<f64> {
    log_grid(20.0, 20_000.0, 48)
}

/// One driver path in the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct PathState {
    pub role: DriverRole,
    pub frd: Option<(PathBuf, Frd)>,
    pub zma: Option<(PathBuf, Zma)>,
    /// Voltage the FRD was measured at.
    pub ref_voltage: f64,
    pub parts: Vec<Part>,
    pub inverted: bool,
    pub delay_s: f64,
}

impl PathState {
    fn new(role: DriverRole) -> Self {
        Self {
            role,
            frd: None,
            zma: None,
            ref_voltage: 2.83,
            parts: Vec::new(),
            inverted: false,
            delay_s: 0.0,
        }
    }

    pub fn title(&self) -> &'static str {
        role_title(self.role)
    }

    /// True while the path runs on the stand-in driver (no FRD + ZMA loaded).
    pub fn is_placeholder(&self) -> bool {
        self.frd.is_none() || self.zma.is_none()
    }
}

pub fn role_title(role: DriverRole) -> &'static str {
    match role {
        DriverRole::Woofer => "Woofer",
        DriverRole::Midrange => "Midrange",
        DriverRole::Tweeter => "Tweeter",
    }
}

/// What the optimiser aims for (SPEAKER.md §5: LR4 acoustic target).
#[derive(Debug, Clone, PartialEq)]
pub struct TargetSettings {
    pub fc_low_hz: f64,
    pub fc_high_hz: f64,
    pub slope: Slope,
    pub level_db: f64,
    /// Optimiser band.
    pub band_lo_hz: f64,
    pub band_hi_hz: f64,
    pub min_impedance_ohm: f64,
}

impl Default for TargetSettings {
    fn default() -> Self {
        Self {
            fc_low_hz: 500.0,
            fc_high_hz: 3500.0,
            slope: Slope::Lr4,
            level_db: 85.0,
            band_lo_hz: 80.0,
            band_hi_hz: 16_000.0,
            min_impedance_ohm: 3.2,
        }
    }
}

/// Element types offered in the "add part" menu, with sensible starting values.
pub const NEW_PARTS: [(&str, Element); 8] = [
    (
        "Series L",
        Element::SeriesL {
            l_henry: 1.0e-3,
            dcr_ohm: 0.5,
        },
    ),
    ("Series C", Element::SeriesC { c_farad: 10e-6 }),
    ("Series R", Element::SeriesR { r_ohm: 2.2 }),
    (
        "Shunt L",
        Element::ShuntL {
            l_henry: 1.0e-3,
            dcr_ohm: 0.5,
        },
    ),
    ("Shunt C", Element::ShuntC { c_farad: 10e-6 }),
    ("Shunt R", Element::ShuntR { r_ohm: 10.0 }),
    (
        "L-pad",
        Element::LPad {
            rs_ohm: 2.2,
            rp_ohm: 10.0,
        },
    ),
    (
        "Zobel",
        Element::Zobel {
            r_ohm: 6.8,
            c_farad: 10e-6,
        },
    ),
];

/// Short name of an element type for the editor.
pub fn element_name(e: &Element) -> &'static str {
    match e {
        Element::SeriesR { .. } => "Series R",
        Element::SeriesL { .. } => "Series L",
        Element::SeriesC { .. } => "Series C",
        Element::ShuntR { .. } => "Shunt R",
        Element::ShuntL { .. } => "Shunt L",
        Element::ShuntC { .. } => "Shunt C",
        Element::LPad { .. } => "L-pad",
        Element::Zobel { .. } => "Zobel",
        Element::SeriesNotch { .. } => "Series notch",
        Element::ShuntNotch { .. } => "Shunt notch",
    }
}

/// Editable values of an element: (field, label, display unit, factor SI → display).
pub fn editable_fields(e: &Element) -> Vec<(Field, &'static str, &'static str, f64)> {
    let l = (Field::L, "L", "mH", 1e3);
    let c = (Field::C, "C", "µF", 1e6);
    let r = (Field::R, "R", "Ω", 1.0);
    let dcr = (Field::Dcr, "DCR", "Ω", 1.0);
    match e {
        Element::SeriesR { .. } | Element::ShuntR { .. } => vec![r],
        Element::SeriesL { .. } | Element::ShuntL { .. } => vec![l, dcr],
        Element::SeriesC { .. } | Element::ShuntC { .. } => vec![c],
        Element::LPad { .. } => vec![(Field::Rs, "Rs", "Ω", 1.0), (Field::Rp, "Rp", "Ω", 1.0)],
        Element::Zobel { .. } => vec![r, c],
        Element::SeriesNotch { .. } | Element::ShuntNotch { .. } => vec![r, l, dcr, c],
    }
}

/// The values the optimiser may change for an element (never DCR).
fn optimisable_fields(e: &Element) -> Vec<Field> {
    editable_fields(e)
        .into_iter()
        .map(|(f, ..)| f)
        .filter(|f| *f != Field::Dcr)
        .collect()
}

/// The whole crossover editor state.
#[derive(Debug, Clone, PartialEq)]
pub struct CrossoverState {
    pub paths: Vec<PathState>,
    pub target: TargetSettings,
    grid: Vec<f64>,
    undo: Vec<Vec<Vec<Part>>>,
    redo: Vec<Vec<Vec<Part>>>,
}

impl Default for CrossoverState {
    fn default() -> Self {
        Self {
            paths: [
                DriverRole::Woofer,
                DriverRole::Midrange,
                DriverRole::Tweeter,
            ]
            .into_iter()
            .map(PathState::new)
            .collect(),
            target: TargetSettings::default(),
            grid: sim_grid(),
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }
}

impl CrossoverState {
    /// Build the circuit. Paths without data use a flat stand-in driver (8 Ω, target level).
    pub fn circuit(&self) -> Result<Circuit, XoverError> {
        let paths = self
            .paths
            .iter()
            .map(|p| {
                let driver = match (&p.frd, &p.zma) {
                    (Some((_, frd)), Some((_, zma))) => DriverModel::from_measurements_extended(
                        &self.grid,
                        frd,
                        zma,
                        p.ref_voltage,
                    )?,
                    _ => DriverModel::new(
                        self.grid.clone(),
                        vec![Complex64::new(PLACEHOLDER_OHM, 0.0); self.grid.len()],
                        vec![
                            Complex64::new(10f64.powf(self.target.level_db / 20.0), 0.0);
                            self.grid.len()
                        ],
                        2.83,
                    )?,
                };
                let mut path = Path::new(
                    p.title(),
                    p.parts.iter().map(|x| x.element).collect(),
                    driver,
                );
                path.inverted = p.inverted;
                path.delay_s = p.delay_s;
                Ok(path)
            })
            .collect::<Result<Vec<_>, XoverError>>()?;
        Circuit::new(self.grid.clone(), paths)
    }

    /// Target: low-pass woofer, band-pass midrange, high-pass tweeter.
    pub fn target(&self) -> Target {
        let t = &self.target;
        Target {
            level_db: t.level_db,
            tilt_db_per_decade: 0.0,
            paths: vec![
                PathTarget {
                    highpass: None,
                    lowpass: Some((t.slope, t.fc_low_hz)),
                },
                PathTarget {
                    highpass: Some((t.slope, t.fc_low_hz)),
                    lowpass: Some((t.slope, t.fc_high_hz)),
                },
                PathTarget {
                    highpass: Some((t.slope, t.fc_high_hz)),
                    lowpass: None,
                },
            ],
        }
    }

    /// Optimiser parameters: every value of every unlocked part, bounded to ×/÷ 10.
    pub fn params(&self) -> Vec<Param> {
        let mut out = Vec::new();
        for (pi, p) in self.paths.iter().enumerate() {
            for (ei, part) in p.parts.iter().enumerate().filter(|(_, x)| !x.locked) {
                for field in optimisable_fields(&part.element) {
                    if let Some(v) = part.element.value(field) {
                        let mut param = Param::new(pi, ei, field, v / 10.0, v * 10.0);
                        if field == Field::L {
                            param.wire_mm = part.wire_mm;
                        }
                        out.push(param);
                    }
                }
            }
        }
        out
    }

    fn snapshot(&self) -> Vec<Vec<Part>> {
        self.paths.iter().map(|p| p.parts.clone()).collect()
    }

    /// Record the current parts for undo. Call before every edit.
    pub fn checkpoint(&mut self) {
        self.undo.push(self.snapshot());
        self.redo.clear();
        const MAX_UNDO: usize = 200;
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
    }

    fn restore(&mut self, s: Vec<Vec<Part>>) {
        for (p, parts) in self.paths.iter_mut().zip(s) {
            p.parts = parts;
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.snapshot());
        self.restore(s);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else {
            return false;
        };
        self.undo.push(self.snapshot());
        self.restore(s);
        true
    }

    pub fn add_part(&mut self, path: usize, element: Element) {
        self.checkpoint();
        if let Some(p) = self.paths.get_mut(path) {
            p.parts.push(Part {
                element,
                locked: false,
                wire_mm: None,
            });
        }
    }

    pub fn remove_part(&mut self, path: usize, idx: usize) {
        if self.paths.get(path).is_some_and(|p| idx < p.parts.len()) {
            self.checkpoint();
            self.paths[path].parts.remove(idx);
        }
    }

    /// Move a part one place towards the amplifier (`up`) or the driver.
    pub fn move_part(&mut self, path: usize, idx: usize, up: bool) {
        let Some(len) = self.paths.get(path).map(|p| p.parts.len()) else {
            return;
        };
        let other = if up {
            idx.checked_sub(1)
        } else {
            Some(idx + 1).filter(|&j| j < len)
        };
        if let Some(j) = other.filter(|_| idx < len) {
            self.checkpoint();
            self.paths[path].parts.swap(idx, j);
        }
    }

    /// Set one value (SI). Values ≤ 0 or non-finite are refused (the part stays as it was).
    pub fn set_value(&mut self, path: usize, idx: usize, field: Field, si: f64) -> bool {
        let Some(part) = self.paths.get(path).and_then(|p| p.parts.get(idx)) else {
            return false;
        };
        let Some(e) = part.element.with_value(field, si) else {
            return false;
        };
        if e.validate().is_err() {
            return false;
        }
        self.checkpoint();
        self.paths[path].parts[idx].element = e;
        true
    }

    /// Textbook starting values for every path (one undo step), so the optimiser starts near
    /// a good solution. Low-pass sections (series L / shunt C) get ladder values for the
    /// path's upper crossover, high-pass sections (series C / shunt L) for its lower one,
    /// using the driver's |Z| at that frequency; an L-pad takes off the driver's excess level.
    pub fn seed_from_target(&mut self) -> Result<(), XoverError> {
        let circuit = self.circuit()?;
        let target = self.target();
        let t = self.target.clone();
        self.checkpoint();
        for (pi, path) in self.paths.iter_mut().enumerate() {
            let drv = &circuit.paths[pi].driver;
            let at = |f: f64| -> usize {
                drv.freqs
                    .partition_point(|&x| x < f)
                    .min(drv.freqs.len() - 1)
            };
            let (hp_fc, lp_fc) = match pi {
                0 => (None, Some(t.fc_low_hz)),
                1 => (Some(t.fc_low_hz), Some(t.fc_high_hz)),
                _ => (Some(t.fc_high_hz), None),
            };
            let is_lp = |e: &Element| matches!(e, Element::SeriesL { .. } | Element::ShuntC { .. });
            let is_hp = |e: &Element| matches!(e, Element::SeriesC { .. } | Element::ShuntL { .. });
            for (lowpass, fc) in [(true, lp_fc), (false, hp_fc)] {
                let Some(fc) = fc else { continue };
                let idx: Vec<usize> = path
                    .parts
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        if lowpass {
                            is_lp(&p.element)
                        } else {
                            is_hp(&p.element)
                        }
                    })
                    .map(|(i, _)| i)
                    .collect();
                let slope = if idx.len() == t.slope.order() {
                    Some(t.slope)
                } else {
                    Slope::butterworth(idx.len())
                };
                let Some(slope) = slope else { continue };
                let r = drv.impedance_ohm[at(fc)].norm();
                let w = 2.0 * std::f64::consts::PI * fc;
                for (&i, g) in idx.iter().zip(slope.ladder_values()) {
                    let e = &mut path.parts[i].element;
                    *e = match *e {
                        Element::SeriesL { dcr_ohm, .. } => Element::SeriesL {
                            l_henry: g * r / w,
                            dcr_ohm,
                        },
                        Element::ShuntC { .. } => Element::ShuntC {
                            c_farad: g / (r * w),
                        },
                        Element::SeriesC { .. } => Element::SeriesC {
                            c_farad: 1.0 / (g * r * w),
                        },
                        Element::ShuntL { dcr_ohm, .. } => Element::ShuntL {
                            l_henry: r / (g * w),
                            dcr_ohm,
                        },
                        other => other,
                    };
                }
            }
            // L-pad: attenuate the driver's passband level (where its target is within 3 dB)
            // down to the target level, keeping the load seen by the filter about the same.
            let pass: Vec<f64> = drv
                .freqs
                .iter()
                .enumerate()
                .filter(|(_, f)| {
                    (t.band_lo_hz..=t.band_hi_hz).contains(*f)
                        && 20.0 * target.path_response(pi, **f).norm().log10() > t.level_db - 3.0
                })
                .map(|(i, _)| 20.0 * drv.pressure[i].norm().log10())
                .collect();
            if pass.is_empty() {
                continue;
            }
            let excess_db = pass.iter().sum::<f64>() / pass.len() as f64 - t.level_db;
            let fc = hp_fc.or(lp_fc).unwrap_or(1000.0);
            let r = drv.impedance_ohm[at(fc * 2.0)].norm();
            for part in path.parts.iter_mut() {
                if let Element::LPad { .. } = part.element {
                    let k = 10f64.powf(-excess_db.max(0.5) / 20.0);
                    part.element = Element::LPad {
                        rs_ohm: r * (1.0 - k),
                        rp_ohm: r * k / (1.0 - k),
                    };
                }
            }
        }
        Ok(())
    }

    /// The design as saved to `designs/*.json`. Driver file paths are made relative to
    /// `design_dir` when they are inside it, otherwise kept absolute.
    pub fn to_design(&self, name: &str, design_dir: &std::path::Path) -> Design {
        let rel = |p: &PathBuf| {
            p.strip_prefix(design_dir)
                .map_or_else(|_| p.clone(), PathBuf::from)
        };
        Design {
            format_version: Design::FORMAT_VERSION,
            name: name.to_string(),
            paths: self
                .paths
                .iter()
                .map(|p| DesignPath {
                    name: p.title().to_lowercase(),
                    role: p.role,
                    frd: p.frd.as_ref().map(|(f, _)| rel(f)).unwrap_or_default(),
                    zma: p.zma.as_ref().map(|(f, _)| rel(f)).unwrap_or_default(),
                    ref_voltage: p.ref_voltage,
                    inverted: p.inverted,
                    delay_s: p.delay_s,
                    parts: p.parts.clone(),
                })
                .collect(),
            target: Some(self.target()),
        }
    }

    /// Rebuild the editor from a saved design. Driver files are read relative to
    /// `design_dir`; files that cannot be read are reported and that path falls back to the
    /// stand-in driver.
    pub fn from_design(d: &Design, design_dir: &std::path::Path) -> (Self, Vec<String>) {
        let mut s = Self::default();
        let mut problems = Vec::new();
        for dp in &d.paths {
            let Some(p) = s.paths.iter_mut().find(|p| p.role == dp.role) else {
                problems.push(format!("'{}' has no matching driver role", dp.name));
                continue;
            };
            p.parts = dp.parts.clone();
            p.inverted = dp.inverted;
            p.delay_s = dp.delay_s;
            p.ref_voltage = dp.ref_voltage;
            if !dp.frd.as_os_str().is_empty() {
                let f = design_dir.join(&dp.frd);
                match Frd::read(&f) {
                    Ok(x) => p.frd = Some((f, x)),
                    Err(e) => problems.push(e.to_string()),
                }
            }
            if !dp.zma.as_os_str().is_empty() {
                let f = design_dir.join(&dp.zma);
                match Zma::read(&f) {
                    Ok(x) => p.zma = Some((f, x)),
                    Err(e) => problems.push(e.to_string()),
                }
            }
        }
        if let Some(t) = &d.target {
            if let Some((slope, fc)) = t.paths.first().and_then(|p| p.lowpass) {
                s.target.slope = slope;
                s.target.fc_low_hz = fc;
            }
            if let Some((_, fc)) = t.paths.get(2).and_then(|p| p.highpass) {
                s.target.fc_high_hz = fc;
            }
            s.target.level_db = t.level_db;
        }
        (s, problems)
    }

    /// Copy element values from an optimised or snapped circuit back into the parts
    /// (one undo step).
    pub fn apply_circuit(&mut self, c: &Circuit) {
        self.checkpoint();
        for (p, cp) in self.paths.iter_mut().zip(&c.paths) {
            for (part, e) in p.parts.iter_mut().zip(&cp.elements) {
                part.element = *e;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_three_placeholder_paths_and_simulates() {
        let s = CrossoverState::default();
        assert_eq!(s.paths.len(), 3);
        assert!(s.paths.iter().all(PathState::is_placeholder));
        let r = s.circuit().unwrap().simulate(2.83).unwrap();
        // Three flat stand-ins at the target level sum to level + 20·log10(3).
        let sum_db = 20.0 * r.sum[0].norm().log10();
        assert!((sum_db - (85.0 + 20.0 * 3f64.log10())).abs() < 1e-9);
        // Three 8 Ω in parallel.
        assert!((r.system_impedance[0].norm() - 8.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn edits_and_undo_redo() {
        let mut s = CrossoverState::default();
        s.add_part(0, NEW_PARTS[0].1);
        s.add_part(0, NEW_PARTS[4].1);
        assert_eq!(s.paths[0].parts.len(), 2);
        assert!(s.set_value(0, 0, Field::L, 2.2e-3));
        assert!(!s.set_value(0, 0, Field::L, -1.0), "negative refused");
        assert!(!s.set_value(0, 1, Field::L, 1.0), "shunt C has no L");
        s.move_part(0, 1, true);
        assert_eq!(element_name(&s.paths[0].parts[0].element), "Shunt C");
        assert!(s.undo());
        assert_eq!(element_name(&s.paths[0].parts[0].element), "Series L");
        assert_eq!(s.paths[0].parts[0].element.value(Field::L), Some(2.2e-3));
        assert!(s.undo());
        assert_eq!(s.paths[0].parts[0].element.value(Field::L), Some(1.0e-3));
        assert!(s.redo());
        assert_eq!(s.paths[0].parts[0].element.value(Field::L), Some(2.2e-3));
        s.remove_part(0, 0);
        assert_eq!(s.paths[0].parts.len(), 1);
    }

    #[test]
    fn params_skip_locked_parts_and_dcr_and_carry_wire() {
        let mut s = CrossoverState::default();
        s.add_part(0, NEW_PARTS[0].1); // series L
        s.add_part(0, NEW_PARTS[7].1); // Zobel R + C
        s.paths[0].parts[0].wire_mm = Some(1.0);
        let p = s.params();
        assert_eq!(
            p.iter().map(|x| x.field).collect::<Vec<_>>(),
            vec![Field::L, Field::R, Field::C]
        );
        assert_eq!(p[0].wire_mm, Some(1.0));
        s.paths[0].parts[1].locked = true;
        assert_eq!(s.params().len(), 1);
    }

    #[test]
    fn target_is_lowpass_bandpass_highpass() {
        let t = CrossoverState::default().target();
        assert!(t.paths[0].highpass.is_none() && t.paths[0].lowpass.is_some());
        assert!(t.paths[1].highpass.is_some() && t.paths[1].lowpass.is_some());
        assert!(t.paths[2].highpass.is_some() && t.paths[2].lowpass.is_none());
    }

    #[test]
    fn seeding_gives_textbook_lr4_values_on_resistive_stand_ins() {
        let mut s = CrossoverState::default();
        for e in [
            NEW_PARTS[0].1,
            NEW_PARTS[4].1,
            NEW_PARTS[0].1,
            NEW_PARTS[4].1,
        ] {
            s.add_part(0, e);
        }
        // Lossless coils, so the result is the pure textbook filter.
        for i in [0, 2] {
            assert!(s.set_value(0, i, Field::Dcr, 0.0));
        }
        s.seed_from_target().unwrap();
        let w = 2.0 * std::f64::consts::PI * 500.0;
        let g = Slope::Lr4.ladder_values();
        let l1 = s.paths[0].parts[0].element.value(Field::L).unwrap();
        let c2 = s.paths[0].parts[1].element.value(Field::C).unwrap();
        assert!((l1 - g[0] * 8.0 / w).abs() < 1e-12);
        assert!((c2 - g[1] / (8.0 * w)).abs() < 1e-15);
        // Resistive stand-ins: the woofer path now is an exact electrical LR4.
        let r = s.circuit().unwrap().simulate(2.83).unwrap();
        let i = r.freqs.iter().position(|&f| f >= 500.0).unwrap();
        let rel = 20.0 * (r.paths[0].voltage_transfer[i].norm()).log10();
        assert!((rel + 6.02).abs() < 0.2, "{rel} dB at {} Hz", r.freqs[i]);
        // One undo step back to the lossless 1 mH start value.
        assert!(s.undo());
        assert_eq!(
            s.paths[0].parts[0].element,
            Element::SeriesL {
                l_henry: 1.0e-3,
                dcr_ohm: 0.0
            }
        );
    }

    #[test]
    fn design_round_trip_with_relative_driver_files() {
        let dir = tempfile::tempdir().unwrap();
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/vendor/dayton");
        std::fs::create_dir_all(dir.path().join("m")).unwrap();
        let frd = dir.path().join("m/tw.frd");
        let zma = dir.path().join("m/tw.zma");
        std::fs::copy(data.join("FRD/ND25FA-4@0.frd"), &frd).unwrap();
        std::fs::copy(data.join("ZMA/ND25FA-4.zma"), &zma).unwrap();

        let mut s = CrossoverState::default();
        s.paths[2].frd = Some((frd.clone(), Frd::read(&frd).unwrap()));
        s.paths[2].zma = Some((zma.clone(), Zma::read(&zma).unwrap()));
        s.paths[2].inverted = true;
        s.paths[2].delay_s = 50e-6;
        s.add_part(2, NEW_PARTS[1].1);
        s.target.fc_high_hz = 3000.0;
        s.target.slope = Slope::Lr2;

        let d = s.to_design("test", dir.path());
        assert_eq!(d.paths[2].frd, PathBuf::from("m/tw.frd"), "stored relative");
        let text = d.to_json().unwrap();
        let (back, problems) =
            CrossoverState::from_design(&Design::from_json(&text).unwrap(), dir.path());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back.paths, s.paths);
        assert_eq!(back.target.fc_high_hz, 3000.0);
        assert_eq!(back.target.slope, Slope::Lr2);
    }

    #[test]
    fn missing_driver_files_are_reported_not_fatal() {
        let mut d = CrossoverState::default().to_design("x", std::path::Path::new("/"));
        d.paths[0].frd = PathBuf::from("does/not/exist.frd");
        let (s, problems) = CrossoverState::from_design(&d, std::path::Path::new("/tmp"));
        assert_eq!(problems.len(), 1);
        assert!(s.paths[0].is_placeholder());
    }

    #[test]
    fn apply_circuit_copies_values_in_one_undo_step() {
        let mut s = CrossoverState::default();
        s.add_part(2, NEW_PARTS[1].1);
        let mut c = s.circuit().unwrap();
        c.paths[2].elements[0] = Element::SeriesC { c_farad: 4.7e-6 };
        s.apply_circuit(&c);
        assert_eq!(
            s.paths[2].parts[0].element,
            Element::SeriesC { c_farad: 4.7e-6 }
        );
        s.undo();
        assert_eq!(
            s.paths[2].parts[0].element,
            Element::SeriesC { c_farad: 10e-6 }
        );
    }
}

#[cfg(test)]
mod end_to_end {
    //! The whole crossover flow without UI: real tweeter data, optimise, snap.

    use std::sync::atomic::AtomicBool;

    use super::*;
    use atticus_xover::{
        Catalog, CatalogRules, OptimizeSettings, evaluate, optimize, snap_and_reoptimise,
    };

    fn testdata(rel: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../testdata")
            .join(rel)
    }

    #[test]
    fn three_way_with_dayton_tweeter_optimises_and_snaps() {
        let mut s = CrossoverState::default();
        let frd_path = testdata("vendor/dayton/FRD/ND25FA-4@0.frd");
        let zma_path = testdata("vendor/dayton/ZMA/ND25FA-4.zma");
        s.paths[2].frd = Some((frd_path.clone(), Frd::read(&frd_path).unwrap()));
        s.paths[2].zma = Some((zma_path.clone(), Zma::read(&zma_path).unwrap()));
        // 4th-order electrical networks; the tweeter (90 dB) also gets an L-pad to reach 85 dB.
        for e in [
            NEW_PARTS[0].1,
            NEW_PARTS[4].1,
            NEW_PARTS[0].1,
            NEW_PARTS[4].1,
        ] {
            s.add_part(0, e);
        }
        // Midrange: 4th-order high-pass then 4th-order low-pass, so LR4 is reachable.
        for e in [
            NEW_PARTS[1].1,
            NEW_PARTS[3].1,
            NEW_PARTS[1].1,
            NEW_PARTS[3].1,
            NEW_PARTS[0].1,
            NEW_PARTS[4].1,
            NEW_PARTS[0].1,
            NEW_PARTS[4].1,
        ] {
            s.add_part(1, e);
        }
        for e in [
            NEW_PARTS[1].1,
            NEW_PARTS[3].1,
            NEW_PARTS[1].1,
            NEW_PARTS[3].1,
            NEW_PARTS[6].1,
        ] {
            s.add_part(2, e);
        }
        s.seed_from_target().unwrap();
        let mut settings = OptimizeSettings::new(150.0, 15_000.0);
        settings.min_impedance_ohm = s.target.min_impedance_ohm;
        let circuit = s.circuit().unwrap();
        let target = s.target();
        let before = evaluate(&circuit, &target, &settings).unwrap();
        let cancel = AtomicBool::new(false);
        let r = optimize(
            &circuit,
            &s.params(),
            &target,
            &settings,
            &cancel,
            &mut |_| {},
        )
        .unwrap();
        s.apply_circuit(&r.circuit);
        assert!(
            r.score.max_deviation_db < 2.0 && r.score.max_deviation_db < before.max_deviation_db,
            "optimised: {:.2} dB (from {:.2} dB)",
            r.score.max_deviation_db,
            before.max_deviation_db
        );
        assert!(
            r.score.min_impedance_ohm >= 3.1,
            "min |Z| {}",
            r.score.min_impedance_ohm
        );

        let cat = Catalog::soundimports().unwrap();
        let rules = CatalogRules {
            inductors: cat.series("Mundorf L100").unwrap(),
            capacitors: cat.series("Jantzen Cross Cap").unwrap(),
            resistors: cat.series("Intertechnik MOX10").unwrap(),
        };
        let snapped = rules.snap_circuit(&s.circuit().unwrap());
        let after = evaluate(&snapped, &target, &settings).unwrap();
        // Snapping to real values (with their real coil DCR) costs some accuracy: 1.8 → 4.1 dB
        // here. Re-optimising the remaining free parts after a snap would win it back.
        assert!(
            after.max_deviation_db < r.score.max_deviation_db + 2.5,
            "snapped: {:.2} dB",
            after.max_deviation_db
        );
        // Snap one part at a time and re-optimise the rest: most of the loss comes back.
        let reopt = snap_and_reoptimise(
            &s.circuit().unwrap(),
            &s.params(),
            &|e: &Element| rules.snap_element(e),
            &target,
            &settings,
            &cancel,
            &mut |_| {},
        )
        .unwrap();
        assert!(
            reopt.score.max_deviation_db < after.max_deviation_db - 0.5,
            "snap + re-optimise {:.2} dB vs plain snap {:.2} dB",
            reopt.score.max_deviation_db,
            after.max_deviation_db
        );
        // Every value is a real catalogue value.
        let resnapped = rules.snap_circuit(&reopt.circuit);
        assert_eq!(resnapped, reopt.circuit);
        eprintln!("snap + re-optimise: {:.2} dB", reopt.score.max_deviation_db);
        eprintln!(
            "start {:.2} dB → optimised {:.2} dB ({} evals) → snapped {:.2} dB, min |Z| {:.2} Ω",
            before.max_deviation_db,
            r.score.max_deviation_db,
            r.evals,
            after.max_deviation_db,
            after.min_impedance_ohm
        );
    }
}
