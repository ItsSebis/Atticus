//! Atticus: measure drivers and design a passive 3-way crossover for the Kenwood S-92 rebuild.

mod app;
#[allow(dead_code)] // wired into the Drivers step next
mod capture;
mod crossover;
mod crossover_ui;
mod workflow;

/// `--step N` (1–5) opens that workflow step directly.
fn start_step() -> workflow::Step {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|w| w[0] == "--step")
        .and_then(|w| w[1].parse().ok())
        .and_then(workflow::Step::from_number)
        .unwrap_or_default()
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Atticus")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Atticus",
        options,
        Box::new(|_cc| Ok(Box::new(app::AtticusApp::starting_at(start_step())))),
    )
}
