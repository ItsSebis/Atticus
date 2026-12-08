//! Crossover components. Values are SI; the UI shows µF / mH / Ω.

use num_complex::Complex64;
use serde::{Deserialize, Serialize};

use crate::error::XoverError;

/// One component (or standard component group) in a driver path, listed from the amplifier
/// towards the driver.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Element {
    SeriesR {
        r_ohm: f64,
    },
    /// Series inductor; `dcr_ohm` is its wire resistance (always model it on woofer paths).
    SeriesL {
        l_henry: f64,
        dcr_ohm: f64,
    },
    SeriesC {
        c_farad: f64,
    },
    ShuntR {
        r_ohm: f64,
    },
    ShuntL {
        l_henry: f64,
        dcr_ohm: f64,
    },
    ShuntC {
        c_farad: f64,
    },
    /// Series `rs` followed by shunt `rp`: level attenuation.
    LPad {
        rs_ohm: f64,
        rp_ohm: f64,
    },
    /// Shunt R + C across the path, usually right at the driver to flatten its Le rise.
    Zobel {
        r_ohm: f64,
        c_farad: f64,
    },
    /// R ‖ L ‖ C placed in series: a notch (band-stop) in the path.
    SeriesNotch {
        r_ohm: f64,
        l_henry: f64,
        dcr_ohm: f64,
        c_farad: f64,
    },
    /// R + L + C in series to ground: a notch shunting one band.
    ShuntNotch {
        r_ohm: f64,
        l_henry: f64,
        dcr_ohm: f64,
        c_farad: f64,
    },
}

/// A primitive two-port: series impedance or shunt impedance to ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Stage {
    Series(Complex64),
    Shunt(Complex64),
}

fn positive(name: &str, v: f64) -> Result<(), XoverError> {
    if v.is_finite() && v > 0.0 {
        Ok(())
    } else {
        Err(XoverError::InvalidElement(format!(
            "{name} must be > 0, got {v}"
        )))
    }
}

fn non_negative(name: &str, v: f64) -> Result<(), XoverError> {
    if v.is_finite() && v >= 0.0 {
        Ok(())
    } else {
        Err(XoverError::InvalidElement(format!(
            "{name} must be ≥ 0, got {v}"
        )))
    }
}

impl Element {
    /// Check that all values are physical.
    pub fn validate(&self) -> Result<(), XoverError> {
        match *self {
            Element::SeriesR { r_ohm } | Element::ShuntR { r_ohm } => positive("R", r_ohm),
            Element::SeriesL { l_henry, dcr_ohm } | Element::ShuntL { l_henry, dcr_ohm } => {
                positive("L", l_henry)?;
                non_negative("DCR", dcr_ohm)
            }
            Element::SeriesC { c_farad } | Element::ShuntC { c_farad } => positive("C", c_farad),
            Element::LPad { rs_ohm, rp_ohm } => {
                positive("Rs", rs_ohm)?;
                positive("Rp", rp_ohm)
            }
            Element::Zobel { r_ohm, c_farad } => {
                positive("R", r_ohm)?;
                positive("C", c_farad)
            }
            Element::SeriesNotch {
                r_ohm,
                l_henry,
                dcr_ohm,
                c_farad,
            }
            | Element::ShuntNotch {
                r_ohm,
                l_henry,
                dcr_ohm,
                c_farad,
            } => {
                positive("R", r_ohm)?;
                positive("L", l_henry)?;
                non_negative("DCR", dcr_ohm)?;
                positive("C", c_farad)
            }
        }
    }

    /// The element as one or two primitive stages at angular frequency `w` (rad/s).
    pub(crate) fn stages(&self, w: f64) -> [Option<Stage>; 2] {
        let jw = Complex64::new(0.0, w);
        let r = |v: f64| Complex64::new(v, 0.0);
        let l = |henry: f64, dcr: f64| dcr + jw * henry;
        let c = |farad: f64| 1.0 / (jw * farad);
        match *self {
            Element::SeriesR { r_ohm } => [Some(Stage::Series(r(r_ohm))), None],
            Element::SeriesL { l_henry, dcr_ohm } => {
                [Some(Stage::Series(l(l_henry, dcr_ohm))), None]
            }
            Element::SeriesC { c_farad } => [Some(Stage::Series(c(c_farad))), None],
            Element::ShuntR { r_ohm } => [Some(Stage::Shunt(r(r_ohm))), None],
            Element::ShuntL { l_henry, dcr_ohm } => [Some(Stage::Shunt(l(l_henry, dcr_ohm))), None],
            Element::ShuntC { c_farad } => [Some(Stage::Shunt(c(c_farad))), None],
            Element::LPad { rs_ohm, rp_ohm } => [
                Some(Stage::Series(r(rs_ohm))),
                Some(Stage::Shunt(r(rp_ohm))),
            ],
            Element::Zobel { r_ohm, c_farad } => [Some(Stage::Shunt(r_ohm + c(c_farad))), None],
            Element::SeriesNotch {
                r_ohm,
                l_henry,
                dcr_ohm,
                c_farad,
            } => {
                let y = 1.0 / r_ohm + 1.0 / l(l_henry, dcr_ohm) + jw * c_farad;
                [Some(Stage::Series(1.0 / y)), None]
            }
            Element::ShuntNotch {
                r_ohm,
                l_henry,
                dcr_ohm,
                c_farad,
            } => [
                Some(Stage::Shunt(r_ohm + l(l_henry, dcr_ohm) + c(c_farad))),
                None,
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation() {
        assert!(Element::SeriesR { r_ohm: 4.0 }.validate().is_ok());
        assert!(Element::SeriesR { r_ohm: 0.0 }.validate().is_err());
        assert!(
            Element::SeriesL {
                l_henry: 1e-3,
                dcr_ohm: 0.0
            }
            .validate()
            .is_ok()
        );
        assert!(
            Element::SeriesL {
                l_henry: 1e-3,
                dcr_ohm: -0.1
            }
            .validate()
            .is_err()
        );
        assert!(Element::ShuntC { c_farad: f64::NAN }.validate().is_err());
    }

    #[test]
    fn series_notch_is_resistive_at_resonance() {
        let (l, c): (f64, f64) = (1e-3, 10e-6);
        let w0 = 1.0 / (l * c).sqrt();
        let e = Element::SeriesNotch {
            r_ohm: 5.0,
            l_henry: l,
            dcr_ohm: 0.0,
            c_farad: c,
        };
        let [Some(Stage::Series(z)), None] = e.stages(w0) else {
            panic!("unexpected stages")
        };
        assert!((z - Complex64::new(5.0, 0.0)).norm() < 1e-9);
    }
}
