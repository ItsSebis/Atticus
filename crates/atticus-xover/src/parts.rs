//! Purchasable part values: E-series snapping and an air-core coil DCR estimate.

use std::f64::consts::PI;

use crate::circuit::Circuit;
use crate::element::Element;

/// Standard preferred-number series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ESeries {
    E6,
    E12,
    E24,
}

const E6: [f64; 6] = [1.0, 1.5, 2.2, 3.3, 4.7, 6.8];
const E12: [f64; 12] = [1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2];
const E24: [f64; 24] = [
    1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6,
    6.2, 6.8, 7.5, 8.2, 9.1,
];

impl ESeries {
    fn mantissas(self) -> &'static [f64] {
        match self {
            ESeries::E6 => &E6,
            ESeries::E12 => &E12,
            ESeries::E24 => &E24,
        }
    }

    /// Nearest value of this series (nearest on a log scale). Non-positive or non-finite
    /// input is returned unchanged.
    pub fn snap(self, value: f64) -> f64 {
        if !(value.is_finite() && value > 0.0) {
            return value;
        }
        let decade = value.log10().floor() as i32;
        let mut best = value;
        let mut best_dist = f64::INFINITY;
        for d in decade - 1..=decade + 1 {
            let scale = 10f64.powi(d);
            for m in self.mantissas() {
                // Round away float noise like 4.7000000000000002e-6.
                let c = round_sig(m * scale, 6);
                let dist = (c / value).ln().abs();
                if dist < best_dist {
                    best = c;
                    best_dist = dist;
                }
            }
        }
        best
    }
}

fn round_sig(x: f64, digits: i32) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    let p = 10f64.powi(digits - 1 - x.abs().log10().floor() as i32);
    (x * p).round() / p
}

/// Common enamelled copper wire diameters for crossover air coils, mm.
pub const COIL_WIRE_MM: [f64; 6] = [0.71, 1.0, 1.2, 1.4, 1.8, 2.0];

/// Copper resistivity at 20 °C, Ω·m.
const RHO_CU: f64 = 1.72e-8;

/// Estimated DC resistance of an air-core coil wound as an optimal **Brooks coil** (inner
/// diameter 2c, length c, winding depth c) with copper wire of `wire_mm` diameter.
///
/// Physics estimate, not vendor data: L = 0.025491 · c · N² µH (c in cm), N = c²/d² turns
/// with d = 1.06 · wire diameter for enamel and imperfect packing. Real coils from catalogues
/// typically land within ±20 %; enter the datasheet DCR when the part is known.
pub fn air_coil_dcr_ohm(l_henry: f64, wire_mm: f64) -> f64 {
    if !(l_henry > 0.0 && wire_mm > 0.0) {
        return 0.0;
    }
    let l_uh = l_henry * 1e6;
    let d_cm = 1.06 * wire_mm / 10.0;
    let c_cm = (l_uh * d_cm.powi(4) / 0.025491).powf(0.2);
    let turns = c_cm * c_cm / (d_cm * d_cm);
    let mean_turn_m = 2.0 * PI * 1.5 * c_cm / 100.0;
    let length_m = turns * mean_turn_m;
    let area_m2 = PI * (wire_mm / 2000.0).powi(2);
    RHO_CU * length_m / area_m2
}

/// Which series each part type snaps to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapRules {
    pub capacitors: ESeries,
    pub inductors: ESeries,
    pub resistors: ESeries,
    /// If set, every inductor's DCR is re-estimated for this wire after snapping
    /// (`air_coil_dcr_ohm`). Otherwise the DCR is kept.
    pub inductor_wire_mm: Option<f64>,
}

impl Default for SnapRules {
    /// E12 film capacitors, E12 air coils, E24 resistors (PLAN.md Phase 8).
    fn default() -> Self {
        Self {
            capacitors: ESeries::E12,
            inductors: ESeries::E12,
            resistors: ESeries::E24,
            inductor_wire_mm: None,
        }
    }
}

