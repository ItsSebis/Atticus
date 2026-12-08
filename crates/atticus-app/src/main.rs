//! Atticus: measure drivers and design a passive 3-way crossover for the Kenwood S-92 rebuild.

mod app;
mod capture;
mod crossover;
mod crossover_ui;
mod drivers;
mod drivers_ui;
mod explain;
mod impedance;
mod impedance_ui;
mod onboarding;
mod prepare;
mod prepare_ui;
mod project;
mod verify;
mod verify_ui;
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
        Box::new(|_cc| {
            let app = app::AtticusApp::starting_at(start_step());
            // `--demo-capture`: one simulated measurement (simulation engine: no sound).
            let app = if std::env::args().any(|a| a == "--demo-capture") {
                app.with_demo_capture()
            } else {
                app
            };
            // `--zma <woofer|midrange|tweeter>:<file>`: load an impedance file at startup.
            let args: Vec<String> = std::env::args().collect();
            let app = match args
                .windows(2)
                .find(|w| w[0] == "--zma")
                .and_then(|w| w[1].split_once(':'))
            {
                Some((role, file)) => app.with_zma(role, file),
                None => app,
            };
            // `--near <file>` / `--far <file>`: load FRDs into the Prepare step at startup.
            let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
            let app = app.with_merge_inputs(flag("--near"), flag("--far"));
            // `--measured <file>`: built-speaker measurement for the Verify step.
            let app = app.with_verify_measurement(flag("--measured"));
            let app = app.with_explanation(flag("--explain"));
            let app = app.with_design(flag("--design"));
            let app = match flag("--project") {
                Some(dir) => app.with_project(std::path::PathBuf::from(dir)),
                None => app,
            };
            Ok(Box::new(app))
        }),
    )
}
