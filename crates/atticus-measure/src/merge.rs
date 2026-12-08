//! Response preparation (PLAN.md Phase 6, GOAL.md G6): baffle step, near-field scaling and
//! merging a near-field woofer response with a gated far-field one.

use std::f64::consts::PI;

use atticus_dsp::{
    Complex64, FreqResponse, MinPhaseOptions, excess_delay_s, min_phase, unwrap_phase,
};

use crate::ts::MeasureError;

/// −3 dB frequency of the baffle step for a baffle `width_m` wide: the usual 115 / W rule.
pub fn baffle_step_f3_hz(width_m: f64) -> f64 {
    115.0 / width_m
}

/// Baffle step as a first-order minimum-phase shelf: −6 dB (full space) at low frequencies,
/// 0 dB (half space) at high frequencies, −3 dB at `baffle_step_f3_hz`.
/// H(s) = (s/ω0 + ½) / (s/ω0 + 1) with ω0 = 2π·f3·√2.
///
/// **Approximate**: no edge-diffraction ripple, no dependence on driver position or the
/// front panel's chamfer. Good enough to put the step at the right place for a merge.
pub fn baffle_step(f_hz: f64, width_m: f64) -> Complex64 {
    let f0 = baffle_step_f3_hz(width_m) * std::f64::consts::SQRT_2;
    let s = Complex64::new(0.0, f_hz / f0);
    (s + 0.5) / (s + 1.0)
}

/// Effective piston radius √(Sd/π), m.
pub fn piston_radius_m(sd_m2: f64) -> f64 {
    (sd_m2 / PI).sqrt()
}

/// Level change from a near-field measurement to far-field distance `r_m` for a piston of
/// radius `a_m` (Keele 1974): p_far / p_near = a / (2r), in dB.
pub fn nearfield_to_farfield_db(a_m: f64, r_m: f64) -> f64 {
    20.0 * (a_m / (2.0 * r_m)).log10()
}

/// How to merge.
#[derive(Debug, Clone, PartialEq)]
pub struct MergeSettings {
    /// Centre of the crossfade, Hz.
    pub merge_hz: f64,
    /// Width of the crossfade, octaves (centred on `merge_hz`).
    pub width_octaves: f64,
    /// Driver piston radius, m (`piston_radius_m`).
    pub piston_radius_m: f64,
    /// Far-field measurement distance, m.
    pub farfield_distance_m: f64,
    /// Baffle width for the baffle-step correction of the near-field; `None` = none.
    pub baffle_width_m: Option<f64>,
}

/// The merged response and what the merge found.
#[derive(Debug, Clone, PartialEq)]
pub struct Merged {
    pub response: FreqResponse,
    /// Extra level applied to the scaled near-field to meet the far-field in the overlap.
    pub level_offset_db: f64,
    /// Excess (flight) delay taken from the far-field and applied to the low end.
    pub delay_s: f64,
}

fn db(z: Complex64) -> f64 {
    20.0 * z.norm().log10()
}

/// Merge `near` (unscaled near-field) and `far` (gated far-field), both on the same grid.
///
/// 1. Scale the near-field to the far-field distance (Keele) and apply the baffle step.
/// 2. Match levels: the mean dB difference in the crossfade band is added to the near-field.
/// 3. Magnitude: raised-cosine crossfade in log f, in dB.
/// 4. Phase: minimum phase of the merged magnitude plus the far-field's excess delay below the
///    merge, the measured far-field phase above, blended across the crossfade.
pub fn merge_near_far(
    near: &FreqResponse,
    far: &FreqResponse,
    s: &MergeSettings,
) -> Result<Merged, MeasureError> {
    let bad = |m: &str| Err(MeasureError::Invalid(m.to_string()));
    let n = far.freqs.len();
    if near.freqs != far.freqs || near.values.len() != n || far.values.len() != n || n < 10 {
        return bad("near- and far-field must share one grid of ≥ 10 points");
    }
    let half = 2f64.powf(s.width_octaves / 2.0);
    let (lo, hi) = (s.merge_hz / half, s.merge_hz * half);
    if !(s.width_octaves > 0.0 && lo > far.freqs[0] && hi * 2.0 < far.freqs[n - 1]) {
        return bad("the crossfade band must lie inside the data with room above it");
    }
    if !(s.piston_radius_m > 0.0 && s.farfield_distance_m > 0.0) {
        return bad("piston radius and distance must be > 0");
    }

    // 1. Scale the near-field.
    let k = 10f64.powf(nearfield_to_farfield_db(s.piston_radius_m, s.farfield_distance_m) / 20.0);
    let mut nf: Vec<Complex64> = near
        .freqs
        .iter()
        .zip(&near.values)
        .map(|(&f, &v)| {
            v * k
                * s.baffle_width_m
                    .map_or(Complex64::new(1.0, 0.0), |w| baffle_step(f, w))
        })
        .collect();

    // 2. Level match in the crossfade band.
    let band: Vec<usize> = (0..n)
        .filter(|&i| (lo..=hi).contains(&far.freqs[i]))
        .collect();
    if band.is_empty() {
        return bad("no data points in the crossfade band");
    }
    let level_offset_db = band
        .iter()
        .map(|&i| db(far.values[i]) - db(nf[i]))
        .sum::<f64>()
        / band.len() as f64;
    let g = 10f64.powf(level_offset_db / 20.0);
    nf.iter_mut().for_each(|v| *v *= g);

    // 3. Magnitude crossfade (weight of the far-field).
    let weight = |f: f64| -> f64 {
        if f <= lo {
            0.0
        } else if f >= hi {
            1.0
        } else {
            0.5 - 0.5 * (PI * (f / lo).ln() / (hi / lo).ln()).cos()
        }
    };
    let mag_db: Vec<f64> = (0..n)
        .map(|i| {
            let w = weight(far.freqs[i]);
            (1.0 - w) * db(nf[i]) + w * db(far.values[i])
        })
        .collect();
    let magnitude = FreqResponse::from_db_deg(far.freqs.clone(), &mag_db, &vec![0.0; n]);

    // 4. Phase.
    let opts = MinPhaseOptions {
        n_fft: 1 << 17,
        sample_rate_hz: (4.0 * far.freqs[n - 1]).max(96_000.0),
    };
    let mp = min_phase(&magnitude, &opts).map_err(|e| MeasureError::Invalid(e.to_string()))?;
    let delay_s = excess_delay_s(far, &mp, hi, (hi * 8.0).min(far.freqs[n - 1] / 2.0))
        .map_err(|e| MeasureError::Invalid(e.to_string()))?;
    let low_phase: Vec<f64> = mp
        .values
        .iter()
        .zip(&far.freqs)
        .map(|(v, &f)| v.arg() - 2.0 * PI * f * delay_s)
        .collect();
    let low_phase = unwrap_phase(&low_phase);
    let values = (0..n)
        .map(|i| {
            let w = weight(far.freqs[i]);
            let diff = (far.values[i].arg() - low_phase[i] + PI).rem_euclid(2.0 * PI) - PI;
            let phase = low_phase[i] + w * diff;
            Complex64::from_polar(10f64.powf(mag_db[i] / 20.0), phase)
        })
        .collect();
    Ok(Merged {
        response: FreqResponse {
            freqs: far.freqs.clone(),
            values,
        },
        level_offset_db,
        delay_s,
    })
}

