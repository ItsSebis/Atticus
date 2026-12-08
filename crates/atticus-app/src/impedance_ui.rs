//! Impedance & T/S step UI (UI.md §5 ①): |Z| and phase plot with the fitted model, T/S table
//! with datasheet and measured side by side (differences over 10 % highlighted), added mass
//! and a Zobel suggestion. "Measure impedance" needs the DATS V3 and is disabled until the
//! DATS procedure is implemented (Phase 4); importing a ZMA works now.

use std::path::PathBuf;

use atticus_io::Zma;
use atticus_measure::InductanceModel;
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Legend, Line, LineStyle, Plot, PlotPoints};

use crate::crossover::role_title;
use crate::crossover_ui::{freq_label, log_freq_marks};
use crate::drivers::ROLES;
use crate::impedance::ImpedanceState;

const COLORS: [Color32; 3] = [
    Color32::from_rgb(70, 130, 220),
    Color32::from_rgb(80, 170, 90),
    Color32::from_rgb(230, 140, 40),
];

#[derive(Default)]
pub struct ImpedanceUi {
    pub state: ImpedanceState,
    message: Option<String>,
}

impl ImpedanceUi {
    /// Load a ZMA for the selected driver.
    pub fn load(&mut self, path: PathBuf) {
        match Zma::read(&path) {
            Ok(z) => {
                let name = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                self.state.load(path, z);
                self.message = match &self.state.current().map(|d| d.fit.clone()) {
                    Some(Ok(f)) => Some(format!(
                        "Loaded {name}; model fits within {:.2} dB rms.",
                        f.rms_error_db
                    )),
                    Some(Err(e)) => Some(format!("Loaded {name}, but the fit failed: {e}")),
                    None => None,
                };
            }
            Err(e) => self.message = Some(format!("Could not read the file: {e}")),
        }
    }

