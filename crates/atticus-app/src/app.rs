//! Top-level window layout (UI.md §4): step tabs on top, step panel left, plot area centre,
//! device/status bar at the bottom. Phase 0: placeholders only.

use eframe::egui;

use crate::crossover_ui::CrossoverUi;
use crate::drivers_ui::{DriversEvent, DriversUi};
use crate::impedance_ui::ImpedanceUi;
use crate::prepare_ui::{PrepareEvent, PrepareUi};
use crate::verify_ui::VerifyUi;
use crate::workflow::Step;

/// Default output level (CLAUDE.md safety rule: never raise the default).
const DEFAULT_OUTPUT_LEVEL_DBFS: f64 = -30.0;

#[derive(Default)]
pub struct AtticusApp {
    step: Step,
    crossover: CrossoverUi,
    drivers: DriversUi,
    impedance: ImpedanceUi,
    prepare: PrepareUi,
    verify: VerifyUi,
    /// `--explain key`: explanation to open on the first frame.
    pending_explain: Option<String>,
    /// Project folder and name (G10). `None` until saved or opened.
    project_dir: Option<std::path::PathBuf>,
    /// Name from project.toml; empty = the default.
    project_name: String,
    project_message: Option<String>,
    ticks: crate::onboarding::Ticks,
}

const PROJECT_NAME: &str = "S-92";

impl AtticusApp {
    pub fn starting_at(step: Step) -> Self {
        Self {
            step,
            ..Self::default()
        }
    }

    /// Open a project folder at startup (`--project dir`).
    pub fn with_project(mut self, dir: std::path::PathBuf) -> Self {
        self.open_project(dir);
        self
    }

    fn save_project(&mut self, ask: bool) {
        let dir = match (&self.project_dir, ask) {
            (Some(d), false) => d.clone(),
            _ => match rfd::FileDialog::new()
                .set_title("Save project folder")
                .pick_folder()
            {
                Some(d) => d,
                None => return,
            },
        };
        let snap = crate::project::Snapshot {
            drivers: &self.drivers.state,
            impedance: &self.impedance.state,
            merged_woofer: self.prepare.state.accepted.as_ref(),
            crossover: &self.crossover.state,
        };
        let name = if self.project_name.is_empty() {
            PROJECT_NAME.to_string()
        } else {
            self.project_name.clone()
        };
        self.project_message = Some(match crate::project::save(&dir, &name, &snap) {
            Ok(()) => {
                self.project_dir = Some(dir.clone());
                format!("Saved to {}", dir.display())
            }
            Err(e) => format!("Could not save: {e}"),
        });
    }

    fn open_project(&mut self, dir: std::path::PathBuf) {
        match crate::project::load(&dir) {
            Ok(l) => {
                self.drivers.state.captures = l.captures;
                for (i, path, zma) in l.impedance {
                    self.impedance.state.selected = i;
                    self.impedance.state.load(path, zma);
                }
                self.prepare.state.accepted = l.merged_woofer;
                self.project_name = l.name;
                if let Some(c) = l.crossover {
                    self.crossover.replace_state(c);
                }
                self.project_message = Some(if l.problems.is_empty() {
                    format!("Opened {}", dir.display())
                } else {
                    format!("Opened with problems: {}", l.problems.join("; "))
                });
                self.project_dir = Some(dir);
            }
            Err(e) => self.project_message = Some(format!("Could not open: {e}")),
        }
    }

    /// Open a crossover design at startup (`--design file.json`).
    pub fn with_design(mut self, file: Option<String>) -> Self {
        if let Some(f) = file {
            self.crossover.open_design_file(std::path::Path::new(&f));
        }
        self
    }

    pub fn with_explanation(mut self, key: Option<String>) -> Self {
        self.pending_explain = key;
        self
    }

    /// Load a built-speaker measurement into the Verify step (`--measured`).
    pub fn with_verify_measurement(mut self, file: Option<String>) -> Self {
        if let Some(f) = file
            && let Ok(frd) = atticus_io::Frd::read(std::path::Path::new(&f))
        {
            let name = std::path::Path::new(&f)
                .file_name()
                .map_or(f.clone(), |n| n.to_string_lossy().into_owned());
            self.verify.state.set_measured(name, frd);
        }
        self
    }

