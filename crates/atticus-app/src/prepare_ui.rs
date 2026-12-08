//! Prepare step UI (UI.md §5 ③): near-field and far-field overlay with the merge marker (click
//! the plot to move it), baffle-step preview, and "Accept merged response".

use std::path::PathBuf;

use atticus_io::{CabinetSide, DriverRole, Frd};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Legend, Line, LineStyle, Plot, PlotPoints, VLine};

use crate::crossover_ui::{freq_label, log_freq_marks};
use crate::drivers::DriversState;
use crate::prepare::{PrepareState, Source};

const WOOFER: Color32 = Color32::from_rgb(70, 130, 220);
const NEAR: Color32 = Color32::from_rgb(150, 110, 220);
const MARK: Color32 = Color32::from_rgb(200, 60, 60);

/// Something the app has to act on.
pub enum PrepareEvent {
    UseInCrossover { label: String, frd: Frd },
}

#[derive(Default)]
pub struct PrepareUi {
    pub state: PrepareState,
    message: Option<String>,
}

fn file_label(p: &std::path::Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl PrepareUi {
    /// Load an FRD as near-field (`near`) or far-field.
    pub fn load(&mut self, path: PathBuf, near: bool) {
        match Frd::read(&path) {
            Ok(frd) => {
                let src = Source {
                    label: file_label(&path),
                    frd,
                };
                if near {
                    self.state.near = Some(src);
                } else {
                    self.state.far = Some(src);
                }
                self.state.accepted = None;
                self.message = None;
            }
            Err(e) => self.message = Some(format!("Could not read {}: {e}", file_label(&path))),
        }
    }

    pub fn step_panel(
        &mut self,
        ui: &mut egui::Ui,
        drivers: &DriversState,
    ) -> Option<PrepareEvent> {
        let mut event = None;
        ui.label("Merge the woofer's near-field measurement (good at low frequencies) with the gated far-field one (good above the gate limit).");
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.strong("Near-field (mic ≈ 5 mm from the dust cap)");
            crate::explain::help(ui, "nearfield");
        });
        ui.horizontal(|ui| {
            if ui.button("Import FRD…").clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("FRD", &["frd", "txt"])
                    .pick_file()
            {
                self.load(p, true);
            }
            ui.label(
                self.state
                    .near
                    .as_ref()
                    .map_or("—".into(), |s| s.label.clone()),
            );
        });
        ui.strong("Far-field (gated)");
        ui.horizontal(|ui| {
            if ui.button("Import FRD…").clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("FRD", &["frd", "txt"])
                    .pick_file()
            {
                self.load(p, false);
            }
            ui.label(
                self.state
                    .far
                    .as_ref()
                    .map_or("—".into(), |s| s.label.clone()),
            );
        });
        for cab in [CabinetSide::Left, CabinetSide::Right] {
            if let Some(c) = drivers.capture(DriverRole::Woofer, cab) {
                let side = if cab == CabinetSide::Left {
                    "left"
                } else {
                    "right"
                };
                if ui
                    .small_button(format!("Use measured woofer ({side}) as far-field"))
                    .clicked()
                {
                    match c.to_frd(&drivers.gate) {
                        Ok(frd) => {
                            self.state.far = Some(Source {
                                label: format!("measured woofer ({side})"),
                                frd,
                            });
                            self.state.accepted = None;
                        }
                        Err(e) => self.message = Some(format!("Could not convert: {e}")),
                    }
                }
            }
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.strong("Merge");
            crate::explain::help(ui, "merge");
            crate::explain::help(ui, "baffle");
        });
        let s = &mut self.state;
        let before = (
            s.merge_hz,
            s.width_octaves,
            s.sd_cm2,
            s.distance_m,
            s.baffle_width_mm,
        );
        egui::Grid::new("merge").num_columns(2).show(ui, |ui| {
            ui.label("Merge at");
            ui.add(egui::DragValue::new(&mut s.merge_hz).range(50.0..=2000.0).speed(1.0).suffix(" Hz"))
                .on_hover_text("Or click the plot. Choose a frequency where both curves are valid.");
            ui.end_row();
            ui.label("Crossfade");
            ui.add(egui::DragValue::new(&mut s.width_octaves).range(0.1..=2.0).speed(0.01).suffix(" oct"));
            ui.end_row();
            ui.label("Cone area Sd").on_hover_text("Scales the near-field to the far-field distance (Keele: a / 2r).");
            ui.add(egui::DragValue::new(&mut s.sd_cm2).range(10.0..=2000.0).speed(1.0).suffix(" cm²"));
            ui.end_row();
            ui.label("Far-field distance");
            ui.add(egui::DragValue::new(&mut s.distance_m).range(0.2..=5.0).speed(0.01).suffix(" m"));
            ui.end_row();
            let mut bsc = s.baffle_width_mm.is_some();
            ui.checkbox(&mut bsc, "Baffle step").on_hover_text(
                "The near-field sees half space; at 1 m the low end radiates into full space and drops 6 dB. Simple model, no diffraction ripple.",
            );
            let mut w = s.baffle_width_mm.unwrap_or(271.0);
            ui.add_enabled(bsc, egui::DragValue::new(&mut w).range(100.0..=1000.0).suffix(" mm wide"));
            s.baffle_width_mm = bsc.then_some(w);
            ui.end_row();
        });
        if before
            != (
                s.merge_hz,
                s.width_octaves,
                s.sd_cm2,
                s.distance_m,
                s.baffle_width_mm,
            )
        {
            s.accepted = None;
        }
        if let Ok(m) = self.state.merged() {
            ui.label(format!(
                "Level match {:+.2} dB · flight delay {:.3} ms",
                m.level_offset_db,
                m.delay_s * 1e3
            ));
        }

        ui.add_space(8.0);
        let ready = self.state.near.is_some() && self.state.far.is_some();
        if ui
            .add_enabled(
                ready,
                egui::Button::new(RichText::new("Accept merged response").strong())
                    .min_size(egui::vec2(200.0, 32.0)),
            )
            .clicked()
        {
            self.message = Some(match self.state.accept() {
                Ok(_) => "Merged response accepted.".into(),
                Err(e) => format!("Cannot merge: {e}"),
            });
        }
        if let Some(frd) = self.state.accepted.clone() {
            ui.horizontal(|ui| {
                if ui.button("Use in crossover (woofer)").clicked() {
                    event = Some(PrepareEvent::UseInCrossover {
                        label: "merged woofer".into(),
                        frd: frd.clone(),
                    });
                    self.message =
                        Some("Merged woofer sent to the crossover. Export it to keep it.".into());
                }
                if ui.button("Export FRD…").clicked()
                    && let Some(p) = rfd::FileDialog::new()
                        .set_file_name("woofer-merged.frd")
                        .add_filter("FRD", &["frd"])
                        .save_file()
                {
                    self.message = Some(match frd.write(&p) {
                        Ok(()) => format!("Saved {}", p.display()),
                        Err(e) => format!("Could not save: {e}"),
                    });
                }
            });
        }
        ui.add_space(4.0);
        ui.weak("Not yet: adding the port's near-field (the S-92 has a rear port).");
        if let Some(m) = &self.message {
            ui.add_space(8.0);
            ui.label(RichText::new(m).italics());
        }
        event
    }

    pub fn main_area(&mut self, ui: &mut egui::Ui) {
        let merged = self.state.merged().ok();
        let s = self.state.settings();
        let half = 2f64.powf(s.width_octaves / 2.0);
        let h = ui.available_height();
        let mut clicked_hz = None;
        Plot::new("merge")
            .height(h * 0.68)
            .legend(Legend::default())
            .x_grid_spacer(log_freq_marks)
            .x_axis_formatter(freq_label)
            .include_x(10f64.log10())
            .include_x(20_000f64.log10())
            .y_axis_label("dB")
            .show(ui, |p| {
                if let Some(far) = &self.state.far {
                    let pts: PlotPoints = far
                        .frd
                        .freq_hz()
                        .iter()
                        .zip(far.frd.spl_db())
                        .map(|(f, d)| [f.log10(), *d])
                        .collect();
                    p.line(
                        Line::new("far-field (gated)", pts)
                            .color(WOOFER)
                            .style(LineStyle::dashed_loose()),
                    );
                }
                if let Some(near) = self
                    .state
                    .scaled_near(merged.as_ref().map_or(0.0, |m| m.level_offset_db))
                {
                    let pts: PlotPoints = near
                        .freqs
                        .iter()
                        .zip(near.magnitude_db())
                        .map(|(f, d)| [f.log10(), d])
                        .collect();
                    p.line(
                        Line::new("near-field (scaled)", pts)
                            .color(NEAR)
                            .style(LineStyle::dashed_loose()),
                    );
                }
                if let Some(m) = &merged {
                    let pts: PlotPoints = m
                        .response
                        .freqs
                        .iter()
                        .zip(m.response.magnitude_db())
                        .map(|(f, d)| [f.log10(), d])
                        .collect();
                    p.line(Line::new("merged", pts).color(WOOFER).width(2.5));
                }
                p.vline(VLine::new("merge", s.merge_hz.log10()).color(MARK));
                for x in [s.merge_hz / half, s.merge_hz * half] {
                    p.vline(
                        VLine::new("crossfade", x.log10())
                            .color(MARK)
                            .style(LineStyle::dashed_dense()),
                    );
                }
                if p.response().clicked() {
                    clicked_hz = p.pointer_coordinate().map(|c| 10f64.powf(c.x));
                }
            });
        if let Some(f) = clicked_hz {
            self.state.merge_hz = f.clamp(50.0, 2000.0).round();
            self.state.accepted = None;
        }
        ui.add_space(4.0);
        // Baffle-step preview.
        Plot::new("bsc")
            .height(ui.available_height())
            .legend(Legend::default())
            .x_grid_spacer(log_freq_marks)
            .x_axis_formatter(freq_label)
            .include_x(10f64.log10())
            .include_x(20_000f64.log10())
            .include_y(-7.0)
            .include_y(1.0)
            .y_axis_label("dB")
            .show(ui, |p| {
                if let Some(w) = s.baffle_width_m {
                    let pts: PlotPoints = atticus_dsp::log_grid(10.0, 20_000.0, 24)
                        .iter()
                        .map(|&f| {
                            [
                                f.log10(),
                                20.0 * atticus_measure::baffle_step(f, w).norm().log10(),
                            ]
                        })
                        .collect();
                    p.line(
                        Line::new(
                            format!(
                                "baffle step, {:.0} mm baffle (−3 dB at {:.0} Hz)",
                                w * 1000.0,
                                atticus_measure::baffle_step_f3_hz(w)
                            ),
                            pts,
                        )
                        .color(NEAR),
                    );
                }
            });
    }
}
