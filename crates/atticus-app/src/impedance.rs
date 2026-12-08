//! State of the Impedance & T/S step (UI.md §5 ①), free of UI code: imported impedance per
//! driver, T/S fit, added mass, the datasheet-vs-measured table and a Zobel suggestion.

use std::path::PathBuf;

use atticus_dsp::Complex64;
use atticus_io::{DriverRole, Zma};
use atticus_measure::{
    InductanceModel, MeasureError, TsFit, added_mass_single, bl_tm, fit_ts, zobel,
};

use crate::drivers::ROLES;

/// Manufacturer data (SPEAKER.md §4). `None` = not stated or not known.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Datasheet {
    pub re_ohm: Option<f64>,
    pub fs_hz: Option<f64>,
    pub qms: Option<f64>,
    pub qes: Option<f64>,
    pub qts: Option<f64>,
    pub le_mh: Option<f64>,
    pub vas_l: Option<f64>,
    pub mms_g: Option<f64>,
    pub bl_tm: Option<f64>,
    pub sd_cm2: Option<f64>,
}

/// Datasheet for the S-92 drivers. The midrange (original Kenwood) has none.
pub fn datasheet(role: DriverRole) -> Datasheet {
    match role {
        // Visaton W 200 S 8 Ω (SPEAKER.md §4).
        DriverRole::Woofer => Datasheet {
            re_ohm: Some(6.0),
            fs_hz: Some(30.0),
            qms: Some(3.59),
            qes: Some(0.36),
            qts: Some(0.33),
            le_mh: Some(2.2),
            vas_l: Some(70.0),
            mms_g: Some(26.0),
            bl_tm: Some(9.0),
            sd_cm2: Some(214.0),
        },
        // Dayton ND25FA-4 (SPEAKER.md §4); Vas, Mms and BL not stated.
        DriverRole::Tweeter => Datasheet {
            re_ohm: Some(3.2),
            fs_hz: Some(1350.0),
            qms: Some(3.87),
            qes: Some(2.61),
            qts: Some(1.56),
            le_mh: Some(0.03),
            sd_cm2: Some(7.5),
            ..Datasheet::default()
        },
        DriverRole::Midrange => Datasheet::default(),
    }
}

/// Imported impedance of one driver and what was derived from it.
#[derive(Debug, Clone, PartialEq)]
pub struct DriverImpedance {
    pub path: PathBuf,
    pub zma: Zma,
    pub model: InductanceModel,
    pub fit: Result<TsFit, MeasureError>,
    /// Added-mass method: mass in grams and the resonance it produces.
    pub added_mass_g: f64,
    pub fs_with_mass_hz: Option<f64>,
    /// Cone area for Vas, cm² (pre-filled from the datasheet).
    pub sd_cm2: Option<f64>,
}

impl DriverImpedance {
    /// Complex impedance from the file. Needs a phase column.
    pub fn complex(&self) -> Option<Vec<Complex64>> {
        let ph = self.zma.phase_deg()?;
        Some(
            self.zma
                .impedance_ohm()
                .iter()
                .zip(ph)
                .map(|(m, p)| Complex64::from_polar(*m, p.to_radians()))
                .collect(),
        )
    }

    fn refit(&mut self) {
        self.fit = match self.complex() {
            Some(z) => fit_ts(self.zma.freq_hz(), &z, self.model),
            None => Err(MeasureError::Invalid(
                "the ZMA has no phase column; the fit needs it".into(),
            )),
        };
    }
}

/// One row of the T/S table.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: &'static str,
    pub unit: &'static str,
    pub datasheet: Option<f64>,
    pub measured: Option<f64>,
}

impl Row {
    /// Measured vs datasheet, percent.
    pub fn diff_pct(&self) -> Option<f64> {
        Some((self.measured? - self.datasheet?) / self.datasheet? * 100.0)
    }

