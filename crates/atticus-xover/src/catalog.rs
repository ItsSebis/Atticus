//! Parts catalogues: real, purchasable values from a supplier, with coil DCR and prices.
//! The built-in catalogue is `data/soundimports-2026-12-08.toml`.

use serde::Deserialize;

use crate::circuit::Circuit;
use crate::element::Element;
use crate::error::XoverError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PartKind {
    Inductor,
    Capacitor,
    Resistor,
}

impl PartKind {
    /// Factor from the catalogue unit (mH, µF, Ω) to SI.
    fn to_si(self) -> f64 {
        match self {
            PartKind::Inductor => 1e-3,
            PartKind::Capacitor => 1e-6,
            PartKind::Resistor => 1.0,
        }
    }
}

/// One product line (e.g. "Mundorf L100") with all its values.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartSeries {
    pub name: String,
    pub kind: PartKind,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub wire_mm: Option<f64>,
    /// Values in catalogue units (mH, µF, Ω), increasing.
    pub values: Vec<f64>,
    #[serde(default)]
    pub dcr_ohm: Option<Vec<f64>>,
    #[serde(default)]
    pub price_eur: Option<Vec<f64>>,
}

/// A part picked from a series.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogPart {
    pub series: String,
    /// SI value (H, F, Ω).
    pub value_si: f64,
    pub dcr_ohm: Option<f64>,
    pub price_eur: Option<f64>,
}

impl PartSeries {
    /// The part whose value is closest to `value_si` on a log scale. Values outside the
    /// series' range snap to its first or last part.
    pub fn nearest(&self, value_si: f64) -> Option<CatalogPart> {
        let target = value_si / self.kind.to_si();
        let (i, &v) = self.values.iter().enumerate().min_by(|a, b| {
            (a.1 / target)
                .ln()
                .abs()
                .total_cmp(&(b.1 / target).ln().abs())
        })?;
        Some(CatalogPart {
            series: self.name.clone(),
            value_si: v * self.kind.to_si(),
            dcr_ohm: self.dcr_ohm.as_ref().and_then(|d| d.get(i).copied()),
            price_eur: self.price_eur.as_ref().and_then(|p| p.get(i).copied()),
        })
    }

    fn validate(&self) -> Result<(), XoverError> {
        let bad = |m: &str| Err(XoverError::File(format!("{}: {m}", self.name)));
        if self.values.is_empty() || self.values.iter().any(|v| !(v.is_finite() && *v > 0.0)) {
            return bad("values must be > 0");
        }
        if self.values.windows(2).any(|w| w[1] <= w[0]) {
            return bad("values must be increasing");
        }
        for (what, list) in [("dcr_ohm", &self.dcr_ohm), ("price_eur", &self.price_eur)] {
            if list.as_ref().is_some_and(|l| l.len() != self.values.len()) {
                return bad(&format!("{what} has a different length than values"));
            }
        }
        if self.kind == PartKind::Inductor && self.dcr_ohm.is_none() {
            return bad("inductor series need dcr_ohm (CLAUDE.md: always model DCR)");
        }
        Ok(())
    }
}

/// A supplier's catalogue.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub supplier: String,
    pub retrieved: String,
    pub series: Vec<PartSeries>,
}

const SOUNDIMPORTS: &str = include_str!("../data/soundimports-2026-12-08.toml");

impl Catalog {
    pub fn from_toml(text: &str) -> Result<Self, XoverError> {
        let c: Catalog = toml::from_str(text).map_err(|e| XoverError::File(e.to_string()))?;
        for s in &c.series {
            s.validate()?;
        }
        Ok(c)
    }

    /// The built-in soundimports.eu catalogue (retrieved 2026-12-08).
    pub fn soundimports() -> Result<Self, XoverError> {
        Self::from_toml(SOUNDIMPORTS)
    }

    pub fn series(&self, name: &str) -> Option<&PartSeries> {
        self.series.iter().find(|s| s.name == name)
    }

    /// Series of one kind, in file order.
    pub fn of_kind(&self, kind: PartKind) -> impl Iterator<Item = &PartSeries> {
        self.series.iter().filter(move |s| s.kind == kind)
    }
}

/// Which catalogue series each part type snaps to.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogRules<'a> {
    pub inductors: &'a PartSeries,
    pub capacitors: &'a PartSeries,
    pub resistors: &'a PartSeries,
}

impl CatalogRules<'_> {
    /// Snap every value of `e` to the chosen series. Inductors take the catalogue DCR.
    pub fn snap_element(&self, e: &Element) -> Element {
        let pick = |s: &PartSeries, v: f64| s.nearest(v);
        let c = |v: f64| pick(self.capacitors, v).map_or(v, |p| p.value_si);
        let r = |v: f64| pick(self.resistors, v).map_or(v, |p| p.value_si);
        let l = |v: f64, dcr: f64| {
            pick(self.inductors, v).map_or((v, dcr), |p| (p.value_si, p.dcr_ohm.unwrap_or(dcr)))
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
    fn built_in_catalogue_loads_and_validates() {
        let c = Catalog::soundimports().unwrap();
        assert_eq!(c.supplier, "soundimports.eu");
        assert!(c.of_kind(PartKind::Inductor).count() >= 3);
        assert!(c.of_kind(PartKind::Capacitor).count() >= 3);
        assert!(c.of_kind(PartKind::Resistor).count() >= 3);
    }

    #[test]
    fn nearest_uses_real_values_and_dcr() {
        let c = Catalog::soundimports().unwrap();
        let l100 = c.series("Mundorf L100").unwrap();
        let p = l100.nearest(1.75e-3).unwrap(); // 1.8 mH (the series also has 2.0)
        assert!((p.value_si - 1.8e-3).abs() < 1e-12);
        assert_eq!(p.dcr_ohm, Some(0.70));
        assert_eq!(p.price_eur, Some(19.95));
        // Out of range snaps to the ends.
        assert!((l100.nearest(50e-3).unwrap().value_si - 15e-3).abs() < 1e-12);
    }

    #[test]
    fn rules_snap_each_part_type_to_its_series() {
        let c = Catalog::soundimports().unwrap();
        let rules = CatalogRules {
            inductors: c.series("Mundorf L71").unwrap(),
            capacitors: c.series("Jantzen Cross Cap").unwrap(),
            resistors: c.series("Intertechnik MOX10").unwrap(),
        };
        let Element::SeriesL { l_henry, dcr_ohm } = rules.snap_element(&Element::SeriesL {
            l_henry: 0.5e-3,
            dcr_ohm: 0.0,
        }) else {
            panic!()
        };
        assert!((l_henry - 0.47e-3).abs() < 1e-12);
        assert_eq!(dcr_ohm, 0.58);
        // Cross Cap has 4.1 and 4.3 µF between E12 values.
        let Element::SeriesC { c_farad } =
            rules.snap_element(&Element::SeriesC { c_farad: 4.2e-6 })
        else {
            panic!()
        };
        assert!((c_farad - 4.1e-6).abs() < 1e-15 || (c_farad - 4.3e-6).abs() < 1e-15);
    }

    #[test]
    fn rejects_inconsistent_series() {
        let bad = r#"
supplier = "x"
retrieved = "today"
[[series]]
name = "broken"
kind = "inductor"
values = [1.0, 2.0]
dcr_ohm = [0.1]
"#;
        assert!(Catalog::from_toml(bad).is_err());
        let no_dcr = bad.replace("dcr_ohm = [0.1]\n", "");
        assert!(Catalog::from_toml(&no_dcr).is_err());
    }
}