    pub fn step_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (i, role) in ROLES.into_iter().enumerate() {
                ui.selectable_value(
                    &mut self.state.selected,
                    i,
                    RichText::new(role_title(role)).color(COLORS[i]),
                );
            }
        });
        ui.add_space(8.0);
        ui.add_enabled(false, egui::Button::new(RichText::new("Measure impedance").strong()).min_size(egui::vec2(200.0, 32.0)))
            .on_disabled_hover_text("Needs the DATS V3. Its wiring and calibration are worked out with known resistors first (PLAN.md Phase 4).");
        ui.label(
            RichText::new(
                "Until the DATS V3 is set up: import a ZMA from REW, DATS or the manufacturer.",
            )
            .small(),
        );
        if ui.button("Import ZMA…").clicked()
            && let Some(p) = rfd::FileDialog::new()
                .add_filter("ZMA", &["zma", "txt"])
                .pick_file()
        {
            self.load(p);
        }

        if let Some(d) = self.state.current() {
            ui.add_space(8.0);
            ui.label(format!(
                "File: {}",
                d.path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            ));
            let mut model = d.model;
            egui::ComboBox::from_label("Voice-coil model")
                .selected_text(match model {
                    InductanceModel::Le => "Le",
                    InductanceModel::LeL2R2 => "Le + L2‖R2",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut model, InductanceModel::Le, "Le (simple)");
                    ui.selectable_value(
                        &mut model,
                        InductanceModel::LeL2R2,
                        "Le + L2‖R2 (closer to real coils)",
                    );
                });
            if model != d.model {
                self.state.set_model(model);
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.strong("Added mass (for Mms, Vas, BL)");
                crate::explain::help(ui, "addedmass");
            });
            if let Some(d) = self.state.current_mut() {
                egui::Grid::new("added").num_columns(2).show(ui, |ui| {
                    ui.label("Mass");
                    ui.add(
                        egui::DragValue::new(&mut d.added_mass_g)
                            .range(0.0..=200.0)
                            .speed(0.1)
                            .suffix(" g"),
                    );
                    ui.end_row();
                    ui.label("Fs with mass");
                    let mut fs = d.fs_with_mass_hz.unwrap_or(0.0);
                    if ui
                        .add(
                            egui::DragValue::new(&mut fs)
                                .range(0.0..=5000.0)
                                .speed(0.1)
                                .suffix(" Hz"),
                        )
                        .changed()
                    {
                        d.fs_with_mass_hz = (fs > 0.0).then_some(fs);
                    }
                    ui.end_row();
                    ui.label("Cone area Sd");
                    let mut sd = d.sd_cm2.unwrap_or(0.0);
                    if ui
                        .add(
                            egui::DragValue::new(&mut sd)
                                .range(0.0..=2000.0)
                                .speed(0.5)
                                .suffix(" cm²"),
                        )
                        .changed()
                    {
                        d.sd_cm2 = (sd > 0.0).then_some(sd);
                    }
                    ui.end_row();
                });
            }
            if let Some((r, c)) = self.state.zobel() {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.strong("Zobel suggestion");
                    crate::explain::help(ui, "zobel");
                });
                ui.label(format!(
                    "R = {r:.1} Ω in series with C = {c:.1} µF, across the driver."
                ))
                .on_hover_text(
                    "Cancels the voice-coil inductance so the crossover sees a flatter load.",
                );
            }
        }
        if let Some(m) = &self.message {
            ui.add_space(8.0);
            ui.label(RichText::new(m).italics());
        }
    }

    pub fn main_area(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("ts_table")
            .resizable(false)
            .show(ui, |ui| self.table(ui));
        egui::CentralPanel::default().show(ui, |ui| self.plots(ui));
    }

    fn plots(&mut self, ui: &mut egui::Ui) {
        let Some(d) = self.state.current() else {
            ui.centered_and_justified(|ui| {
                ui.weak(format!(
                    "Import a ZMA for the {} to see its impedance.",
                    role_title(self.state.role()).to_lowercase()
                ));
            });
            return;
        };
        let color = COLORS[self.state.selected];
        let fit = d.fit.as_ref().ok().map(|f| f.params);
        let f = d.zma.freq_hz();
        let model: Option<Vec<_>> = fit.map(|p| f.iter().map(|&x| p.impedance(x)).collect());
        let model_color = ui.visuals().strong_text_color();
        let h = ui.available_height();
        Plot::new("z")
            .height(h * 0.6)
            .legend(Legend::default())
            .x_grid_spacer(log_freq_marks)
            .x_axis_formatter(freq_label)
            .include_y(0.0)
            .y_axis_label("Ω")
            .show(ui, |p| {
                let pts: PlotPoints = f
                    .iter()
                    .zip(d.zma.impedance_ohm())
                    .map(|(x, z)| [x.log10(), *z])
                    .collect();
                p.line(Line::new("|Z| measured", pts).color(color));
                if let Some(m) = &model {
                    let pts: PlotPoints = f
                        .iter()
                        .zip(m)
                        .map(|(x, z)| [x.log10(), z.norm()])
                        .collect();
                    p.line(
                        Line::new("|Z| model", pts)
                            .color(model_color)
                            .style(LineStyle::dashed_loose()),
                    );
                }
            });
        ui.add_space(4.0);
        Plot::new("phase")
            .height(ui.available_height())
            .legend(Legend::default())
            .x_grid_spacer(log_freq_marks)
            .x_axis_formatter(freq_label)
            .include_y(-90.0)
            .include_y(90.0)
            .y_axis_label("°")
            .show(ui, |p| {
                if let Some(ph) = d.zma.phase_deg() {
                    let pts: PlotPoints = f.iter().zip(ph).map(|(x, a)| [x.log10(), *a]).collect();
                    p.line(Line::new("phase measured", pts).color(color));
                }
                if let Some(m) = &model {
                    let pts: PlotPoints = f
                        .iter()
                        .zip(m)
                        .map(|(x, z)| [x.log10(), z.arg().to_degrees()])
                        .collect();
                    p.line(
                        Line::new("phase model", pts)
                            .color(model_color)
                            .style(LineStyle::dashed_loose()),
                    );
                }
            });
    }

    fn table(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.strong(format!("T/S parameters: {}", role_title(self.state.role())));
            crate::explain::help(ui, "ts");
            if let Some(Ok(f)) = self.state.current().map(|d| &d.fit) {
                ui.weak(format!("(model fits within {:.2} dB rms)", f.rms_error_db));
            }
        });
        let fmt = |v: Option<f64>| {
            v.map_or("—".to_string(), |x| {
                if x.abs() >= 100.0 {
                    format!("{x:.0}")
                } else {
                    format!("{x:.3}")
                }
            })
        };
        egui::Grid::new("ts")
            .num_columns(4)
            .spacing([24.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                for h in ["Parameter", "Datasheet", "Measured", "Difference"] {
                    ui.strong(h);
                }
                ui.end_row();
                for r in self.state.table() {
                    ui.label(if r.unit.is_empty() {
                        r.name.to_string()
                    } else {
                        format!("{} ({})", r.name, r.unit)
                    });
                    ui.label(fmt(r.datasheet));
                    ui.label(fmt(r.measured));
                    match r.diff_pct() {
                        Some(d) => {
                            let text = RichText::new(format!("{d:+.1} %"));
                            ui.label(if r.highlighted() {
                                text.color(ui.visuals().warn_fg_color).strong()
                            } else {
                                text
                            });
                        }
                        None => {
                            ui.weak("—");
                        }
                    }
                    ui.end_row();
                }
            });
    }
}