/// Voltage reaching a driver behind a series capacitor `c_farad`: V_driver / V_in =
/// Z / (Z + 1/(jωC)), with `z` the driver's impedance at `f_hz`.
pub fn series_cap_transfer(f_hz: f64, c_farad: f64, z: Complex64) -> Complex64 {
    let zc = 1.0 / Complex64::new(0.0, 2.0 * PI * f_hz * c_farad);
    z / (z + zc)
}

/// Take the effect of a series protection capacitor out of a driver measurement. `impedance`
/// is the driver's measured impedance (any grid covering the response, interpolated); without
/// it a resistive `fallback_ohm` is assumed, which is an approximation near the driver's
/// resonance.
pub fn remove_series_cap(
    resp: &FreqResponse,
    c_farad: f64,
    impedance: Option<&FreqResponse>,
    fallback_ohm: f64,
) -> Result<FreqResponse, MeasureError> {
    if !(c_farad > 0.0 && fallback_ohm > 0.0) {
        return Err(MeasureError::Invalid(
            "capacitor and fallback impedance must be > 0".into(),
        ));
    }
    let z: Vec<Complex64> = match impedance {
        Some(zr) => {
            zr.interpolate_extended(&resp.freqs)
                .map_err(|e| MeasureError::Invalid(e.to_string()))?
                .values
        }
        None => vec![Complex64::new(fallback_ohm, 0.0); resp.freqs.len()],
    };
    Ok(FreqResponse {
        freqs: resp.freqs.clone(),
        values: resp
            .values
            .iter()
            .zip(&resp.freqs)
            .zip(&z)
            .map(|((v, &f), &zz)| v / series_cap_transfer(f, c_farad, zz))
            .collect(),
    })
}

#[cfg(test)]
mod cap_tests {
    use super::*;

    #[test]
    fn removing_the_cap_restores_the_bare_driver() {
        // Tweeter: 3 Ω with a resonance bump; flat 90 dB acoustic response; 100 µF in series.
        let z = |f: f64| {
            Complex64::new(3.0, 0.0)
                + Complex64::new(2.0, 0.0)
                    / (1.0 + Complex64::new(0.0, 4.0 * (f / 1500.0 - 1500.0 / f)))
        };
        let freqs = atticus_dsp::log_grid(1000.0, 20_000.0, 48);
        let measured = FreqResponse {
            values: freqs
                .iter()
                .map(|&f| 10f64.powf(90.0 / 20.0) * series_cap_transfer(f, 100e-6, z(f)))
                .collect(),
            freqs: freqs.clone(),
        };
        // The cap costs a little level and some phase at 2 kHz…
        let i = freqs.iter().position(|&f| f >= 2000.0).unwrap();
        assert!(measured.values[i].arg().to_degrees() > 10.0);
        // …and removing it with the real impedance gives back exactly flat, zero phase.
        let zr = FreqResponse {
            values: freqs.iter().map(|&f| z(f)).collect(),
            freqs: freqs.clone(),
        };
        let fixed = remove_series_cap(&measured, 100e-6, Some(&zr), 3.0).unwrap();
        for v in &fixed.values {
            assert!((20.0 * v.norm().log10() - 90.0).abs() < 1e-6);
            assert!(v.arg().abs() < 1e-6);
        }
        // With only a resistive guess it is still close away from the resonance.
        let approx = remove_series_cap(&measured, 100e-6, None, 3.0).unwrap();
        let j = freqs.iter().position(|&f| f >= 8000.0).unwrap();
        assert!((20.0 * approx.values[j].norm().log10() - 90.0).abs() < 0.05);
    }
}
