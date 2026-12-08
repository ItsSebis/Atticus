//! Atticus: measure drivers and design a passive 3-way crossover for the Kenwood S-92 rebuild.

mod app;
mod workflow;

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
        Box::new(|_cc| Ok(Box::<app::AtticusApp>::default())),
    )
}
