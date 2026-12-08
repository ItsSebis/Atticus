//! Drivers step UI (UI.md §5 ②): devices and wiring, a checklist of woofer/mid/tweeter ×
//! Left/Right, the impulse response with gate markers, the gated response, and the primary
//! action "Measure next driver". Playback only ever starts from that button (CLAUDE.md).

use std::sync::mpsc::{Receiver, channel};

use atticus_audio::{
    CpalEngine, DeviceInfo, DeviceKind, Duplex, MockDuplex, MockPath, list_devices,
};
use atticus_dsp::{SmoothingMode, smooth};
use atticus_io::{CabinetSide, DriverRole, Frd};
use atticus_measure::TimedCapture;
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Legend, Line, LineStyle, Plot, PlotPoints, VLine};

use crate::capture::{CaptureError, capture_driver};
use crate::crossover::role_title;
use crate::drivers::{DriversState, ROLES};

/// Pseudo device id for the built-in simulation (no sound, no hardware).
pub(crate) const SIMULATION: &str = "simulation";

const COLORS: [Color32; 3] = [
    Color32::from_rgb(70, 130, 220),
    Color32::from_rgb(80, 170, 90),
    Color32::from_rgb(230, 140, 40),
];

/// Something the app has to act on.
pub enum DriversEvent {
    UseInCrossover {
        role: DriverRole,
        label: String,
        frd: Frd,
    },
}

struct Job {
    role: DriverRole,
    rx: Receiver<Result<TimedCapture, CaptureError>>,
}

pub struct DriversUi {
    pub state: DriversState,
    devices: Vec<DeviceInfo>,
    output: String,
    input: String,
    job: Option<Job>,
    message: Option<String>,
    /// Which capture the plots show.
    shown: Option<(DriverRole, CabinetSide)>,
}

impl Default for DriversUi {
    fn default() -> Self {
        let mut ui = Self {
            state: DriversState::default(),
            devices: Vec::new(),
            output: SIMULATION.into(),
            input: SIMULATION.into(),
            job: None,
            message: None,
            shown: None,
        };
        ui.refresh_devices();
        ui
    }
}

pub(crate) fn simulation_engine() -> MockDuplex {
    // Tweeter (reference, left) 2.90 ms from the mic, driver under test (right) 3.13 ms.
    MockDuplex {
        paths: vec![
            MockPath {
                delay_s: 2.90e-3,
                gain: 1.0,
            },
            MockPath {
                delay_s: 3.13e-3,
                gain: 1.0,
            },
        ],
        latency_s: 0.03,
        drift_ppm: 10.0,
    }
}

impl DriversUi {
    fn refresh_devices(&mut self) {
        match list_devices() {
            Ok(d) => {
                self.devices = d;
                // Prefer the UMIK-1 for input once it is plugged in.
                if self.input == SIMULATION
                    && let Some(u) = self
                        .devices
                        .iter()
                        .find(|d| d.kind == DeviceKind::Umik1 && d.input_channels > 0)
                {
                    self.input = u.id.clone();
                }
            }
            Err(e) => self.message = Some(format!("Could not list audio devices: {e}")),
        }
    }

    fn device_name(&self, id: &str) -> String {
        if id == SIMULATION {
            return "Simulation (no sound)".into();
        }
        self.devices
            .iter()
            .find(|d| d.id == id)
            .map_or_else(|| "(unplugged)".into(), |d| d.name.clone())
    }

    /// Whether the UMIK-1 / DATS are plugged in (for the checklist).
    pub fn has_device(&self, kind: DeviceKind) -> bool {
        self.devices.iter().any(|d| d.kind == kind)
    }

    /// Chosen output and input device ids (either may be the simulation).
    pub fn devices(&self) -> (String, String) {
        (self.output.clone(), self.input.clone())
    }

    /// One line for the status bar.
    pub fn status_line(&self) -> String {
        let has = |k| self.devices.iter().any(|d| d.kind == k);
        let dot = |b: bool| if b { "●" } else { "○" };
        format!(
            "UMIK-1 {}  DATS V3 {}  Output: {}",
            dot(has(DeviceKind::Umik1)),
            dot(has(DeviceKind::Dats)),
            self.device_name(&self.output)
        )
    }

