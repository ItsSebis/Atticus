//! Crossover step UI (UI.md §5 ④): step panel with target and actions, SPL/phase/group-delay
//! plot over an impedance plot, and three columns of parts.

use std::path::Path as FsPath;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

use atticus_dsp::{Complex64, FreqResponse, SmoothingMode, smooth};
use atticus_io::{Frd, Zma};
use atticus_xover::{
    Catalog, CatalogRules, Design, Element, OptimizeResult, OptimizeSettings, PartKind, Progress,
    SimResult, Slope, XoverError, evaluate, group_delay_s, optimize, snap_and_reoptimise,
};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{GridMark, Legend, Line, LineStyle, Plot, PlotPoints};

use crate::crossover::{CrossoverState, NEW_PARTS, editable_fields, element_name, role_title};

/// Fixed colours per driver and for the sum (UI.md §6).
const COLORS: [Color32; 3] = [
    Color32::from_rgb(70, 130, 220), // woofer: blue
    Color32::from_rgb(80, 170, 90),  // midrange: green
    Color32::from_rgb(230, 140, 40), // tweeter: orange
];

fn sum_color(ui: &egui::Ui) -> Color32 {
    ui.visuals().strong_text_color()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TopPlot {
    Spl,
    Phase,
    GroupDelay,
}

enum JobMsg {
    Progress(Progress),
    Done(Result<OptimizeResult, XoverError>),
}

/// A deferred edit, applied after the parts UI has finished borrowing the state.
type Action = Box<dyn FnOnce(&mut CrossoverUi)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JobKind {
    Optimise,
    /// Snap to the catalogue part by part, re-optimising the rest after each snap.
    SnapReoptimise,
}

struct Job {
    kind: JobKind,
    cancel: Arc<AtomicBool>,
    rx: Receiver<JobMsg>,
    progress: Option<Progress>,
}

pub struct CrossoverUi {
    pub state: CrossoverState,
    catalog: Option<Catalog>,
    inductors: String,
    capacitors: String,
    resistors: String,
    sim: Option<SimResult>,
    /// Simulation before the last snap, shown dashed (UI.md: before/after overlay).
    before: Option<SimResult>,
    dirty: bool,
    top: TopPlot,
    smoothing: u32,
    job: Option<Job>,
    message: Option<String>,
    hover_hz: Option<f64>,
    /// Re-optimise the remaining parts after each snap (slower, more accurate).
    reoptimise_snap: bool,
}

impl Default for CrossoverUi {
    fn default() -> Self {
        let catalog = Catalog::soundimports().ok();
        let first = |kind| {
            catalog
                .as_ref()
                .and_then(|c| c.of_kind(kind).next().map(|s| s.name.clone()))
                .unwrap_or_default()
        };
        Self {
            inductors: first(PartKind::Inductor),
            capacitors: first(PartKind::Capacitor),
            resistors: first(PartKind::Resistor),
            catalog,
            state: CrossoverState::default(),
            sim: None,
            before: None,
            dirty: true,
            top: TopPlot::Spl,
            smoothing: 6,
            job: None,
            message: None,
            hover_hz: None,
            reoptimise_snap: true,
        }
    }
}

fn db(z: Complex64) -> f64 {
    20.0 * z.norm().log10()
}

fn fmt_hz(f: f64) -> String {
    if f >= 1000.0 {
        format!("{:.2} kHz", f / 1000.0)
    } else {
        format!("{f:.0} Hz")
    }
}

/// Grid lines at 1-2-5 per decade on a log10(f) axis.
pub(crate) fn log_freq_marks(input: egui_plot::GridInput) -> Vec<GridMark> {
    let (lo, hi) = input.bounds;
    let mut marks = Vec::new();
    let mut decade = lo.floor() as i32;
    while f64::from(decade) <= hi {
        for (m, step) in [(1.0, 1.0), (2.0, 0.1), (5.0, 0.1)] {
            let v = (m * 10f64.powi(decade)).log10();
            if v >= lo && v <= hi {
                marks.push(GridMark {
                    value: v,
                    step_size: step,
                });
            }
        }
        decade += 1;
    }
    marks
}

pub(crate) fn freq_label(mark: GridMark, _range: &std::ops::RangeInclusive<f64>) -> String {
    let f = 10f64.powf(mark.value);
    if f >= 1000.0 {
        format!("{}k", (f / 1000.0).round())
    } else {
        format!("{}", f.round())
    }
}

impl CrossoverUi {
    /// Replace the whole editor state (opening a project).
    pub fn replace_state(&mut self, state: CrossoverState) {
        self.state = state;
        self.before = None;
        self.invalidate();
    }

    /// Put a measured response from the Drivers step into the matching path.
    pub fn use_measured(&mut self, role: atticus_io::DriverRole, label: &str, frd: Frd) {
        if let Some(p) = self.state.paths.iter_mut().find(|p| p.role == role) {
            p.frd = Some((std::path::PathBuf::from(label), frd));
            self.invalidate();
        }
    }

    fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// The current simulation (re-run if anything changed).
    pub fn simulation(&mut self) -> Option<SimResult> {
        self.resimulate();
        self.sim.clone()
    }

    fn resimulate(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        match self.state.circuit().and_then(|c| c.simulate(2.83)) {
            Ok(r) => {
                self.sim = Some(r);
            }
            Err(e) => {
                self.sim = None;
                self.message = Some(format!("Simulation failed: {e}"));
            }
        }
    }

    fn settings(&self) -> OptimizeSettings {
        let t = &self.state.target;
        let mut s = OptimizeSettings::new(t.band_lo_hz, t.band_hi_hz);
        s.min_impedance_ohm = t.min_impedance_ohm;
        s
    }

    fn start_optimise(&mut self, ctx: &egui::Context, kind: JobKind) {
        let params = self.state.params();
        if params.is_empty() {
            self.message = Some("Add some unlocked parts first.".into());
            return;
        }
        let circuit = match self.state.circuit() {
            Ok(c) => c,
            Err(e) => {
                self.message = Some(format!("Cannot optimise: {e}"));
                return;
            }
        };
        let target = self.state.target();
        let settings = self.settings();
        let snap_choice = (
            self.catalog.clone(),
            self.inductors.clone(),
            self.capacitors.clone(),
            self.resistors.clone(),
        );
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let flag = Arc::clone(&cancel);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let ctx2 = ctx.clone();
            let mut progress = move |p: Progress| {
                let _ = tx2.send(JobMsg::Progress(p));
                ctx2.request_repaint();
            };
            let r = match kind {
                JobKind::Optimise => {
                    optimize(&circuit, &params, &target, &settings, &flag, &mut progress)
                }
                JobKind::SnapReoptimise => {
                    let (cat, l, c, r) = snap_choice;
                    let series = cat
                        .as_ref()
                        .and_then(|cat| Some((cat.series(&l)?, cat.series(&c)?, cat.series(&r)?)));
                    match series {
                        Some((inductors, capacitors, resistors)) => {
                            let rules = CatalogRules {
                                inductors,
                                capacitors,
                                resistors,
                            };
                            snap_and_reoptimise(
                                &circuit,
                                &params,
                                &|e: &Element| rules.snap_element(e),
                                &target,
                                &settings,
                                &flag,
                                &mut progress,
                            )
                        }
                        None => Err(XoverError::Invalid(
                            "pick a series for each part type".into(),
                        )),
                    }
                }
            };
            let _ = tx.send(JobMsg::Done(r));
            ctx.request_repaint();
        });
        self.job = Some(Job {
            kind,
            cancel,
            rx,
            progress: None,
        });
        self.message = None;
    }

    fn poll_job(&mut self) {
        let Some(job) = &mut self.job else { return };
        let mut done = None;
        while let Ok(msg) = job.rx.try_recv() {
            match msg {
                JobMsg::Progress(p) => job.progress = Some(p),
                JobMsg::Done(r) => done = Some(r),
            }
        }
        let Some(r) = done else { return };
        let kind = job.kind;
        self.job = None;
        match r {
            Ok(res) => {
                self.state.apply_circuit(&res.circuit);
                if kind == JobKind::Optimise {
                    self.before = None;
                }
                self.invalidate();
                let what = match (kind, res.cancelled) {
                    (_, true) => "Stopped",
                    (JobKind::Optimise, false) => "Optimised",
                    (JobKind::SnapReoptimise, false) => "Snapped to real parts",
                };
                let dashed = if kind == JobKind::SnapReoptimise {
                    " Dashed = before."
                } else {
                    ""
                };
                self.message = Some(format!(
                    "{what} after {} evaluations: max deviation {:.2} dB, min |Z| {:.2} Ω.{dashed}",
                    res.evals, res.score.max_deviation_db, res.score.min_impedance_ohm
                ));
            }
            Err(e) => self.message = Some(format!("Optimiser failed: {e}")),
        }
    }

    fn snap(&mut self, ctx: &egui::Context) {
        if self.reoptimise_snap {
            self.resimulate();
            self.before = self.sim.clone();
            self.start_optimise(ctx, JobKind::SnapReoptimise);
            return;
        }
        let snapped = {
            let Some(cat) = &self.catalog else {
                self.message = Some("Parts catalogue could not be loaded.".into());
                return;
            };
            let (Some(inductors), Some(capacitors), Some(resistors)) = (
                cat.series(&self.inductors),
                cat.series(&self.capacitors),
                cat.series(&self.resistors),
            ) else {
                self.message = Some("Pick a series for each part type.".into());
                return;
            };
            let rules = CatalogRules {
                inductors,
                capacitors,
                resistors,
            };
            match self.state.circuit() {
                Ok(c) => rules.snap_circuit(&c),
                Err(e) => {
                    self.message = Some(format!("Cannot snap: {e}"));
                    return;
                }
            }
        };
        self.resimulate();
        self.before = self.sim.clone();
        self.state.apply_circuit(&snapped);
        self.invalidate();
        self.resimulate();
        if let Ok(score) = evaluate(&snapped, &self.state.target(), &self.settings()) {
            self.message = Some(format!(
                "Snapped to {} / {} / {}: max deviation {:.2} dB. Dashed = before.",
                self.inductors, self.capacitors, self.resistors, score.max_deviation_db
            ));
        }
    }

    fn save_design(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("crossover.json")
            .add_filter("Atticus design", &["json"])
            .save_file()
        else {
            return;
        };
        let dir = path.parent().map(FsPath::to_path_buf).unwrap_or_default();
        let name = path
            .file_stem()
            .map_or("design".into(), |s| s.to_string_lossy().into_owned());
        let result = self
            .state
            .to_design(&name, &dir)
            .to_json()
            .map_err(|e| e.to_string())
            .and_then(|text| std::fs::write(&path, text).map_err(|e| e.to_string()));
        self.message = Some(match result {
            Ok(()) => format!("Design saved to {}", path.display()),
            Err(e) => format!("Could not save: {e}"),
        });
    }

    /// Open a design file (also used by `--design` at startup).
    pub fn open_design_file(&mut self, path: &FsPath) {
        let dir = path.parent().map(FsPath::to_path_buf).unwrap_or_default();
        let loaded = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|t| Design::from_json(&t).map_err(|e| e.to_string()));
        match loaded {
            Ok(d) => {
                let (state, problems) = CrossoverState::from_design(&d, &dir);
                self.state = state;
                self.before = None;
                self.invalidate();
                self.message = Some(if problems.is_empty() {
                    format!("Opened {}", file_name(path))
                } else {
                    format!(
                        "Opened {} with problems: {}",
                        file_name(path),
                        problems.join("; ")
                    )
                });
            }
            Err(e) => self.message = Some(format!("Could not open {}: {e}", file_name(path))),
        }
    }

    fn open_design(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Atticus design", &["json"])
            .pick_file()
        else {
            return;
        };
        let dir = path.parent().map(FsPath::to_path_buf).unwrap_or_default();
        let loaded = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| Design::from_json(&t).map_err(|e| e.to_string()));
        match loaded {
            Ok(d) => {
                let (state, problems) = CrossoverState::from_design(&d, &dir);
                self.state = state;
                self.before = None;
                self.invalidate();
                self.message = Some(if problems.is_empty() {
                    format!("Opened {}", file_name(&path))
                } else {
                    format!(
                        "Opened {} with problems: {}",
                        file_name(&path),
                        problems.join("; ")
                    )
                });
            }
            Err(e) => self.message = Some(format!("Could not open {}: {e}", file_name(&path))),
        }
    }

    fn export_schematic(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("schematic.svg")
            .add_filter("SVG", &["svg"])
            .save_file()
        else {
            return;
        };
        let svg = self
            .state
            .to_design("S-92 crossover", FsPath::new(""))
            .schematic_svg();
        self.message = Some(match std::fs::write(&path, svg) {
            Ok(()) => format!(
                "Schematic saved to {} (open it in a browser to print)",
                path.display()
            ),
            Err(e) => format!("Could not save: {e}"),
        });
    }

    fn export_bom(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("parts-list.md")
            .add_filter("Markdown", &["md"])
            .add_filter("CSV", &["csv"])
            .save_file()
        else {
            return;
        };
        let d = self.state.to_design("S-92 crossover", FsPath::new(""));
        let text = if path.extension().is_some_and(|e| e == "csv") {
            d.bom_csv()
        } else {
            d.bom_markdown()
        };
        self.message = Some(match std::fs::write(&path, text) {
            Ok(()) => format!("Parts list saved to {}", path.display()),
            Err(e) => format!("Could not save: {e}"),
        });
    }

    fn load_driver_file(&mut self, path_idx: usize, frd: bool) {
        let ext = if frd { "frd" } else { "zma" };
        let Some(file) = rfd::FileDialog::new()
            .add_filter(ext.to_uppercase(), &[ext, "txt"])
            .pick_file()
        else {
            return;
        };
        let result = if frd {
            Frd::read(&file).map(|d| self.state.paths[path_idx].frd = Some((file.clone(), d)))
        } else {
            Zma::read(&file).map(|d| self.state.paths[path_idx].zma = Some((file.clone(), d)))
        };
        match result {
            Ok(()) => {
                self.invalidate();
                self.message = Some(format!("Loaded {}", file_name(&file)));
            }
            Err(e) => self.message = Some(format!("Could not read {}: {e}", file_name(&file))),
        }
    }

    // ------------------------------------------------------------------ UI

    /// Left step panel: target, actions, messages.
    pub fn step_panel(&mut self, ui: &mut egui::Ui) {
        self.poll_job();
        ui.label("Design the passive crossover. Edit parts below the plots, then optimise and snap to real parts.");
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.strong("Target");
            crate::explain::help(ui, "lr4");
        });
        let t = &mut self.state.target;
        let mut changed = false;
        egui::Grid::new("target").num_columns(2).show(ui, |ui| {
            ui.label("Woofer → mid");
            changed |= ui
                .add(
                    egui::DragValue::new(&mut t.fc_low_hz)
                        .range(100.0..=2000.0)
                        .suffix(" Hz"),
                )
                .changed();
            ui.end_row();
            ui.label("Mid → tweeter");
            changed |= ui
                .add(
                    egui::DragValue::new(&mut t.fc_high_hz)
                        .range(1500.0..=8000.0)
                        .suffix(" Hz"),
                )
                .changed();
            ui.end_row();
            ui.label("Slopes");
            egui::ComboBox::from_id_salt("slope")
                .selected_text(format!("{:?}", t.slope).to_uppercase())
                .show_ui(ui, |ui| {
                    for s in [Slope::Lr4, Slope::Lr2, Slope::Bw2, Slope::Bw3, Slope::Bw4] {
                        changed |= ui
                            .selectable_value(&mut t.slope, s, format!("{s:?}").to_uppercase())
                            .changed();
                    }
                });
            ui.end_row();
            ui.label("Level");
            changed |= ui
                .add(
                    egui::DragValue::new(&mut t.level_db)
                        .range(60.0..=110.0)
                        .suffix(" dB"),
                )
                .changed();
            ui.end_row();
            ui.label("Min. impedance");
            ui.add(
                egui::DragValue::new(&mut t.min_impedance_ohm)
                    .range(1.0..=8.0)
                    .speed(0.05)
                    .suffix(" Ω"),
            );
            ui.end_row();
        });
        if changed {
            self.invalidate();
        }

        ui.add_space(12.0);
        if self.job.is_none()
            && ui
                .button("Textbook start values")
                .on_hover_text("Set every filter section to its textbook value for the target, using the driver's real impedance. A good start for Optimise.")
                .clicked()
        {
            match self.state.seed_from_target() {
                Ok(()) => {
                    self.before = None;
                    self.invalidate();
                    self.message = Some("Start values set from the target. Now press Optimise.".into());
                }
                Err(e) => self.message = Some(format!("Cannot set start values: {e}")),
            }
        }
        ui.add_space(4.0);
        if let Some(job) = &self.job {
            ui.horizontal(|ui| {
                ui.spinner();
                match job.progress {
                    Some(p) => ui.label(format!(
                        "{} evaluations, error {:.3}",
                        p.evals, p.best_error
                    )),
                    None => ui.label("Optimising…"),
                };
            });
            if ui.button("Stop").clicked() {
                job.cancel.store(true, Ordering::Relaxed);
            }
        } else if ui
            .add(
                egui::Button::new(RichText::new("Optimise").strong())
                    .min_size(egui::vec2(160.0, 32.0)),
            )
            .on_hover_text("Tune all unlocked part values towards the target.")
            .clicked()
        {
            let ctx = ui.ctx().clone();
            self.start_optimise(&ctx, JobKind::Optimise);
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.strong("Snap to real parts (soundimports.eu)");
            crate::explain::help(ui, "snap");
        });
        if let Some(cat) = &self.catalog {
            for (label, kind, sel) in [
                ("Coils", PartKind::Inductor, &mut self.inductors),
                ("Capacitors", PartKind::Capacitor, &mut self.capacitors),
                ("Resistors", PartKind::Resistor, &mut self.resistors),
            ] {
                egui::ComboBox::from_label(label)
                    .selected_text(sel.as_str())
                    .show_ui(ui, |ui| {
                        for s in cat.of_kind(kind) {
                            ui.selectable_value(sel, s.name.clone(), &s.name)
                                .on_hover_text(&s.note);
                        }
                    });
            }
        }
        ui.checkbox(&mut self.reoptimise_snap, "Re-optimise while snapping")
            .on_hover_text(
                "Snap one part at a time and re-tune the rest. Slower, noticeably more accurate.",
            );
        ui.horizontal(|ui| {
            if self.job.is_none() && ui.button("Snap to real parts").clicked() {
                let ctx = ui.ctx().clone();
                self.snap(&ctx);
            }
            if self.before.is_some() && ui.button("Hide before").clicked() {
                self.before = None;
            }
        });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Open design…").clicked() {
                self.open_design();
            }
            if ui.button("Save design…").clicked() {
                self.save_design();
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Export parts list…").clicked() {
                self.export_bom();
            }
            if ui.button("Export schematic…").clicked() {
                self.export_schematic();
            }
        });

        if let Some(m) = &self.message {
            ui.add_space(12.0);
            ui.label(RichText::new(m).italics());
        }
        if self.state.paths.iter().any(|p| p.is_placeholder()) {
            ui.add_space(8.0);
            ui.label(
                RichText::new("Paths without FRD + ZMA use a flat 8 Ω stand-in driver.")
                    .color(ui.visuals().warn_fg_color),
            );
        }
    }

    /// Main area: plots on top, parts columns below.
    pub fn main_area(&mut self, ui: &mut egui::Ui) {
        // ⌘Z / ⌘⇧Z (UI.md §6).
        let (undo, redo) = ui.input(|i| {
            let z = i.key_pressed(egui::Key::Z) && i.modifiers.command;
            (z && !i.modifiers.shift, z && i.modifiers.shift)
        });
        if (undo && self.state.undo()) || (redo && self.state.redo()) {
            self.invalidate();
        }
        self.resimulate();

        egui::Panel::bottom("parts")
            .resizable(true)
            .default_size(260.0)
            .show(ui, |ui| self.parts_columns(ui));

        egui::CentralPanel::default().show(ui, |ui| self.plots(ui));
    }

    fn plots(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.top, TopPlot::Spl, "SPL");
            ui.selectable_value(&mut self.top, TopPlot::Phase, "Phase");
            ui.selectable_value(&mut self.top, TopPlot::GroupDelay, "Group delay");
            ui.separator();
            crate::explain::help(ui, "smoothing");
            egui::ComboBox::from_label("Smoothing")
                .selected_text(if self.smoothing == 0 {
                    "none".to_string()
                } else {
                    format!("1/{}", self.smoothing)
                })
                .show_ui(ui, |ui| {
                    for n in [0, 3, 6, 12, 24] {
                        let label = if n == 0 {
                            "none".to_string()
                        } else {
                            format!("1/{n} octave")
                        };
                        ui.selectable_value(&mut self.smoothing, n, label);
                    }
                });
            if let (Some(f), Some(sim)) = (self.hover_hz, &self.sim) {
                ui.separator();
                ui.label(hover_readout(sim, f));
            }
        });
        let Some(sim) = self.sim.clone() else {
            ui.label("No simulation.");
            return;
        };
        let level = self.state.target.level_db;
        let avail = ui.available_height();
        let mut hover = None;

        let top_h = (avail * 0.62).max(150.0);
        let plot = Plot::new("top")
            .height(top_h)
            .legend(Legend::default())
            .x_grid_spacer(log_freq_marks)
            .x_axis_formatter(freq_label)
            .include_x(20f64.log10())
            .include_x(20_000f64.log10());
        let plot = match self.top {
            TopPlot::Spl => plot
                .include_y(level - 40.0)
                .include_y(level + 10.0)
                .y_axis_label("dB"),
            TopPlot::Phase => plot.include_y(-180.0).include_y(180.0).y_axis_label("°"),
            TopPlot::GroupDelay => plot.include_y(0.0).include_y(2.0).y_axis_label("ms"),
        };
        let sc = sum_color(ui);
        let smoothing = self.smoothing;
        let before = self.before.clone();
        let top = self.top;
        plot.show(ui, |p| {
            hover = p.pointer_coordinate().map(|c| 10f64.powf(c.x));
            let mut curves: Vec<(String, Color32, Vec<Complex64>)> = sim
                .paths
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    (
                        role_title(self.state.paths[i].role).to_string(),
                        COLORS[i % 3],
                        r.acoustic.clone(),
                    )
                })
                .collect();
            curves.push(("Sum".into(), sc, sim.sum.clone()));
            for (name, color, values) in &curves {
                p.line(
                    Line::new(
                        name.clone(),
                        curve(top, &sim.freqs, values, smoothing, level),
                    )
                    .color(*color),
                );
            }
            if let Some(b) = &before {
                p.line(
                    Line::new(
                        "Sum (before snap)",
                        curve(top, &b.freqs, &b.sum, smoothing, level),
                    )
                    .color(sc)
                    .style(LineStyle::dashed_loose()),
                );
            }
        });

        ui.add_space(4.0);
        Plot::new("impedance")
            .height(ui.available_height().max(100.0))
            .legend(Legend::default())
            .x_grid_spacer(log_freq_marks)
            .x_axis_formatter(freq_label)
            .include_x(20f64.log10())
            .include_x(20_000f64.log10())
            .include_y(0.0)
            .include_y(20.0)
            .y_axis_label("Ω")
            .show(ui, |p| {
                if hover.is_none() {
                    hover = p.pointer_coordinate().map(|c| 10f64.powf(c.x));
                }
                let pts: PlotPoints = sim
                    .freqs
                    .iter()
                    .zip(&sim.system_impedance)
                    .map(|(f, z)| [f.log10(), z.norm()])
                    .collect();
                p.line(Line::new("|Z| system", pts).color(sum_color_static()));
                let min = self.state.target.min_impedance_ohm;
                p.line(
                    Line::new(
                        "min |Z|",
                        vec![[20f64.log10(), min], [20_000f64.log10(), min]],
                    )
                    .color(Color32::from_rgb(200, 60, 60))
                    .style(LineStyle::dashed_dense()),
                );
            });
        self.hover_hz = hover;
    }

    fn parts_columns(&mut self, ui: &mut egui::Ui) {
        let mut action: Option<Action> = None;
        ui.columns(3, |cols| {
            for (pi, col) in cols.iter_mut().enumerate() {
                let path = &self.state.paths[pi];
                col.horizontal(|ui| {
                    ui.colored_label(COLORS[pi], RichText::new(path.title()).strong());
                    let mut inv = path.inverted;
                    if ui.checkbox(&mut inv, "invert").changed() {
                        action = Some(Box::new(move |s: &mut Self| {
                            s.state.paths[pi].inverted = inv;
                            s.invalidate();
                        }));
                    }
                    // Acoustic offset in µs (positive = this driver's sound arrives later).
                    let mut us = path.delay_s * 1e6;
                    if ui
                        .add(
                            egui::DragValue::new(&mut us)
                                .range(-2000.0..=2000.0)
                                .speed(1.0)
                                .suffix(" µs"),
                        )
                        .on_hover_text("Acoustic offset: extra delay for this driver")
                        .changed()
                    {
                        action = Some(Box::new(move |s: &mut Self| {
                            s.state.paths[pi].delay_s = us * 1e-6;
                            s.invalidate();
                        }));
                    }
                    crate::explain::help(ui, "offset");
                });
                col.horizontal(|ui| {
                    let name =
                        |o: Option<&std::path::PathBuf>| o.map_or("—".into(), |p| file_name(p));
                    if ui
                        .small_button("FRD…")
                        .on_hover_text("Load measured response (FRD)")
                        .clicked()
                    {
                        action = Some(Box::new(move |s: &mut Self| s.load_driver_file(pi, true)));
                    }
                    ui.label(name(path.frd.as_ref().map(|x| &x.0)));
                    if ui
                        .small_button("ZMA…")
                        .on_hover_text("Load measured impedance (ZMA)")
                        .clicked()
                    {
                        action = Some(Box::new(move |s: &mut Self| s.load_driver_file(pi, false)));
                    }
                    ui.label(name(path.zma.as_ref().map(|x| &x.0)));
                });
                col.separator();
                egui::ScrollArea::vertical()
                    .id_salt(("parts", pi))
                    .show(col, |ui| {
                        ui.weak("from amplifier ↓");
                        for (ei, part) in path.parts.iter().enumerate() {
                            // Wraps inside the column instead of spilling into the next one.
                            ui.horizontal_wrapped(|ui| {
                                ui.label(element_name(&part.element));
                                for (field, label, unit, factor) in editable_fields(&part.element) {
                                    let Some(si) = part.element.value(field) else {
                                        continue;
                                    };
                                    let mut shown = si * factor;
                                    let speed = shown.abs() * 0.005 + 1e-6;
                                    let resp = ui.add(
                                        egui::DragValue::new(&mut shown)
                                            .speed(speed)
                                            .max_decimals(3)
                                            .prefix(format!("{label} "))
                                            .suffix(format!(" {unit}")),
                                    );
                                    // Scroll over a value to nudge it by 2 % per step (UI.md §5).
                                    let scroll = if resp.hovered() {
                                        ui.input(|i| i.smooth_scroll_delta.y)
                                    } else {
                                        0.0
                                    };
                                    let new = if scroll != 0.0 {
                                        Some(shown * 1.02f64.powf(f64::from(scroll.signum())))
                                    } else if resp.changed() {
                                        Some(shown)
                                    } else {
                                        None
                                    };
                                    if let Some(v) = new {
                                        action = Some(Box::new(move |s: &mut Self| {
                                            if s.state.set_value(pi, ei, field, v / factor) {
                                                s.invalidate();
                                            }
                                        }));
                                    }
                                }
                                let mut locked = part.locked;
                                if ui
                                    .checkbox(&mut locked, "🔒")
                                    .on_hover_text("Locked: the optimiser leaves it alone")
                                    .changed()
                                {
                                    action = Some(Box::new(move |s: &mut Self| {
                                        s.state.paths[pi].parts[ei].locked = locked
                                    }));
                                }
                                if ui.small_button("↑").clicked() {
                                    action = Some(Box::new(move |s: &mut Self| {
                                        s.state.move_part(pi, ei, true);
                                        s.invalidate();
                                    }));
                                }
                                if ui.small_button("↓").clicked() {
                                    action = Some(Box::new(move |s: &mut Self| {
                                        s.state.move_part(pi, ei, false);
                                        s.invalidate();
                                    }));
                                }
                                if ui.small_button("×").clicked() {
                                    action = Some(Box::new(move |s: &mut Self| {
                                        s.state.remove_part(pi, ei);
                                        s.invalidate();
                                    }));
                                }
                            });
                        }
                        ui.weak("↓ driver");
                        ui.menu_button("+ Add part", |ui| {
                            for (name, e) in NEW_PARTS {
                                if ui.button(name).clicked() {
                                    action = Some(Box::new(move |s: &mut Self| {
                                        s.state.add_part(pi, e);
                                        s.invalidate();
                                    }));
                                    ui.close();
                                }
                            }
                        });
                    });
            }
        });
        if let Some(a) = action {
            a(self);
        }
    }
}