    /// Load near-/far-field FRDs into the Prepare step (`--near`, `--far`).
    pub fn with_merge_inputs(mut self, near: Option<String>, far: Option<String>) -> Self {
        if let Some(n) = near {
            self.prepare.load(std::path::PathBuf::from(n), true);
        }
        if let Some(f) = far {
            self.prepare.load(std::path::PathBuf::from(f), false);
        }
        self
    }

    /// Load an impedance file for a driver role at startup (`--zma role:file`).
    pub fn with_zma(mut self, role: &str, file: &str) -> Self {
        let idx = match role {
            "woofer" => 0,
            "midrange" | "mid" => 1,
            _ => 2,
        };
        self.impedance.state.selected = idx;
        self.impedance.load(std::path::PathBuf::from(file));
        self
    }

    /// Developer demo: one simulated capture (no sound, no hardware).
    pub fn with_demo_capture(mut self) -> Self {
        self.drivers.demo_capture();
        self
    }

    /// ⌘1–⌘5 jump to a workflow step (UI.md §6).
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        const KEYS: [egui::Key; 5] = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
        ];
        // ⌘S saves the project.
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            self.save_project(false);
        }
        ctx.input(|i| {
            if !i.modifiers.command {
                return;
            }
            for (n, key) in (1u8..).zip(KEYS) {
                if i.key_pressed(key)
                    && let Some(step) = Step::from_number(n)
                {
                    self.step = step;
                }
            }
        });
    }
}

