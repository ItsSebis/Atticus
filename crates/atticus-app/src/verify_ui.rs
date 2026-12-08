//! Verify step UI (UI.md §5 ⑤): measured built speaker over the simulation, difference curve,
//! pass/fail line for ±1.5 dB, 200 Hz–15 kHz, per cabinet.

use std::sync::mpsc::{Receiver, channel};

use atticus_audio::{CpalEngine, Duplex};
use atticus_dsp::LogSweep;
use atticus_io::{CabinetSide, Frd};
use atticus_measure::CapturePlan;
use atticus_xover::SimResult;
use eframe::egui::{self, Color32, RichText};
use egui_plot::{HLine, Legend, Line, LineStyle, Plot, PlotPoints, VLine};

use crate::capture::{CaptureError, capture_driver};
use crate::crossover_ui::{freq_label, log_freq_marks};
use crate::drivers::{DriverCapture, Gate};
use crate::drivers_ui::{SIMULATION, simulation_engine};
use crate::verify::{BAND_HZ, TOLERANCE_DB, VerifyState};

const MEASURED: Color32 = Color32::from_rgb(70, 130, 220);
const PASS: Color32 = Color32::from_rgb(80, 170, 90);
const FAIL: Color32 = Color32::from_rgb(220, 60, 60);

#[derive(Default)]
pub struct VerifyUi {
    pub state: VerifyState,
    job: Option<Receiver<Result<Frd, String>>>,
    message: Option<String>,
}

/// Capture the whole speaker on the left channel; reference and measurement both play through
/// it (the crossover protects the tweeter). Returns the gated response as FRD.
fn measure_built(output: &str, input: &str, gate: Gate) -> Result<Frd, String> {
    let sweep = LogSweep::new(20.0, 20_000.0, 5.0, 48_000.0).map_err(|e| e.to_string())?;
    let mut plan = CapturePlan::new(sweep);
    plan.measurement_channel = plan.reference_channel;
    let simulate = output == SIMULATION || input == SIMULATION;
    let engine: Box<dyn Duplex> = if simulate {
        Box::new(simulation_engine())
    } else {
        Box::new(CpalEngine)
    };
    let timed = capture_driver(engine.as_ref(), &plan, output, input)
        .map_err(|e: CaptureError| e.to_string())?;
    let cap = DriverCapture {
        role: atticus_io::DriverRole::Woofer,
        cabinet: CabinetSide::Left,
        f1_hz: 20.0,
        f2_hz: 20_000.0,
        timed,
    };
    cap.to_frd(&gate).map_err(|e| e.to_string())
}

impl VerifyUi {
    fn poll(&mut self) {
        let Some(rx) = &self.job else { return };
        let Ok(r) = rx.try_recv() else { return };
        self.job = None;
        match r {
            Ok(frd) => {
                self.state
                    .set_measured("measured built speaker".into(), frd);
                self.message = Some("Built speaker measured.".into());
            }
            Err(e) => self.message = Some(format!("Measurement failed: {e}")),
        }
    }