fn sum_color_static() -> Color32 {
    Color32::from_rgb(160, 160, 170)
}

fn file_name(p: &FsPath) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Plot points for one curve on a log10(f) axis.
fn curve(
    top: TopPlot,
    freqs: &[f64],
    values: &[Complex64],
    smoothing: u32,
    level: f64,
) -> PlotPoints<'static> {
    match top {
        TopPlot::Spl => {
            let resp = FreqResponse {
                freqs: freqs.to_vec(),
                values: values.to_vec(),
            };
            let shown = if smoothing > 0 {
                smooth(&resp, smoothing, SmoothingMode::Power).unwrap_or(resp)
            } else {
                resp
            };
            shown
                .freqs
                .iter()
                .zip(&shown.values)
                .map(|(f, v)| [f.log10(), db(*v).max(level - 80.0)])
                .collect()
        }
        TopPlot::Phase => freqs
            .iter()
            .zip(values)
            .map(|(f, v)| [f.log10(), v.arg().to_degrees()])
            .collect(),
        TopPlot::GroupDelay => {
            let gd = group_delay_s(freqs, values);
            freqs
                .iter()
                .zip(gd)
                .map(|(f, g)| [f.log10(), g * 1e3])
                .collect()
        }
    }
}

/// "1.23 kHz · Woofer 84.1 dB · … · Sum 85.0 dB · |Z| 5.2 Ω" at the hovered frequency.
fn hover_readout(sim: &SimResult, f: f64) -> String {
    let i = sim
        .freqs
        .partition_point(|&x| x < f)
        .min(sim.freqs.len().saturating_sub(1));
    let names = ["W", "M", "T"];
    let mut s = fmt_hz(sim.freqs[i]);
    for (k, p) in sim.paths.iter().enumerate() {
        s += &format!(
            " · {} {:.1} dB",
            names.get(k).unwrap_or(&"?"),
            db(p.acoustic[i])
        );
    }
    s += &format!(
        " · Sum {:.1} dB · |Z| {:.1} Ω",
        db(sim.sum[i]),
        sim.system_impedance[i].norm()
    );
    s
}
