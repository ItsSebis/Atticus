//! Thiele–Small parameters from a measured impedance curve (PLAN.md Phase 4, GOAL.md G4).
//!
//! Model: Z = Re + jωLe [+ (jωL2 ‖ R2)] + Zmot, with the motional part a parallel RLC:
//! Res = Re·Qms/Qes, Cmes = Qes/(2π Fs Re), Lces = 1/((2π Fs)² Cmes).

use std::f64::consts::PI;

use atticus_dsp::{Complex64, nelder_mead_with_restarts};

/// Air density (kg/m³) and speed of sound (m/s) at 20 °C, for Vas.
const RHO_AIR: f64 = 1.18;
const SPEED_OF_SOUND: f64 = 343.0;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum MeasureError {
    #[error("no impedance peak with a phase zero-crossing found: is this a driver in free air?")]
    NoResonance,
    #[error("invalid input: {0}")]
    Invalid(String),
}

/// Small-signal driver parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TsParams {
    pub re_ohm: f64,
    pub le_henry: f64,
    /// Semi-inductance (eddy-current) section L2 ‖ R2; 0 = not used.
    pub l2_henry: f64,
    pub r2_ohm: f64,
    pub fs_hz: f64,
    pub qms: f64,
    pub qes: f64,
}

impl TsParams {
    pub fn qts(&self) -> f64 {
        self.qms * self.qes / (self.qms + self.qes)
    }

    /// Model impedance at `f_hz`.
    pub fn impedance(&self, f_hz: f64) -> Complex64 {
        let jw = Complex64::new(0.0, 2.0 * PI * f_hz);
        let ws = 2.0 * PI * self.fs_hz;
        let cmes = self.qes / (ws * self.re_ohm);
        let lces = 1.0 / (ws * ws * cmes);
        let res = self.re_ohm * self.qms / self.qes;
        let zmot = 1.0 / (1.0 / res + 1.0 / (jw * lces) + jw * cmes);
        let mut z = self.re_ohm + jw * self.le_henry + zmot;
        if self.l2_henry > 0.0 && self.r2_ohm > 0.0 {
            let zl2 = jw * self.l2_henry;
            z += zl2 * self.r2_ohm / (zl2 + self.r2_ohm);
        }
        z
    }
}

/// Voice-coil inductance model for the fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InductanceModel {
    /// A single inductor Le. Simple; fits poorly above a few kHz for real drivers.
    Le,
    /// Le plus an L2 ‖ R2 section (semi-inductance). Closer to real voice coils.
    LeL2R2,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TsFit {
    pub params: TsParams,
    /// RMS of 20·log10(|Z_model| / |Z_measured|) over the data, dB.
    pub rms_error_db: f64,
}

/// First estimate by the classic method: Fs at the impedance peak where the phase crosses
/// zero, Re from the minimum |Z|, Qms/Qes from the √(Re·Zmax) bandwidth, Le from the
/// reactance at the top of the data.
pub fn estimate_classic(freqs: &[f64], z: &[Complex64]) -> Result<TsParams, MeasureError> {
    let mag: Vec<f64> = z.iter().map(|v| v.norm()).collect();
    // Resonance: phase goes from + to − across the peak. Take the crossing with the largest |Z|.
    let i_fs = (1..z.len())
        .filter(|&i| z[i - 1].im > 0.0 && z[i].im <= 0.0)
        .max_by(|&a, &b| mag[a].total_cmp(&mag[b]))
        .ok_or(MeasureError::NoResonance)?;
    let re = mag.iter().copied().fold(f64::INFINITY, f64::min);
    let zmax = mag[i_fs];
    let r0 = zmax / re;
    if r0 < 1.5 {
        return Err(MeasureError::NoResonance);
    }
    let fs = freqs[i_fs];
    let level = (re * zmax).sqrt();
    // −3 dB points (|Z| = √(Re·Zmax)) left and right of the peak, interpolated in log f.
    let cross = |range: Box<dyn Iterator<Item = usize>>| -> Option<f64> {
        for i in range {
            let (a, b) = (i.min(i + 1), i + 1);
            if b >= mag.len() {
                return None;
            }
            if (mag[a] - level) * (mag[b] - level) <= 0.0 && mag[a] != mag[b] {
                let t = (level - mag[a]) / (mag[b] - mag[a]);
                return Some((freqs[a].ln() + t * (freqs[b].ln() - freqs[a].ln())).exp());
            }
        }
        None
    };
    let f1 = cross(Box::new((0..i_fs).rev())).ok_or(MeasureError::NoResonance)?;
    let f2 = cross(Box::new(i_fs..mag.len() - 1)).ok_or(MeasureError::NoResonance)?;
    let qms = fs * r0.sqrt() / (f2 - f1);
    let qes = qms / (r0 - 1.0);
    let last = z.len() - 1;
    let le = (z[last].im / (2.0 * PI * freqs[last])).max(1e-6);
    Ok(TsParams {
        re_ohm: re,
        le_henry: le,
        l2_henry: 0.0,
        r2_ohm: 0.0,
        fs_hz: fs,
        qms,
        qes,
    })
}

