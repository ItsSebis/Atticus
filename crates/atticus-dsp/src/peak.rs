//! Impulse-response peak detection with sub-sample refinement.

use crate::resample::Resampler;

/// Location of the largest |sample|.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Peak {
    /// Index of the largest |sample|.
    pub index: usize,
    /// Sub-sample position of the band-limited peak, within ±1 of `index`.
    pub position: f64,
    /// Sample value at `index` (keeps the sign, i.e. polarity).
    pub value: f64,
}

/// Find the peak of |x|. The sub-sample position maximises the windowed-sinc
/// interpolation of |x| by golden-section search in [index − 1, index + 1].
pub fn find_peak(x: &[f64]) -> Option<Peak> {
    let (index, &value) = x
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
    let r = Resampler::default();
    let f = |t: f64| r.value_at(x, t).abs();
    let (mut a, mut b) = (index as f64 - 1.0, index as f64 + 1.0);
    let g = (5f64.sqrt() - 1.0) / 2.0;
    let mut c = b - g * (b - a);
    let mut d = a + g * (b - a);
    let (mut fc, mut fd) = (f(c), f(d));
    for _ in 0..60 {
        if fc > fd {
            b = d;
            d = c;
            fd = fc;
            c = b - g * (b - a);
            fc = f(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + g * (b - a);
            fd = f(d);
        }
    }
    Some(Peak {
        index,
        position: (a + b) / 2.0,
        value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// Band-limited impulse (sinc) centred at a fractional position.
    fn sinc_at(center: f64, len: usize) -> Vec<f64> {
        (0..len)
            .map(|i| {
                let d = i as f64 - center;
                if d == 0.0 {
                    1.0
                } else {
                    (0.9 * PI * d).sin() / (0.9 * PI * d)
                }
            })
            .collect()
    }

    #[test]
    fn finds_fractional_peak_positions() {
        for center in [100.0, 100.25, 100.5, 100.8] {
            let p = find_peak(&sinc_at(center, 200)).unwrap();
            assert!(
                (p.position - center).abs() < 0.01,
                "{center}: {}",
                p.position
            );
        }
    }

    #[test]
    fn keeps_negative_polarity() {
        let x: Vec<f64> = sinc_at(50.0, 100).iter().map(|v| -v).collect();
        let p = find_peak(&x).unwrap();
        assert_eq!(p.index, 50);
        assert!(p.value < 0.0);
    }

    #[test]
    fn empty_input_has_no_peak() {
        assert_eq!(find_peak(&[]), None);
    }
}
