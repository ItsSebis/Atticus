//! Top-level window layout (UI.md §4): step tabs on top, step panel left, plot area centre,
//! device/status bar at the bottom. Phase 0: placeholders only.

use eframe::egui;

use crate::crossover_ui::CrossoverUi;
use crate::workflow::Step;

/// Default output level (CLAUDE.md safety rule: never raise the default).
const DEFAULT_OUTPUT_LEVEL_DBFS: f64 = -30.0;

#[derive(Default)]
pub struct AtticusApp {
    step: Step,
    crossover: CrossoverUi,
}

impl AtticusApp {
    pub fn starting_at(step: Step) -> Self {
        Self {
            step,
            ..Self::default()
        }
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
                ui.label("Devices: UMIK-1 ○  DATS V3 ○  Output: none ○");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("Level {DEFAULT_OUTPUT_LEVEL_DBFS:.0} dBFS"));
                });
            });
        });

        egui::Panel::left("step_panel")
            .resizable(true)
            .default_size(280.0)
            .show(ui, |ui| {
                ui.heading(format!("{} {}", self.step.number(), self.step.title()));
                ui.label(self.step.summary());
                ui.add_space(8.0);
                if self.step == Step::Crossover {
                    egui::ScrollArea::vertical().show(ui, |ui| self.crossover.step_panel(ui));
                } else {
                    ui.weak("Not implemented yet.");
                }
            });

        if self.step == Step::Crossover {
            egui::CentralPanel::default().show(ui, |ui| self.crossover.main_area(ui));
        } else {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.weak("Plot area");
                });
            });
        }
    }
}