    fn start(&mut self, ctx: &egui::Context, role: DriverRole) {
        let plan = match self.state.plan(role) {
            Ok(p) => p,
            Err(e) => {
                self.message = Some(e.to_string());
                return;
            }
        };
        let simulate = self.output == SIMULATION || self.input == SIMULATION;
        let (out, inp) = (self.output.clone(), self.input.clone());
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let engine: Box<dyn Duplex> = if simulate {
                Box::new(simulation_engine())
            } else {
                Box::new(CpalEngine)
            };
            let _ = tx.send(capture_driver(engine.as_ref(), &plan, &out, &inp));
            ctx.request_repaint();
        });
        self.job = Some(Job { role, rx });
        self.message = None;
    }

    fn poll(&mut self) {
        let Some(job) = &self.job else { return };
        let Ok(result) = job.rx.try_recv() else {
            return;
        };
        let role = job.role;
        self.job = None;
        match result {
            Ok(t) => {
                self.message = Some(format!(
                    "{} measured: clock drift {:+.1} ppm, reference after {:.1} ms.",
                    role_title(role),
                    t.drift_ppm,
                    t.reference_arrival_s * 1e3
                ));
                self.state.store(role, t);
                self.shown = Some((role, self.state.cabinet));
            }
            Err(e) => self.message = Some(format!("Measurement failed: {e}")),
        }
    }

    fn export_frd(&mut self, role: DriverRole, cabinet: CabinetSide) {
        let Some(c) = self.state.capture(role, cabinet) else {
            return;
        };
        let side = if cabinet == CabinetSide::Left {
            "left"
        } else {
            "right"
        };
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{}-{side}.frd", role_title(role).to_lowercase()))
            .add_filter("FRD", &["frd"])
            .save_file()
        else {
            return;
        };
        self.message = Some(match self.state.frd(c).map(|f| f.write(&path)) {
            Ok(Ok(())) => format!("Saved {}", path.display()),
            Ok(Err(e)) => format!("Could not save: {e}"),
            Err(e) => format!("Could not convert: {e}"),
        });
    }

    /// Developer demo (`--demo-capture`): measure the woofer with the **simulation** engine, which
    /// plays no sound and touches no hardware.
    pub fn demo_capture(&mut self) {
        let role = DriverRole::Woofer;
        match self.state.plan(role) {
            Ok(plan) => match capture_driver(&simulation_engine(), &plan, SIMULATION, SIMULATION) {
                Ok(t) => {
                    self.state.store(role, t);
                    self.shown = Some((role, self.state.cabinet));
                    self.message = Some("Demo: simulated woofer capture (no sound).".into());
                }
                Err(e) => self.message = Some(format!("Demo failed: {e}")),
            },
            Err(e) => self.message = Some(e.to_string()),
        }
    }

    // ------------------------------------------------------------------ UI

    pub fn step_panel(&mut self, ui: &mut egui::Ui) {
        self.poll();
        ui.strong("Devices");
        let outputs: Vec<(String, String)> = self
            .devices
            .iter()
            .filter(|d| d.output_channels >= 2)
            .map(|d| (d.id.clone(), d.name.clone()))
            .collect();
        let inputs: Vec<(String, String)> = self
            .devices
            .iter()
            .filter(|d| d.input_channels > 0)
            .map(|d| (d.id.clone(), d.name.clone()))
            .collect();
        for (label, list, sel) in [
            ("Output", outputs, &mut self.output),
            ("Microphone", inputs, &mut self.input),
        ] {
            let shown = if *sel == SIMULATION {
                "Simulation (no sound)".to_string()
            } else {
                list.iter()
                    .find(|(id, _)| id == sel)
                    .map_or("(unplugged)".into(), |(_, n)| n.clone())
            };
            egui::ComboBox::from_label(label)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(sel, SIMULATION.to_string(), "Simulation (no sound)");
                    for (id, name) in list {
                        ui.selectable_value(sel, id, name);
                    }
                });
        }
        if ui.small_button("Refresh devices").clicked() {
            self.refresh_devices();
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Left channel → tweeter (timing reference, with protection capacitor). Right channel → driver under test.")
                    .small(),
            );
            crate::explain::help(ui, "timing");
        });

        ui.horizontal(|ui| {
            if ui
                .button("Calibration file…")
                .on_hover_text(
                    "The UMIK-1's 0° calibration file from miniDSP (for your mic's serial number).",
                )
                .clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("UMIK-1 calibration", &["txt"])
                    .pick_file()
            {
                match atticus_io::UmikCalibration::read(&p) {
                    Ok(c) => {
                        self.message = Some(format!(
                            "Calibration loaded (serial {}, sensitivity {:.2} dB).",
                            c.serial().unwrap_or("?"),
                            c.sens_factor_db()
                        ));
                        self.state.calibration = Some(c);
                    }
                    Err(e) => {
                        self.message = Some(format!("Could not read the calibration file: {e}"))
                    }
                }
            }
            match self.state.calibration.as_ref().and_then(|c| c.serial()) {
                Some(s) => ui.label(format!("UMIK-1 {s}")),
                None => ui.weak("no calibration"),
            };
        });
        ui.horizontal(|ui| {
            let mut on = self.state.protection_cap_uf.is_some();
            ui.checkbox(&mut on, "Tweeter protection cap")
                .on_hover_text("Value of the series capacitor in front of the tweeter while measuring. Its effect is removed from the tweeter's response (with the tweeter's impedance from step 1 if loaded, else Re = 3.2 Ω).");
            let mut uf = self.state.protection_cap_uf.unwrap_or(100.0);
            ui.add_enabled(on, egui::DragValue::new(&mut uf).range(1.0..=1000.0).speed(0.5).suffix(" µF"));
            self.state.protection_cap_uf = on.then_some(uf);
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.strong("Cabinet");
            ui.selectable_value(&mut self.state.cabinet, CabinetSide::Left, "Left");
            ui.selectable_value(&mut self.state.cabinet, CabinetSide::Right, "Right");
        });
        ui.horizontal(|ui| {
            ui.label("Sweep");
            ui.add(
                egui::DragValue::new(&mut self.state.sweep_s)
                    .range(2.0..=20.0)
                    .suffix(" s"),
            );
            ui.label("at −30 dBFS");
        });

        ui.add_space(8.0);
        ui.label(
            RichText::new("Don't move the microphone (or the tweeter) between drivers: the timing reference depends on it.")
                .color(ui.visuals().warn_fg_color)
                .strong(),
        );

        ui.add_space(8.0);
        let next = self.state.next_to_measure();
        if let Some(role) = next {
            let i = ROLES.iter().position(|r| *r == role).unwrap_or(0);
            ui.horizontal(|ui| {
                ui.label(format!("{} sweep", role_title(role)));
                let (f1, f2) = &mut self.state.ranges_hz[i];
                ui.add(egui::DragValue::new(f1).range(5.0..=10_000.0).suffix(" Hz"));
                ui.label("–");
                ui.add(
                    egui::DragValue::new(f2)
                        .range(1000.0..=22_000.0)
                        .suffix(" Hz"),
                );
            });
            if role == DriverRole::Tweeter {
                ui.checkbox(
                    &mut self.state.tweeter_override,
                    "Allow tweeter sweep below 2 kHz",
                );
                if self.state.tweeter_override {
                    ui.colored_label(
                        Color32::from_rgb(220, 60, 60),
                        "Only with a series protection capacitor in front of the tweeter!",
                    );
                }
            }
        }

        ui.add_space(8.0);
        if self.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Measuring… keep quiet.");
            });
        } else if let Some(role) = next {
            let text = format!(
                "Measure {} ({})",
                role_title(role).to_lowercase(),
                cabinet_name(self.state.cabinet)
            );
            if ui
                .add(
                    egui::Button::new(RichText::new(text).strong())
                        .min_size(egui::vec2(200.0, 32.0)),
                )
                .clicked()
            {
                let ctx = ui.ctx().clone();
                self.start(&ctx, role);
            }
        } else {
            ui.label(format!(
                "All drivers of the {} cabinet are measured.",
                cabinet_name(self.state.cabinet)
            ));
        }
        if let Some(m) = &self.message {
            ui.add_space(8.0);
            ui.label(RichText::new(m).italics());
        }
    }

    /// Main area. Returns an event for the app (e.g. "use this FRD in the crossover").
    pub fn main_area(&mut self, ui: &mut egui::Ui) -> Option<DriversEvent> {
        let mut event = None;
        egui::Panel::bottom("checklist")
            .resizable(false)
            .show(ui, |ui| {
                event = self.checklist(ui);
            });
        egui::CentralPanel::default().show(ui, |ui| self.plots(ui));
        event
    }

    fn checklist(&mut self, ui: &mut egui::Ui) -> Option<DriversEvent> {
        let mut event = None;
        let mut action: Option<(DriverRole, CabinetSide, u8)> = None;
        egui::Grid::new("checklist")
            .num_columns(4)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Driver");
                    crate::explain::help(ui, "drift");
                });
                ui.strong("Left");
                ui.strong("Right");
                ui.end_row();
                for (i, role) in ROLES.into_iter().enumerate() {
                    ui.colored_label(COLORS[i], role_title(role));
                    for cab in [CabinetSide::Left, CabinetSide::Right] {
                        ui.horizontal(|ui| match self.state.capture(role, cab) {
                            Some(c) => {
                                let sel = self.shown == Some((role, cab));
                                if ui
                                    .selectable_label(
                                        sel,
                                        format!("✓ {:+.1} ppm", c.timed.drift_ppm),
                                    )
                                    .clicked()
                                {
                                    action = Some((role, cab, 0));
                                }
                                if ui.small_button("Use in crossover").clicked() {
                                    action = Some((role, cab, 1));
                                }
                                if ui
                                    .small_button("FRD…")
                                    .on_hover_text("Export the gated response")
                                    .clicked()
                                {
                                    action = Some((role, cab, 2));
                                }
                                if self.job.is_none()
                                    && cab == self.state.cabinet
                                    && ui.small_button("Re-measure").clicked()
                                {
                                    action = Some((role, cab, 3));
                                }
                            }
                            None => {
                                ui.weak("—");
                            }
                        });
                    }
                    ui.end_row();
                }
            });
        match action {
            Some((role, cab, 0)) => self.shown = Some((role, cab)),
            Some((role, cab, 1)) => {
                if let Some(c) = self.state.capture(role, cab) {
                    match self.state.frd(c) {
                        Ok(frd) => {
                            let label = format!(
                                "measured {} ({})",
                                role_title(role).to_lowercase(),
                                cabinet_name(cab)
                            );
                            self.message = Some(format!(
                                "{label} sent to the crossover. Save it as FRD to keep it."
                            ));
                            event = Some(DriversEvent::UseInCrossover { role, label, frd });
                        }
                        Err(e) => self.message = Some(format!("Could not convert: {e}")),
                    }
                }
            }
            Some((role, cab, 2)) => self.export_frd(role, cab),
            Some((role, _, 3)) => {
                let ctx = ui.ctx().clone();
                self.start(&ctx, role);
            }
            _ => {}
        }
        event
    }

    fn plots(&mut self, ui: &mut egui::Ui) {
        let shown = self
            .shown
            .and_then(|(r, c)| self.state.capture(r, c))
            .cloned();
        let Some(c) = shown else {
            ui.centered_and_justified(|ui| {
                ui.weak("Measure a driver to see its impulse response here.");
            });
            return;
        };
        let gate = &mut self.state.gate;
        ui.horizontal(|ui| {
            ui.strong(format!(
                "{} ({})",
                role_title(c.role),
                cabinet_name(c.cabinet)
            ));
            ui.separator();
            ui.label("Gate");
            crate::explain::help(ui, "gate");
            ui.add(
                egui::DragValue::new(&mut gate.start_ms)
                    .range(-20.0..=0.0)
                    .speed(0.05)
                    .suffix(" ms"),
            );
            ui.label("to");
            ui.add(
                egui::DragValue::new(&mut gate.end_ms)
                    .range(1.0..=200.0)
                    .speed(0.05)
                    .suffix(" ms"),
            );
            ui.label("taper");
            ui.add(
                egui::DragValue::new(&mut gate.taper_ms)
                    .range(0.0..=5.0)
                    .speed(0.02)
                    .suffix(" ms"),
            );
            ui.weak(format!("valid above {:.0} Hz", gate.lowest_valid_hz()));
        });
        let gate = *gate;
        let ir = &c.timed.ir;
        let fs = ir.sample_rate_hz;
        let h = ui.available_height();
        Plot::new("ir")
            .height(h * 0.45)
            .x_axis_label("ms after reference")
            .legend(Legend::default())
            .show(ui, |p| {
                let pts: PlotPoints = ir
                    .samples
                    .iter()
                    .enumerate()
                    .map(|(i, v)| [(i as f64 - ir.t0_index as f64) / fs * 1e3, *v])
                    .filter(|[t, _]| *t <= gate.end_ms * 4.0)
                    .collect();
                p.line(
                    Line::new("Impulse response", pts)
                        .color(COLORS[ROLES.iter().position(|r| *r == c.role).unwrap_or(0)]),
                );
                for (name, x) in [("gate start", gate.start_ms), ("gate end", gate.end_ms)] {
                    p.vline(
                        VLine::new(name, x)
                            .color(Color32::from_rgb(200, 60, 60))
                            .style(LineStyle::dashed_dense()),
                    );
                }
            });
        ui.add_space(4.0);
        match self.state.response(&c) {
            Ok(r) => {
                let r = smooth(&r, 6, SmoothingMode::Power).unwrap_or(r);
                // Fixed 50 dB window (UI.md §6): top 10 dB above the median level.
                let mut sorted = r.magnitude_db();
                sorted.sort_by(f64::total_cmp);
                let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
                Plot::new("fr")
                    .include_y(median - 40.0)
                    .include_y(median + 10.0)
                    .height(ui.available_height())
                    .x_grid_spacer(crate::crossover_ui::log_freq_marks)
                    .x_axis_formatter(crate::crossover_ui::freq_label)
                    .y_axis_label("dB")
                    .show(ui, |p| {
                        let pts: PlotPoints = r
                            .freqs
                            .iter()
                            .zip(r.magnitude_db())
                            .map(|(f, d)| [f.log10(), d])
                            .collect();
                        let color = COLORS[ROLES.iter().position(|r| *r == c.role).unwrap_or(0)];
                        p.line(Line::new("Gated response (1/6 oct)", pts).color(color));
                    });
            }
            Err(e) => {
                ui.label(format!("No response: {e}"));
            }
        }
    }
}

fn cabinet_name(c: CabinetSide) -> &'static str {
    match c {
        CabinetSide::Left => "left",
        CabinetSide::Right => "right",
    }
}
