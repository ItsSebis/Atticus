//! State of the Prepare step (UI.md §5 ③), free of UI code: near-field and gated far-field
//! woofer responses, merge settings, the merged result (G6, Phase 6).

use atticus_dsp::{FreqResponse, log_grid};
use atticus_io::Frd;
use atticus_measure::{
    MeasureError, MergeSettings, Merged, baffle_step, merge_near_far, nearfield_to_farfield_db,
    piston_radius_m,
};

/// A response with where it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub label: String,
    pub frd: Frd,
}

impl Source {
    fn response(&self) -> Result<FreqResponse, MeasureError> {
        let phase = self
            .frd
            .phase_deg()
            .ok_or_else(|| MeasureError::Invalid(format!("{} has no phase column", self.label)))?;
        Ok(FreqResponse::from_db_deg(
            self.frd.freq_hz().to_vec(),
            self.frd.spl_db(),
            phase,
        ))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PrepareState {
    pub near: Option<Source>,
    pub far: Option<Source>,
    pub merge_hz: f64,
    pub width_octaves: f64,
    /// Woofer cone area (W 200 S datasheet: 214 cm², SPEAKER.md §4).
    pub sd_cm2: f64,
    /// Far-field measurement distance.
    pub distance_m: f64,
    /// Baffle width for the baffle-step correction (S-92: 271 mm, SPEAKER.md §2); `None` = off.
    pub baffle_width_mm: Option<f64>,
    pub accepted: Option<Frd>,
}

impl Default for PrepareState {
    fn default() -> Self {
        Self {
            near: None,
            far: None,
            // Gated data is good from ≈ 200 Hz in the measuring room (SPEAKER.md §6); merge a
            // little above that.
            merge_hz: 300.0,
            width_octaves: 0.5,
            sd_cm2: 214.0,
            distance_m: 1.0,
            baffle_width_mm: Some(271.0),
            accepted: None,
        }
    }
}

impl PrepareState {
    /// Common 48 points/octave grid: from the near-field's start to the far-field's end.
    fn grid(&self) -> Option<Vec<f64>> {
        let near = self.near.as_ref()?.frd.freq_hz();
        let far = self.far.as_ref()?.frd.freq_hz();
        Some(log_grid(near[0].max(10.0), far.last()?.min(20_000.0), 48))
    }

    pub fn settings(&self) -> MergeSettings {
        MergeSettings {
            merge_hz: self.merge_hz,
            width_octaves: self.width_octaves,
            piston_radius_m: piston_radius_m(self.sd_cm2 * 1e-4),
            farfield_distance_m: self.distance_m,
            baffle_width_m: self.baffle_width_mm.map(|w| w / 1000.0),
        }
    }

    /// Merge with the current settings. Both inputs are put on one grid first; each is
    /// extended beyond its own data (`interpolate_extended`), which only matters outside
    /// the band where the crossfade uses it.
    pub fn merged(&self) -> Result<Merged, MeasureError> {
        let (Some(near), Some(far), Some(grid)) = (&self.near, &self.far, self.grid()) else {
            return Err(MeasureError::Invalid(
                "load a near-field and a far-field response".into(),
            ));
        };
        let err = |e: atticus_dsp::DspError| MeasureError::Invalid(e.to_string());
        let n = near.response()?.interpolate_extended(&grid).map_err(err)?;
        let f = far.response()?.interpolate_extended(&grid).map_err(err)?;
        merge_near_far(&n, &f, &self.settings())
    }

    /// The near-field as the merge uses it (Keele-scaled, baffle step, level offset), for
    /// plotting next to the far-field.
    pub fn scaled_near(&self, level_offset_db: f64) -> Option<FreqResponse> {
        let near = self.near.as_ref()?.response().ok()?;
        let s = self.settings();
        let k = 10f64.powf(
            (nearfield_to_farfield_db(s.piston_radius_m, s.farfield_distance_m) + level_offset_db)
                / 20.0,
        );
        Some(FreqResponse {
            values: near
                .freqs
                .iter()
                .zip(&near.values)
                .map(|(&f, &v)| {
                    v * k
                        * s.baffle_width_m
                            .map_or(atticus_dsp::Complex64::new(1.0, 0.0), |w| baffle_step(f, w))
                })
                .collect(),
            freqs: near.freqs,
        })
    }

    /// Accept the merge: store it as an FRD.
    pub fn accept(&mut self) -> Result<Frd, MeasureError> {
        let m = self.merged()?;
        let frd = Frd::new(
            m.response.freqs.clone(),
            m.response.magnitude_db(),
            Some(m.response.phase_deg()),
        )
        .map_err(|e| MeasureError::Invalid(e.to_string()))?;
        self.accepted = Some(frd.clone());
        Ok(frd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atticus_dsp::Complex64;
    use std::f64::consts::PI;

    const DELAY_S: f64 = 2.9e-3;

    fn hp40(f: f64) -> Complex64 {
        let s = Complex64::new(0.0, f / 40.0);
        s * s / (s * s + std::f64::consts::SQRT_2 * s + 1.0)
    }

    fn truth(f: f64) -> Complex64 {
        10f64.powf(85.0 / 20.0)
            * hp40(f)
            * baffle_step(f, 0.271)
            * Complex64::from_polar(1.0, -2.0 * PI * f * DELAY_S)
    }

    fn frd(freqs: Vec<f64>, h: impl Fn(f64) -> Complex64) -> Frd {
        let v: Vec<Complex64> = freqs.iter().map(|&f| h(f)).collect();
        Frd::new(
            freqs,
            v.iter().map(|z| 20.0 * z.norm().log10()).collect(),
            Some(v.iter().map(|z| z.arg().to_degrees()).collect()),
        )
        .unwrap()
    }

    fn state() -> PrepareState {
        let a = piston_radius_m(214e-4);
        let gain = 2.0 / a; // near-field is louder by 2r/a at r = 1 m
        // Different ranges and grids, as real exports would have.
        let near = frd(log_grid(10.0, 2000.0, 24), |f| {
            10f64.powf(85.0 / 20.0) * gain * hp40(f)
        });
        let far = frd(log_grid(200.0, 20_000.0, 48), truth);
        PrepareState {
            near: Some(Source {
                label: "near".into(),
                frd: near,
            }),
            far: Some(Source {
                label: "far".into(),
                frd: far,
            }),
            ..PrepareState::default()
        }
    }

    #[test]
    fn merges_files_with_different_ranges_into_the_true_response() {
        let m = state().merged().unwrap();
        assert!(m.level_offset_db.abs() < 0.1, "{}", m.level_offset_db);
        assert!((m.delay_s - DELAY_S).abs() < 5e-6);
        for (f, v) in m.response.freqs.iter().zip(&m.response.values) {
            if (20.0..=10_000.0).contains(f) {
                let d = 20.0 * (v.norm() / truth(*f).norm()).log10();
                assert!(d.abs() < 0.3, "{f} Hz: {d:.2} dB");
            }
        }
    }

    #[test]
    fn needs_both_inputs_and_accept_stores_an_frd() {
        let mut s = PrepareState::default();
        assert!(s.merged().is_err());
        s = state();
        let frd = s.accept().unwrap();
        assert!(frd.phase_deg().is_some());
        assert_eq!(s.accepted.as_ref(), Some(&frd));
        assert!(frd.freq_hz()[0] >= 10.0 && *frd.freq_hz().last().unwrap() <= 20_000.0);
    }

    #[test]
    fn scaled_near_meets_far_in_the_merge_band() {
        let s = state();
        let m = s.merged().unwrap();
        let near = s.scaled_near(m.level_offset_db).unwrap();
        let i = near.freqs.iter().position(|&f| f >= 300.0).unwrap();
        let d = 20.0 * (near.values[i].norm() / truth(near.freqs[i]).norm()).log10();
        assert!(d.abs() < 0.2, "{d}");
    }
}
