//! The five workflow steps (VISION.md §6). Steps are guided but always clickable (UI.md §4).

/// One step of the measure → design → verify workflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    #[default]
    Impedance,
    Drivers,
    Prepare,
    Crossover,
    Verify,
}

impl Step {
    /// All steps in workflow order.
    pub const ALL: [Step; 5] = [
        Step::Impedance,
        Step::Drivers,
        Step::Prepare,
        Step::Crossover,
        Step::Verify,
    ];

    /// 1-based position, as shown in the tab bar and used by ⌘1–⌘5.
    pub fn number(self) -> u8 {
        match self {
            Step::Impedance => 1,
            Step::Drivers => 2,
            Step::Prepare => 3,
            Step::Crossover => 4,
            Step::Verify => 5,
        }
    }

    /// Step for a 1-based position, `None` outside 1–5.
    pub fn from_number(n: u8) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.number() == n)
    }

    /// Short title for the tab bar.
    pub fn title(self) -> &'static str {
        match self {
            Step::Impedance => "Impedance",
            Step::Drivers => "Drivers",
            Step::Prepare => "Prepare",
            Step::Crossover => "Crossover",
            Step::Verify => "Verify",
        }
    }

    /// One-line description of what happens in this step (VISION.md §6).
    pub fn summary(self) -> &'static str {
        match self {
            Step::Impedance => "Measure impedance and T/S parameters with the DATS V3.",
            Step::Drivers => "Capture woofer, midrange and tweeter responses with the UMIK-1.",
            Step::Prepare => "Merge near-field and far-field data and check the baffle step.",
            Step::Crossover => "Design, simulate and optimise the passive crossover.",
            Step::Verify => "Measure the built speaker and compare it with the simulation.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_numbered_one_to_five_in_order() {
        let numbers: Vec<u8> = Step::ALL.iter().map(|s| s.number()).collect();
        assert_eq!(numbers, vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn from_number_round_trips_and_rejects_out_of_range() {
        for step in Step::ALL {
            assert_eq!(Step::from_number(step.number()), Some(step));
        }
        assert_eq!(Step::from_number(0), None);
        assert_eq!(Step::from_number(6), None);
    }

    #[test]
    fn titles_match_ui_md() {
        let titles: Vec<&str> = Step::ALL.iter().map(|s| s.title()).collect();
        assert_eq!(
            titles,
            vec!["Impedance", "Drivers", "Prepare", "Crossover", "Verify"]
        );
    }

    #[test]
    fn workflow_starts_at_impedance() {
        assert_eq!(Step::default(), Step::Impedance);
    }
}