/// Fit T/S parameters to a measured complex impedance curve (free air). Minimises the
/// complex log error |ln(Z_model / Z_measured)|², which weighs magnitude and phase alike.
pub fn fit_ts(
    freqs: &[f64],
    z: &[Complex64],
    model: InductanceModel,
) -> Result<TsFit, MeasureError> {
    if freqs.len() != z.len() || freqs.len() < 10 {
        return Err(MeasureError::Invalid(
            "need ≥ 10 points with matching lengths".into(),
        ));
    }
    if z.iter().any(|v| !v.is_finite() || v.norm() == 0.0) {
        return Err(MeasureError::Invalid(
            "impedance must be finite and non-zero".into(),
        ));
    }
    let start = estimate_classic(freqs, z)?;
    let pack = |p: &TsParams| -> Vec<f64> {
        let mut x = vec![p.re_ohm, p.le_henry, p.fs_hz, p.qms, p.qes];
        if model == InductanceModel::LeL2R2 {
            x.extend([p.l2_henry, p.r2_ohm]);
        }
        x.iter().map(|v| v.ln()).collect()
    };
    let unpack = |x: &[f64]| -> TsParams {
        let e: Vec<f64> = x.iter().map(|v| v.exp()).collect();
        TsParams {
            re_ohm: e[0],
            le_henry: e[1],
            fs_hz: e[2],
            qms: e[3],
            qes: e[4],
            l2_henry: e.get(5).copied().unwrap_or(0.0),
            r2_ohm: e.get(6).copied().unwrap_or(0.0),
        }
    };
    let start = match model {
        InductanceModel::Le => start,
        // Split the high-frequency inductance between Le and L2, with R2 near |Z| up there.
        InductanceModel::LeL2R2 => TsParams {
            le_henry: start.le_henry * 0.5,
            l2_henry: start.le_henry,
            r2_ohm: z[z.len() - 1].norm(),
            ..start
        },
    };
    let cost = |p: &TsParams| -> f64 {
        freqs
            .iter()
            .zip(z)
            .map(|(&f, &m)| (p.impedance(f) / m).ln().norm_sqr())
            .sum::<f64>()
            / freqs.len() as f64
    };
    let mut objective = |x: &[f64]| Some(cost(&unpack(x)));
    let x = nelder_mead_with_restarts(&mut objective, pack(&start), 40_000);
    let params = unpack(&x);
    let rms_error_db = (freqs
        .iter()
        .zip(z)
        .map(|(&f, &m)| (20.0 * (params.impedance(f).norm() / m.norm()).log10()).powi(2))
        .sum::<f64>()
        / freqs.len() as f64)
        .sqrt();
    Ok(TsFit {
        params,
        rms_error_db,
    })
}

/// Moving mass, compliance and Vas from the added-mass method.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AddedMass {
    pub mms_kg: f64,
    pub cms_m_per_n: f64,
    pub vas_m3: f64,
}

fn vas(cms: f64, sd_m2: f64) -> f64 {
    RHO_AIR * SPEED_OF_SOUND * SPEED_OF_SOUND * sd_m2 * sd_m2 * cms
}

/// Single added mass: Fs drops to `fs_added_hz` with `mass_kg` on the cone.
/// Mms = M / ((Fs/Fs')² − 1), Cms = 1/((2πFs)² Mms), Vas = ρc²Sd²Cms.
pub fn added_mass_single(
    fs_hz: f64,
    fs_added_hz: f64,
    mass_kg: f64,
    sd_m2: f64,
) -> Result<AddedMass, MeasureError> {
    if !(fs_added_hz > 0.0 && fs_added_hz < fs_hz && mass_kg > 0.0 && sd_m2 > 0.0) {
        return Err(MeasureError::Invalid(
            "added mass must be > 0 and must lower Fs; Sd must be > 0".into(),
        ));
    }
    let mms = mass_kg / ((fs_hz / fs_added_hz).powi(2) - 1.0);
    let cms = 1.0 / ((2.0 * PI * fs_hz).powi(2) * mms);
    Ok(AddedMass {
        mms_kg: mms,
        cms_m_per_n: cms,
        vas_m3: vas(cms, sd_m2),
    })
}