    pub fn step_panel(
        &mut self,
        ui: &mut egui::Ui,
        devices: (String, String),
        gate: Gate,
        sim: Option<&SimResult>,
    ) {
        self.poll();
        ui.label("Measure the finished speaker from the same mic position as the drivers and compare it with the simulation.");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.strong("Cabinet");
            ui.selectable_value(&mut self.state.cabinet, CabinetSide::Left, "Left");
            ui.selectable_value(&mut self.state.cabinet, CabinetSide::Right, "Right");
        });
        ui.label(
            RichText::new("Connect the speaker's terminals to the left amplifier channel.").small(),
        );
        ui.add_space(8.0);
        if self.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Measuring… keep quiet.");
            });
        } else if ui
            .add(
                egui::Button::new(RichText::new("Measure built speaker").strong())
                    .min_size(egui::vec2(200.0, 32.0)),
            )
            .on_hover_text("20 Hz–20 kHz sweep at −30 dBFS through the speaker and its crossover.")
            .clicked()
        {
            let (tx, rx) = channel();
            let ctx = ui.ctx().clone();
            let (out, inp) = devices;
            std::thread::spawn(move || {
                let _ = tx.send(measure_built(&out, &inp, gate));
                ctx.request_repaint();
            });
            self.job = Some(rx);
            self.message = None;
        }
        if ui.button("Import measured FRD…").clicked()
            && let Some(p) = rfd::FileDialog::new()
                .add_filter("FRD", &["frd", "txt"])
                .pick_file()
        {
            match Frd::read(&p) {
                Ok(f) => self.state.set_measured(
                    p.file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                    f,
                ),
                Err(e) => self.message = Some(format!("Could not read the file: {e}")),
            }
        }
        ui.add_space(8.0);
        ui.checkbox(&mut self.state.align_level, "Align level before comparing")
            .on_hover_text("Removes the average level difference in the band: amplifier gain and mic sensitivity rarely match the simulation's 2.83 V.");

        ui.add_space(12.0);
        match (sim, self.state.measured()) {
            (None, _) => {
                ui.label("No crossover simulation yet (step 4).");
            }
            (_, None) => {
                ui.label("No measurement for this cabinet yet.");
            }
            (Some(sim), Some((label, _))) => {
                if let Some(c) = self.state.compare(&sim.freqs, &sim.sum) {
                    ui.label(format!("Measured: {label}"));
                    let (text, color) = if c.passes() {
                        ("PASS", PASS)
                    } else {
                        ("FAIL", FAIL)
                    };
                    ui.label(RichText::new(text).size(28.0).strong().color(color));
                    ui.label(format!(
                        "Largest deviation {:.2} dB at {:.0} Hz (limit ±{TOLERANCE_DB} dB, {:.0} Hz–{:.0} kHz, 1/6 oct).",
                        c.max_deviation_db,
                        c.max_deviation_hz,
                        BAND_HZ.0,
                        BAND_HZ.1 / 1000.0
                    ));
                    if self.state.align_level {
                        ui.label(format!("Level aligned by {:+.2} dB.", -c.level_offset_db));
                    }
                }
            }
        }
        if let Some(m) = &self.message {
            ui.add_space(8.0);
            ui.label(RichText::new(m).italics());
        }
    }

    pub fn main_area(&mut self, ui: &mut egui::Ui, sim: Option<&SimResult>) {
        let Some(c) = sim.and_then(|s| self.state.compare(&s.freqs, &s.sum)) else {
            ui.centered_and_justified(|ui| {
                ui.weak(
                    "Needs a crossover simulation (step 4) and a measurement of the built speaker.",
                );
            });
            return;
        };
        let pts = |v: &[f64]| -> PlotPoints<'static> {
            c.freqs
                .iter()
                .zip(v)
                .map(|(f, d)| [f.log10(), *d])
                .collect()
        };
        let band = [BAND_HZ.0.log10(), BAND_HZ.1.log10()];
        let sim_color = ui.visuals().strong_text_color();
        let h = ui.available_height();
        // Fixed 50 dB window around the simulated level (UI.md §6).
        let mut sorted = c.simulated_db.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        Plot::new("verify")
            .height(h * 0.62)
            .include_y(median - 40.0)
            .include_y(median + 10.0)
            .legend(Legend::default())
            .x_grid_spacer(log_freq_marks)
            .x_axis_formatter(freq_label)
            .y_axis_label("dB")
            .show(ui, |p| {
                p.line(
                    Line::new("simulated", pts(&c.simulated_db))
                        .color(sim_color)
                        .style(LineStyle::dashed_loose()),
                );
                p.line(
                    Line::new("measured", pts(&c.measured_db))
                        .color(MEASURED)
                        .width(2.0),
                );
                for x in band {
                    p.vline(
                        VLine::new("band", x)
                            .color(Color32::GRAY)
                            .style(LineStyle::dashed_dense()),
                    );
                }
            });
        ui.add_space(4.0);
        let color = if c.passes() { PASS } else { FAIL };
        Plot::new("difference")
            .height(ui.available_height())
            .legend(Legend::default())
            .x_grid_spacer(log_freq_marks)
            .x_axis_formatter(freq_label)
            .include_y(-4.0)
            .include_y(4.0)
            .y_axis_label("dB")
            .show(ui, |p| {
                p.line(Line::new("measured − simulated", pts(&c.difference_db)).color(color));
                for y in [-TOLERANCE_DB, TOLERANCE_DB] {
                    p.hline(
                        HLine::new("±1.5 dB", y)
                            .color(Color32::GRAY)
                            .style(LineStyle::dashed_dense()),
                    );
                }
                for x in band {
                    p.vline(
                        VLine::new("band", x)
                            .color(Color32::GRAY)
                            .style(LineStyle::dashed_dense()),
                    );
                }
            });
    }
}
