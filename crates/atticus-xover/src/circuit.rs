//! Circuit: driver paths in parallel on an ideal voltage source, each a ladder of elements
//! (docs/decisions/003-ladder-abcd-solver.md).

use std::f64::consts::PI;

use atticus_dsp::{Complex64, unwrap_phase};

use crate::driver::DriverModel;
use crate::element::{Element, Stage};
use crate::error::XoverError;

/// One driver with its filter network.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub name: String,
    /// From the amplifier towards the driver.
    pub elements: Vec<Element>,
    pub driver: DriverModel,
    /// Reverse the driver's polarity.
    pub inverted: bool,
    /// Extra acoustic delay (acoustic offset), seconds; positive = later.
    pub delay_s: f64,
}

impl Path {
    pub fn new(name: impl Into<String>, elements: Vec<Element>, driver: DriverModel) -> Self {
        Self {
            name: name.into(),
            elements,
            driver,
            inverted: false,
            delay_s: 0.0,
        }
    }
}

/// A complete crossover on one frequency grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Circuit {
    freqs: Vec<f64>,
    pub paths: Vec<Path>,
}

/// Simulation output for one path.
#[derive(Debug, Clone, PartialEq)]
pub struct PathResult {
    /// V_driver / V_in.
    pub voltage_transfer: Vec<Complex64>,
    /// Sound pressure at the simulated input voltage, with polarity and delay applied.
    pub acoustic: Vec<Complex64>,
    /// Impedance looking into this path from the amplifier.
    pub input_impedance: Vec<Complex64>,
    /// Power per element, `[element][frequency]`, watts at the simulated input voltage.
    pub element_power_w: Vec<Vec<f64>>,
    /// Power delivered to the driver, watts.
    pub driver_power_w: Vec<f64>,
}

/// Simulation output for the whole circuit.
#[derive(Debug, Clone, PartialEq)]
pub struct SimResult {
    pub freqs: Vec<f64>,
    pub paths: Vec<PathResult>,
    /// Complex sum of all paths' `acoustic`.
    pub sum: Vec<Complex64>,
    /// Impedance the amplifier sees.
    pub system_impedance: Vec<Complex64>,
}

impl Circuit {
    /// Validate and build. Every driver must be on exactly the `freqs` grid.
    pub fn new(freqs: Vec<f64>, paths: Vec<Path>) -> Result<Self, XoverError> {
        if freqs.is_empty() || freqs.iter().any(|f| !f.is_finite() || *f <= 0.0) {
            return Err(XoverError::Invalid("frequencies must be > 0".into()));
        }
        if paths.is_empty() {
            return Err(XoverError::Invalid(
                "a circuit needs at least one path".into(),
            ));
        }
        for p in &paths {
            if p.driver.freqs != freqs {
                return Err(XoverError::Invalid(format!(
                    "driver '{}' is on a different frequency grid",
                    p.name
                )));
            }
            if !p.delay_s.is_finite() {
                return Err(XoverError::Invalid(format!(
                    "delay of '{}' is not finite",
                    p.name
                )));
            }
            for e in &p.elements {
                e.validate()?;
            }
        }
        Ok(Self { freqs, paths })
    }

    pub fn freqs(&self) -> &[f64] {
        &self.freqs
    }

    /// Simulate at `input_voltage` (V RMS at the amplifier terminals).
    pub fn simulate(&self, input_voltage: f64) -> Result<SimResult, XoverError> {
        if !(input_voltage.is_finite() && input_voltage > 0.0) {
            return Err(XoverError::Invalid("input voltage must be > 0".into()));
        }
        // Elements can be edited through `paths`; re-check before solving.
        for p in &self.paths {
            for e in &p.elements {
                e.validate()?;
            }
        }
        let n = self.freqs.len();
        let paths: Vec<PathResult> = self
            .paths
            .iter()
            .map(|p| solve_path(p, &self.freqs, input_voltage))
            .collect();
        let sum = (0..n)
            .map(|i| paths.iter().map(|p| p.acoustic[i]).sum())
            .collect();
        let system_impedance = (0..n)
            .map(|i| {
                let y: Complex64 = paths.iter().map(|p| 1.0 / p.input_impedance[i]).sum();
                1.0 / y
            })
            .collect();
        Ok(SimResult {
            freqs: self.freqs.clone(),
            paths,
            sum,
            system_impedance,
        })
    }
}