/// Dual added mass: least-squares line through 1/ω² = Cms·Mms + Cms·M using the free-air Fs
/// (M = 0) and two (mass, Fs') measurements. Less sensitive to one bad reading.
pub fn added_mass_dual(
    fs_hz: f64,
    loaded: [(f64, f64); 2],
    sd_m2: f64,
) -> Result<AddedMass, MeasureError> {
    let pts: Vec<(f64, f64)> = std::iter::once((0.0, fs_hz))
        .chain(loaded)
        .map(|(m, f)| (m, 1.0 / (2.0 * PI * f).powi(2)))
        .collect();
    if loaded
        .iter()
        .any(|&(m, f)| !(m > 0.0 && f > 0.0 && f < fs_hz))
        || sd_m2.is_nan()
        || sd_m2 <= 0.0
    {
        return Err(MeasureError::Invalid(
            "masses must be > 0 and lower Fs".into(),
        ));
    }
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
    let sxy: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let cms = sxy / sxx;
    let mms = (my - cms * mx) / cms;
    if !(cms > 0.0 && mms > 0.0) {
        return Err(MeasureError::Invalid("inconsistent added-mass data".into()));
    }
    Ok(AddedMass {
        mms_kg: mms,
        cms_m_per_n: cms,
        vas_m3: vas(cms, sd_m2),
    })
}

/// Zobel network that cancels the voice-coil inductance: R = Re, C = Le_eff / Re², where
/// Le_eff = Le + L2 (the inductance seen at high frequency). Returns (R Ω, C F).
/// For a pure Re + jωLe coil, (Re + jωLe) ‖ (R + 1/jωC) is then exactly Re at every frequency.
pub fn zobel(p: &TsParams) -> (f64, f64) {
    let le = p.le_henry + p.l2_henry;
    (p.re_ohm, le / (p.re_ohm * p.re_ohm))
}

/// Force factor BL = √(2π Fs Mms Re / Qes), T·m.
pub fn bl_tm(p: &TsParams, mms_kg: f64) -> f64 {
    (2.0 * PI * p.fs_hz * mms_kg * p.re_ohm / p.qes).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zobel_makes_a_pure_le_coil_resistive() {
        let p = TsParams {
            re_ohm: 6.0,
            le_henry: 2.2e-3,
            l2_henry: 0.0,
            r2_ohm: 0.0,
            fs_hz: 30.0,
            qms: 3.59,
            qes: 0.36,
        };
        let (r, c) = zobel(&p);
        for f in [100.0, 1000.0, 10_000.0] {
            let jw = Complex64::new(0.0, 2.0 * PI * f);
            let coil = p.re_ohm + jw * p.le_henry;
            let zob = r + 1.0 / (jw * c);
            let total = coil * zob / (coil + zob);
            assert!(
                (total - Complex64::new(6.0, 0.0)).norm() < 1e-9,
                "{f} Hz: {total}"
            );
        }
    }

    #[test]
    fn bl_of_w200s_matches_datasheet() {
        // Datasheet: Re 6.0, Fs 30, Qes 0.36, Mms 26 g → BL 9.0 T·m.
        let p = TsParams {
            re_ohm: 6.0,
            le_henry: 0.0,
            l2_henry: 0.0,
            r2_ohm: 0.0,
            fs_hz: 30.0,
            qms: 3.59,
            qes: 0.36,
        };
        let bl = bl_tm(&p, 0.026);
        assert!((bl - 9.0).abs() < 0.2, "{bl}");
    }

    #[test]
    fn classic_estimate_is_close_before_fitting() {
        let p = TsParams {
            re_ohm: 6.0,
            le_henry: 0.5e-3,
            l2_henry: 0.0,
            r2_ohm: 0.0,
            fs_hz: 30.0,
            qms: 3.59,
            qes: 0.36,
        };
        let f = atticus_dsp::log_grid(10.0, 20_000.0, 48);
        let z: Vec<_> = f.iter().map(|&x| p.impedance(x)).collect();
        let e = estimate_classic(&f, &z).unwrap();
        assert!((e.fs_hz / 30.0 - 1.0).abs() < 0.02);
        assert!((e.qms / 3.59 - 1.0).abs() < 0.1);
    }
}
