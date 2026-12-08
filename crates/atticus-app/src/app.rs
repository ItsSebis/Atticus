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
}

impl AtticusApp {
    pub fn starting_at(step: Step) -> Self {
        Self {
            step,
            ..Self::default()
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
                ui.strong("Project: S-92");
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
