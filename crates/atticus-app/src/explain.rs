//! In-app explanations (UI.md §7, VISION.md principle 5): a small "?" next to a concept opens a
//! short, practical explanation in the side panel. Details live in docs/measuring.md.

use eframe::egui;

/// (key, title, text). Short and practical, written for a curious non-expert.
pub const TOPICS: &[(&str, &str, &str)] = &[
    (
        "gate",
        "Gating",
        "A room adds reflections a few milliseconds after the direct sound. The gate keeps only \
         the first part of the impulse response, before the first reflection (≈ 5 ms in your \
         room). Shorter gate = cleaner but less low-frequency detail: a gate of T seconds can \
         only resolve frequencies above about 1/T. Below that, use the near-field merge.",
    ),
    (
        "timing",
        "Timing reference",
        "The microphone and the amplifier output run on different clocks, so Atticus cannot know \
         exactly when the sound left the speaker. Each capture therefore plays a short sweep \
         through the tweeter (left channel) before and after the real sweep. The tweeter's \
         arrival becomes time zero for every driver, so their relative timing (phase) is \
         comparable. Don't move the mic or the tweeter between drivers.",
    ),
    (
        "drift",
        "Clock drift",
        "Two USB clocks never run at exactly the same speed; a few parts per million (ppm) is \
         normal. Over a 6 s capture, 20 ppm is 120 µs, enough to spoil phase. The two \
         reference sweeps show the drift, and the recording is corrected before analysis.",
    ),
    (
        "nearfield",
        "Near-field measurement",
        "With the mic almost touching the woofer's dust cap (≈ 5 mm), the room is far quieter \
         than the woofer, so the low end is measured cleanly without a gate. It is only valid \
         at low frequencies (roughly where the wavelength is much larger than the cone).",
    ),
    (
        "merge",
        "Near/far merge",
        "The near-field is good at low frequencies, the gated far-field above the gate limit. \
         Atticus scales the near-field to the far-field distance, adds the baffle step, matches \
         the levels where both are valid and crossfades. Pick a merge frequency where both \
         curves look trustworthy (here ≈ 250–400 Hz).",
    ),
    (
        "baffle",
        "Baffle step",
        "At high frequencies a speaker radiates forward only (half space). At low frequencies the \
         sound wraps around the cabinet into all directions, so the forward level drops by up \
         to 6 dB. The transition is around 115 / baffle width (≈ 424 Hz for the S-92). Near the \
         back wall less is lost, which is why the design compensates only ≈ 3 dB.",
    ),
    (
        "minphase",
        "Minimum phase",
        "For most drivers the phase follows from the magnitude curve (minimum phase). Atticus \
         uses this to rebuild the phase where a measurement cannot provide it (below the merge), \
         and adds back the real flight delay so drivers still line up in time.",
    ),
    (
        "ts",
        "Thiele–Small parameters",
        "Re: coil DC resistance. Fs: free-air resonance. Qms/Qes: mechanical and electrical \
         damping at Fs; Qts combines them (lower = tighter bass). Vas: air volume as springy \
         as the suspension. Mms: moving mass. BL: motor strength. Atticus fits them to the \
         impedance curve; Mms and Vas need the added-mass step.",
    ),
    (
        "addedmass",
        "Added mass",
        "Fix a known mass (coins, modelling clay) to the cone and measure the impedance again. \
         Fs drops; from how much, Atticus gets the moving mass Mms, and with the cone area Sd \
         also Vas and BL. 10–20 g is typical for an 8\" woofer.",
    ),
    (
        "zobel",
        "Zobel network",
        "A voice coil's impedance rises with frequency (its inductance). A resistor plus \
         capacitor across the driver cancels that rise, so a passive filter sees a near-constant \
         load and behaves as designed.",
    ),
    (
        "lr4",
        "LR4 target",
        "Linkwitz–Riley 4th order: each driver falls at 24 dB/octave around the crossover and is \
         6 dB down there; the two outputs are in phase and sum flat. The target applies to the \
         acoustic output (driver + filter), not just the electrical filter.",
    ),
    (
        "offset",
        "Acoustic offset",
        "Drivers sit at different depths (a woofer's acoustic centre is behind the tweeter's), so \
         their sound arrives at slightly different times. Measured with the timing reference \
         this is already in the data; enter an offset only for data measured without it.",
    ),
    (
        "snap",
        "Snapping to real parts",
        "The optimiser finds exact values (e.g. 2.37 mH); shops sell fixed ones (2.2 or 2.7 mH) \
         with real coil resistance. Snapping picks the nearest real part; re-optimising while \
         snapping lets the remaining parts make up for each rounding.",
    ),
    (
        "smoothing",
        "Smoothing",
        "1/6 octave smoothing averages the power over a sixth of an octave around each point. It \
         hides fine ripple that ears don't follow and makes trends visible. It is for display; \
         the simulator always uses the unsmoothed data.",
    ),
];

fn id() -> egui::Id {
    egui::Id::unique("atticus_help_topic")
}

/// The open explanation, if any.
pub fn current(ctx: &egui::Context) -> Option<&'static str> {
    ctx.data(|d| d.get_temp::<&'static str>(id()))
}

pub fn close(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<&'static str>(id()));
}

/// A small "?" that opens the explanation for `key` in the side panel.
pub fn help(ui: &mut egui::Ui, key: &'static str) {
    let title = TOPICS.iter().find(|t| t.0 == key).map_or("", |t| t.1);
    if ui
        .small_button("?")
        .on_hover_text(format!("Explain: {title}"))
        .clicked()
    {
        ui.ctx().data_mut(|d| d.insert_temp(id(), key));
    }
}

/// Open the explanation for `key` (if it exists).
pub fn open(ctx: &egui::Context, key: &str) {
    if let Some(t) = TOPICS.iter().find(|t| t.0 == key) {
        ctx.data_mut(|d| d.insert_temp(id(), t.0));
    }
}

/// Title and text for `key`.
pub fn topic(key: &str) -> Option<(&'static str, &'static str)> {
    TOPICS.iter().find(|t| t.0 == key).map(|t| (t.1, t.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topics_are_unique_short_and_non_empty() {
        let mut keys: Vec<_> = TOPICS.iter().map(|t| t.0).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), TOPICS.len(), "duplicate key");
        for (k, title, text) in TOPICS {
            assert!(!title.is_empty() && !text.is_empty(), "{k}");
            // UI.md §7: short and practical. ≈ 90 words max.
            assert!(text.split_whitespace().count() <= 90, "{k} is too long");
        }
    }

    #[test]
    fn every_help_key_used_in_the_ui_exists() {
        let sources = [
            include_str!("drivers_ui.rs"),
            include_str!("prepare_ui.rs"),
            include_str!("impedance_ui.rs"),
            include_str!("crossover_ui.rs"),
        ];
        for src in sources {
            for part in src.split("help(ui, \"").skip(1) {
                let key = part.split('"').next().unwrap_or("");
                assert!(topic(key).is_some(), "unknown help key {key}");
            }
        }
    }
}