impl SnapRules {
    /// Snap every value of one element.
    pub fn snap_element(&self, e: &Element) -> Element {
        let c = |v: f64| self.capacitors.snap(v);
        let r = |v: f64| self.resistors.snap(v);
        let l = |v: f64, dcr: f64| {
            let snapped = self.inductors.snap(v);
            let dcr = self
                .inductor_wire_mm
                .map_or(dcr, |w| air_coil_dcr_ohm(snapped, w));
            (snapped, dcr)
        };
        match *e {
            Element::SeriesR { r_ohm } => Element::SeriesR { r_ohm: r(r_ohm) },
            Element::ShuntR { r_ohm } => Element::ShuntR { r_ohm: r(r_ohm) },
            Element::SeriesC { c_farad } => Element::SeriesC {
                c_farad: c(c_farad),
            },
            Element::ShuntC { c_farad } => Element::ShuntC {
                c_farad: c(c_farad),
            },
            Element::SeriesL { l_henry, dcr_ohm } => {
                let (l_henry, dcr_ohm) = l(l_henry, dcr_ohm);
                Element::SeriesL { l_henry, dcr_ohm }
            }
            Element::ShuntL { l_henry, dcr_ohm } => {
                let (l_henry, dcr_ohm) = l(l_henry, dcr_ohm);
                Element::ShuntL { l_henry, dcr_ohm }
            }
            Element::LPad { rs_ohm, rp_ohm } => Element::LPad {
                rs_ohm: r(rs_ohm),
                rp_ohm: r(rp_ohm),
            },
            Element::Zobel { r_ohm, c_farad } => Element::Zobel {
                r_ohm: r(r_ohm),
                c_farad: c(c_farad),
            },
            Element::SeriesNotch {
                r_ohm,
                l_henry,
                dcr_ohm,
                c_farad,
            } => {
                let (l_henry, dcr_ohm) = l(l_henry, dcr_ohm);
                Element::SeriesNotch {
                    r_ohm: r(r_ohm),
                    l_henry,
                    dcr_ohm,
                    c_farad: c(c_farad),
                }
            }
            Element::ShuntNotch {
                r_ohm,
                l_henry,
                dcr_ohm,
                c_farad,
            } => {
                let (l_henry, dcr_ohm) = l(l_henry, dcr_ohm);
                Element::ShuntNotch {
                    r_ohm: r(r_ohm),
                    l_henry,
                    dcr_ohm,
                    c_farad: c(c_farad),
                }
            }
        }
    }

    /// Copy of `circuit` with every element snapped. Re-simulate it to see the effect.
    pub fn snap_circuit(&self, circuit: &Circuit) -> Circuit {
        let mut out = circuit.clone();
        for p in &mut out.paths {
            for e in &mut p.elements {
                *e = self.snap_element(e);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_element_uses_series_per_part_type_and_keeps_dcr() {
        let rules = SnapRules::default();
        assert_eq!(
            rules.snap_element(&Element::LPad {
                rs_ohm: 3.4,
                rp_ohm: 7.0
            }),
            Element::LPad {
                rs_ohm: 3.3,
                rp_ohm: 6.8
            }
        );
        assert_eq!(
            rules.snap_element(&Element::SeriesL {
                l_henry: 0.95e-3,
                dcr_ohm: 0.31
            }),
            Element::SeriesL {
                l_henry: 1.0e-3,
                dcr_ohm: 0.31
            }
        );
        let wired = SnapRules {
            inductor_wire_mm: Some(1.0),
            ..rules
        };
        let Element::SeriesL { l_henry, dcr_ohm } = wired.snap_element(&Element::SeriesL {
            l_henry: 0.95e-3,
            dcr_ohm: 0.31,
        }) else {
            panic!()
        };
        assert_eq!(l_henry, 1.0e-3);
        assert_eq!(dcr_ohm, air_coil_dcr_ohm(1.0e-3, 1.0));
    }

    #[test]
    fn snaps_to_nearest_on_log_scale() {
        assert_eq!(ESeries::E12.snap(4.5e-6), 4.7e-6);
        assert_eq!(ESeries::E12.snap(9.9e-6), 10e-6);
        assert_eq!(ESeries::E12.snap(0.95e-3), 1.0e-3);
        // 1.05 is closer to 1.1 than to 1.0 on a log scale (ratios 1.0476 vs 1.05).
        assert_eq!(ESeries::E24.snap(1.05), 1.1);
        assert_eq!(ESeries::E6.snap(2.5), 2.2);
        assert_eq!(ESeries::E24.snap(8.2), 8.2);
    }

    #[test]
    fn coil_dcr_estimate_is_in_catalogue_range() {
        // Typical catalogue air coils: 1.0 mH / 1.0 mm ≈ 0.45 Ω, 1.0 mH / 1.4 mm ≈ 0.25 Ω.
        let r = air_coil_dcr_ohm(1e-3, 1.0);
        assert!((0.35..0.6).contains(&r), "{r}");
        let r = air_coil_dcr_ohm(1e-3, 1.4);
        assert!((0.18..0.35).contains(&r), "{r}");
    }

    #[test]
    fn coil_dcr_scales_as_l_to_the_three_fifths() {
        // R ∝ N·c ∝ c³ and c ∝ L^(1/5) for a Brooks coil of fixed wire.
        let ratio = air_coil_dcr_ohm(4e-3, 1.0) / air_coil_dcr_ohm(1e-3, 1.0);
        assert!((ratio - 4f64.powf(0.6)).abs() < 1e-9);
    }
}