impl eframe::App for AtticusApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);

        egui::Panel::top("steps").show(ui, |ui| {
            ui.horizontal(|ui| {
                let base = if self.project_name.is_empty() {
                    PROJECT_NAME
                } else {
                    &self.project_name
                };
                let name = if self.project_dir.is_some() {
                    base.to_string()
                } else {
                    format!("{base} (not saved)")
                };
                ui.strong(format!("Project: {name}"));
                if ui.small_button("Open…").clicked()
                    && let Some(d) = rfd::FileDialog::new()
                        .set_title("Open project folder")
                        .pick_folder()
                {
                    self.open_project(d);
                }
                if ui.small_button("Save").on_hover_text("⌘S").clicked() {
                    self.save_project(false);
                }
                if ui.small_button("Save as…").clicked() {
                    self.save_project(true);
                }
                if let Some(m) = &self.project_message {
                    ui.weak(m);
                }
                ui.separator();
                for step in Step::ALL {
                    let label = format!("{} {}", step.number(), step.title());
                    ui.selectable_value(&mut self.step, step, label);
                }
            });
        });

        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Devices: {}", self.drivers.status_line()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("Level {DEFAULT_OUTPUT_LEVEL_DBFS:.0} dBFS"));
                });
            });
        });

        // The tweeter's measured impedance (step 1) feeds the protection-cap correction (step 2).
        self.drivers.state.tweeter_impedance =
            self.impedance.state.drivers[2].as_ref().and_then(|d| {
                d.complex().map(|z| atticus_dsp::FreqResponse {
                    freqs: d.zma.freq_hz().to_vec(),
                    values: z,
                })
            });

        // Explanation side panel (UI.md §7): opened by a "?" anywhere, never a pop-up.
        let ctx = ui.ctx().clone();
        if let Some(k) = self.pending_explain.take() {
            crate::explain::open(&ctx, &k);
        }
        if let Some((title, text)) = crate::explain::current(&ctx).and_then(crate::explain::topic) {
            egui::Panel::right("explain")
                .resizable(true)
                .default_size(260.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading(title);
                        if ui.small_button("×").clicked() {
                            crate::explain::close(&ctx);
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(text);
                    ui.add_space(10.0);
                    ui.weak("More in docs/measuring.md.");
                });
        }

        egui::Panel::left("step_panel")
            .resizable(true)
            .default_size(280.0)
            .show(ui, |ui| {
                if matches!(self.step, Step::Impedance | Step::Drivers) {
                    let items = crate::onboarding::items(
                        self.drivers.has_device(atticus_audio::DeviceKind::Umik1),
                        self.drivers.has_device(atticus_audio::DeviceKind::Dats),
                        self.drivers.state.calibration.is_some(),
                        self.ticks,
                    );
                    let ready = crate::onboarding::ready(&items);
                    egui::CollapsingHeader::new(if ready {
                        "Before you start ✓"
                    } else {
                        "Before you start"
                    })
                    .default_open(!ready)
                    .show(ui, |ui| {
                        for it in &items {
                            ui.horizontal_wrapped(|ui| {
                                use crate::onboarding::Status;
                                let tick = match it.label {
                                    l if l.starts_with("Protection") => {
                                        Some(&mut self.ticks.protection_cap)
                                    }
                                    l if l.starts_with("Amplifier") => {
                                        Some(&mut self.ticks.volume_low)
                                    }
                                    l if l.starts_with("Left channel") => {
                                        Some(&mut self.ticks.wiring)
                                    }
                                    _ => None,
                                };
                                match (tick, it.status) {
                                    (Some(t), _) => {
                                        ui.checkbox(t, it.label).on_hover_text(it.hint);
                                    }
                                    (None, Status::Done) => {
                                        ui.label(format!("✓ {}", it.label)).on_hover_text(it.hint);
                                    }
                                    (None, Status::Todo) => {
                                        ui.label(format!("○ {}", it.label)).on_hover_text(it.hint);
                                    }
                                    (None, Status::NotYet) => {
                                        ui.weak(format!("– {}", it.label)).on_hover_text(it.hint);
                                    }
                                }
                            });
                        }
                    });
                    ui.separator();
                }
                ui.heading(format!("{} {}", self.step.number(), self.step.title()));
                ui.label(self.step.summary());
                ui.add_space(8.0);
                if self.step == Step::Crossover {
                    egui::ScrollArea::vertical().show(ui, |ui| self.crossover.step_panel(ui));
                } else if self.step == Step::Drivers {
                    egui::ScrollArea::vertical().show(ui, |ui| self.drivers.step_panel(ui));
                } else if self.step == Step::Impedance {
                    egui::ScrollArea::vertical().show(ui, |ui| self.impedance.step_panel(ui));
                } else if self.step == Step::Verify {
                    let sim = self.crossover.simulation();
                    let devices = self.drivers.devices();
                    let gate = self.drivers.state.gate;
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        self.verify.step_panel(ui, devices, gate, sim.as_ref())
                    });
                } else if self.step == Step::Prepare {
                    let drivers = &self.drivers.state;
                    let prepare = &mut self.prepare;
                    let mut event = None;
                    egui::ScrollArea::vertical()
                        .show(ui, |ui| event = prepare.step_panel(ui, drivers));
                    if let Some(PrepareEvent::UseInCrossover { label, frd }) = event {
                        self.crossover
                            .use_measured(atticus_io::DriverRole::Woofer, &label, frd);
                    }
                } else {
                    ui.weak("Not implemented yet.");
                }
            });

        if self.step == Step::Crossover {
            egui::CentralPanel::default().show(ui, |ui| self.crossover.main_area(ui));
        } else if self.step == Step::Impedance {
            egui::CentralPanel::default().show(ui, |ui| self.impedance.main_area(ui));
        } else if self.step == Step::Prepare {
            egui::CentralPanel::default().show(ui, |ui| self.prepare.main_area(ui));
        } else if self.step == Step::Verify {
            let sim = self.crossover.simulation();
            egui::CentralPanel::default().show(ui, |ui| self.verify.main_area(ui, sim.as_ref()));
        } else if self.step == Step::Drivers {
            let mut event = None;
            egui::CentralPanel::default().show(ui, |ui| event = self.drivers.main_area(ui));
            if let Some(DriversEvent::UseInCrossover { role, label, frd }) = event {
                self.crossover.use_measured(role, &label, frd);
            }
        } else {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.weak("Plot area");
                });
            });
        }
    }
}