    /// Worth a second look: more than 10 % away from the datasheet. Driver samples, break-in
    /// and measurement conditions easily explain a few percent; 10 % is not "normal scatter".
    pub fn highlighted(&self) -> bool {
        self.diff_pct().is_some_and(|d| d.abs() > 10.0)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImpedanceState {
    pub selected: usize,
    pub drivers: [Option<DriverImpedance>; 3],
}

impl ImpedanceState {
    pub fn role(&self) -> DriverRole {
        ROLES[self.selected]
    }

    /// Import a ZMA for the selected driver and fit it (semi-inductance model by default).
    pub fn load(&mut self, path: PathBuf, zma: Zma) {
        let mut d = DriverImpedance {
            path,
            zma,
            model: InductanceModel::LeL2R2,
            fit: Err(MeasureError::Invalid("not fitted".into())),
            added_mass_g: 0.0,
            fs_with_mass_hz: None,
            sd_cm2: datasheet(self.role()).sd_cm2,
        };
        d.refit();
        self.drivers[self.selected] = Some(d);
    }

    pub fn set_model(&mut self, model: InductanceModel) {
        if let Some(d) = &mut self.drivers[self.selected] {
            d.model = model;
            d.refit();
        }
    }

    pub fn current(&self) -> Option<&DriverImpedance> {
        self.drivers[self.selected].as_ref()
    }

    pub fn current_mut(&mut self) -> Option<&mut DriverImpedance> {
        self.drivers[self.selected].as_mut()
    }

    /// Datasheet next to measured for the selected driver.
    pub fn table(&self) -> Vec<Row> {
        let ds = datasheet(self.role());
        let d = self.current();
        let fit = d.and_then(|d| d.fit.as_ref().ok()).map(|f| f.params);
        let added = d.and_then(|d| {
            let p = fit?;
            let sd = d.sd_cm2? * 1e-4;
            added_mass_single(p.fs_hz, d.fs_with_mass_hz?, d.added_mass_g * 1e-3, sd).ok()
        });
        let row = |name, unit, datasheet, measured| Row {
            name,
            unit,
            datasheet,
            measured,
        };
        vec![
            row("Re", "Ω", ds.re_ohm, fit.map(|p| p.re_ohm)),
            row("Fs", "Hz", ds.fs_hz, fit.map(|p| p.fs_hz)),
            row("Qms", "", ds.qms, fit.map(|p| p.qms)),
            row("Qes", "", ds.qes, fit.map(|p| p.qes)),
            row("Qts", "", ds.qts, fit.map(|p| p.qts())),
            row(
                "Le",
                "mH",
                ds.le_mh,
                fit.map(|p| (p.le_henry + p.l2_henry) * 1e3),
            ),
            row("Mms", "g", ds.mms_g, added.map(|a| a.mms_kg * 1e3)),
            row("Vas", "L", ds.vas_l, added.map(|a| a.vas_m3 * 1e3)),
            row(
                "BL",
                "T·m",
                ds.bl_tm,
                fit.zip(added).map(|(p, a)| bl_tm(&p, a.mms_kg)),
            ),
        ]
    }

    /// Zobel suggestion (R Ω, C µF) for the selected driver.
    pub fn zobel(&self) -> Option<(f64, f64)> {
        let p = self.current()?.fit.as_ref().ok()?.params;
        let (r, c) = zobel(&p);
        Some((r, c * 1e6))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atticus_measure::TsParams;

    fn dayton() -> (PathBuf, Zma) {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../testdata/vendor/dayton/ZMA/ND25FA-4.zma");
        let z = Zma::read(&p).unwrap();
        (p, z)
    }

    #[test]
    fn tweeter_table_puts_datasheet_next_to_measured() {
        let mut s = ImpedanceState {
            selected: 2,
            ..Default::default()
        };
        let (p, z) = dayton();
        s.load(p, z);
        let t = s.table();
        let fs = t.iter().find(|r| r.name == "Fs").unwrap();
        assert_eq!(fs.datasheet, Some(1350.0));
        // This sample resonates at ≈ 1.49 kHz: +10 % against the datasheet, highlighted.
        assert!((fs.measured.unwrap() - 1490.0).abs() < 20.0);
        assert!(fs.highlighted());
        let re = t.iter().find(|r| r.name == "Re").unwrap();
        assert!(re.diff_pct().unwrap().abs() < 10.0 && !re.highlighted());
        // No added mass yet: Mms/Vas/BL have no measured value.
        assert!(
            t.iter()
                .find(|r| r.name == "Vas")
                .unwrap()
                .measured
                .is_none()
        );
        assert!(s.zobel().is_some());
    }

    #[test]
    fn midrange_has_no_datasheet_values() {
        let s = ImpedanceState {
            selected: 1,
            ..Default::default()
        };
        assert!(
            s.table()
                .iter()
                .all(|r| r.datasheet.is_none() && r.measured.is_none())
        );
    }

    #[test]
    fn added_mass_fills_mms_vas_and_bl() {
        // Synthetic W 200 S curve, then 20 g added mass at the frequency physics predicts.
        let truth = TsParams {
            re_ohm: 6.0,
            le_henry: 0.5e-3,
            l2_henry: 0.0,
            r2_ohm: 0.0,
            fs_hz: 30.0,
            qms: 3.59,
            qes: 0.36,
        };
        let f = atticus_dsp::log_grid(10.0, 20_000.0, 48);
        let z: Vec<_> = f.iter().map(|&x| truth.impedance(x)).collect();
        let zma = Zma::new(
            f.clone(),
            z.iter().map(|v| v.norm()).collect(),
            Some(z.iter().map(|v| v.arg().to_degrees()).collect()),
        )
        .unwrap();
        let mut s = ImpedanceState::default();
        s.load(PathBuf::from("synthetic.zma"), zma);
        let d = s.current_mut().unwrap();
        d.added_mass_g = 20.0;
        d.fs_with_mass_hz = Some(30.0 * (26.0f64 / 46.0).sqrt());
        let t = s.table();
        let mms = t
            .iter()
            .find(|r| r.name == "Mms")
            .unwrap()
            .measured
            .unwrap();
        assert!((mms - 26.0).abs() < 0.5, "{mms} g");
        let bl = t.iter().find(|r| r.name == "BL").unwrap().measured.unwrap();
        assert!((bl - 9.0).abs() < 0.3, "{bl} T·m");
    }
}