/// Walk from the driver back to the amplifier with a unit driver voltage, then scale.
fn solve_path(path: &Path, freqs: &[f64], v_in: f64) -> PathResult {
    let n = freqs.len();
    let n_el = path.elements.len();
    let mut out = PathResult {
        voltage_transfer: Vec::with_capacity(n),
        acoustic: Vec::with_capacity(n),
        input_impedance: Vec::with_capacity(n),
        element_power_w: vec![Vec::with_capacity(n); n_el],
        driver_power_w: Vec::with_capacity(n),
    };
    let polarity = if path.inverted { -1.0 } else { 1.0 };
    let mut unit_power = vec![0.0; n_el];
    for (i, &f) in freqs.iter().enumerate() {
        let w = 2.0 * PI * f;
        let z_load = path.driver.impedance_ohm[i];
        let mut v = Complex64::new(1.0, 0.0);
        let mut cur = v / z_load;
        for (k, e) in path.elements.iter().enumerate().rev() {
            let mut p = 0.0;
            for stage in e.stages(w).iter().rev().flatten() {
                match *stage {
                    Stage::Series(z) => {
                        p += cur.norm_sqr() * z.re;
                        v += cur * z;
                    }
                    Stage::Shunt(z) => {
                        let i_sh = v / z;
                        p += (v * i_sh.conj()).re;
                        cur += i_sh;
                    }
                }
            }
            unit_power[k] = p;
        }
        // Scale the unit solution so the input voltage is v_in.
        let h = 1.0 / v;
        let scale2 = (v_in * h).norm_sqr();
        out.voltage_transfer.push(h);
        out.input_impedance.push(v / cur);
        for (k, p) in unit_power.iter().enumerate() {
            out.element_power_w[k].push(p * scale2);
        }
        out.driver_power_w.push(scale2 * (1.0 / z_load).re);
        let delay = Complex64::from_polar(1.0, -w * path.delay_s);
        out.acoustic.push(
            path.driver.pressure[i] * h * (v_in / path.driver.ref_voltage) * polarity * delay,
        );
    }
    out
}

/// Group delay −dφ/dω in seconds (central differences on the unwrapped phase).
pub fn group_delay_s(freqs: &[f64], values: &[Complex64]) -> Vec<f64> {
    let n = freqs.len().min(values.len());
    if n < 2 {
        return vec![0.0; n];
    }
    let phase = unwrap_phase(&values[..n].iter().map(|v| v.arg()).collect::<Vec<_>>());
    (0..n)
        .map(|i| {
            let (a, b) = if i == 0 {
                (0, 1)
            } else if i == n - 1 {
                (n - 2, n - 1)
            } else {
                (i - 1, i + 1)
            };
            -(phase[b] - phase[a]) / (2.0 * PI * (freqs[b] - freqs[a]))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_delay_of_pure_delay() {
        let freqs: Vec<f64> = (1..200).map(|k| k as f64 * 10.0).collect();
        let d = 0.25e-3;
        let vals: Vec<Complex64> = freqs
            .iter()
            .map(|f| Complex64::from_polar(1.0, -2.0 * PI * f * d))
            .collect();
        for g in group_delay_s(&freqs, &vals) {
            assert!((g - d).abs() < 1e-12);
        }
    }

    #[test]
    fn rejects_mismatched_grid_and_bad_elements() {
        let f1 = vec![100.0, 200.0];
        let drv = DriverModel::resistor(&[100.0], 8.0);
        assert!(Circuit::new(f1.clone(), vec![Path::new("x", vec![], drv)]).is_err());
        let drv = DriverModel::resistor(&f1, 8.0);
        let bad = Path::new("x", vec![Element::SeriesR { r_ohm: -1.0 }], drv);
        assert!(Circuit::new(f1.clone(), vec![bad]).is_err());
        assert!(Circuit::new(f1, vec![]).is_err());
    }
}
