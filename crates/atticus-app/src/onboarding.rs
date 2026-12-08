//! First-run checklist (PLAN.md Phase 9): devices, calibration, DATS, safety. Automatic checks
//! where Atticus can see the answer; ticks for what only the user knows.

/// What only the user can confirm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ticks {
    pub protection_cap: bool,
    pub volume_low: bool,
    pub wiring: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Done,
    Todo,
    /// Not possible yet in Atticus; the text says why.
    NotYet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub label: &'static str,
    pub status: Status,
    pub hint: &'static str,
}

/// The checklist for the current situation.
pub fn items(umik: bool, dats: bool, calibration: bool, t: Ticks) -> Vec<Item> {
    let s = |b: bool| if b { Status::Done } else { Status::Todo };
    vec![
        Item {
            label: "UMIK-1 plugged in",
            status: s(umik),
            hint: "Shows up as an input device; Atticus selects it.",
        },
        Item {
            label: "UMIK-1 calibration file loaded",
            status: s(calibration),
            hint: "Download the 0° file for your mic's serial number from miniDSP; load it in step 2.",
        },
        Item {
            label: "DATS V3 plugged in",
            status: s(dats),
            hint: "Shows up as \"USB Audio Codec\".",
        },
        Item {
            label: "DATS V3 calibrated",
            status: Status::NotYet,
            hint: "Needs the discovery procedure in docs/dats-v3.md first; import ZMAs until then.",
        },
        Item {
            label: "Protection capacitor in front of the tweeter",
            status: s(t.protection_cap),
            hint: "About 100 µF bipolar, in series, while measuring without a crossover.",
        },
        Item {
            label: "Amplifier volume turned low",
            status: s(t.volume_low),
            hint: "Sweeps are −30 dBFS; raise the amp slowly.",
        },
        Item {
            label: "Left channel → tweeter, right → driver under test",
            status: s(t.wiring),
            hint: "Timing reference wiring (docs/measuring.md §3).",
        },
    ]
}

/// True when everything Atticus can check or the user can tick is done.
pub fn ready(items: &[Item]) -> bool {
    items.iter().all(|i| i.status != Status::Todo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_ready_on_a_fresh_machine() {
        let i = items(false, false, false, Ticks::default());
        assert!(!ready(&i));
        assert_eq!(i.iter().filter(|x| x.status == Status::NotYet).count(), 1);
    }

    #[test]
    fn ready_when_all_checks_and_ticks_are_done() {
        let t = Ticks {
            protection_cap: true,
            volume_low: true,
            wiring: true,
        };
        assert!(ready(&items(true, true, true, t)));
        assert!(!ready(&items(true, false, true, t)), "DATS missing");
    }
}
