//! GOAL.md G2 acceptance tests: known systems applied to a log sweep must be recovered.
//! All synthetic, no hardware.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test code

use std::f64::consts::PI;

use atticus_dsp::{
    Complex64, Deconvolver, FreqResponse, LogSweep, MinPhaseOptions, Resampler, excess_delay_s,
    find_peak, log_grid, min_phase, min_phase_uniform,
};

const FS: f64 = 48_000.0;

/// 5 s, 10 Hz–22 kHz: long enough that the pre-roll covers the band-edge kernel (ADR 002).
fn sweep() -> LogSweep {
    LogSweep::new(10.0, 22_000.0, 5.0, FS).unwrap()
}

/// Direct-form biquad, used as the "system under test".
#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 3], // a[0] == 1
}

impl Biquad {
    /// RBJ cookbook 2nd-order Butterworth (Q = 1/√2) high- or low-pass.
    fn butterworth(f0: f64, highpass: bool) -> Self {
        let w0 = 2.0 * PI * f0 / FS;
        let alpha = w0.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let c = w0.cos();
        let a0 = 1.0 + alpha;
        let (b0, b1) = if highpass {
            ((1.0 + c) / 2.0, -(1.0 + c))
        } else {
            ((1.0 - c) / 2.0, 1.0 - c)
        };
        Biquad {
            b: [b0 / a0, b1 / a0, b0 / a0],
            a: [1.0, -2.0 * c / a0, (1.0 - alpha) / a0],
        }
    }

    /// RBJ peaking EQ; minimum phase for any gain.
    fn peaking(f0: f64, q: f64, gain_db: f64) -> Self {
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / FS;
        let alpha = w0.sin() / (2.0 * q);
        let c = w0.cos();
        let a0 = 1.0 + alpha / a;
        Biquad {
            b: [
                (1.0 + alpha * a) / a0,
                -2.0 * c / a0,
                (1.0 - alpha * a) / a0,
            ],
            a: [1.0, -2.0 * c / a0, (1.0 - alpha / a) / a0],
        }
    }

    fn process(&self, x: &[f64], extra: usize) -> Vec<f64> {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        let mut out = Vec::with_capacity(x.len() + extra);
        for &xn in x.iter().chain(std::iter::repeat_n(&0.0, extra)) {
            let y =
                self.b[0] * xn + self.b[1] * x1 + self.b[2] * x2 - self.a[1] * y1 - self.a[2] * y2;
            (x2, x1, y2, y1) = (x1, xn, y1, y);
            out.push(y);
        }
        out
    }

    fn response(&self, f_hz: f64) -> Complex64 {
        let z1 = Complex64::from_polar(1.0, -2.0 * PI * f_hz / FS);
        let z2 = z1 * z1;
        (self.b[0] + self.b[1] * z1 + self.b[2] * z2) / (1.0 + self.a[1] * z1 + self.a[2] * z2)
    }
}

fn db(z: Complex64) -> f64 {
    20.0 * z.norm().log10()
}

/// Smallest angle between two phases in degrees.
fn phase_diff_deg(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

#[test]
fn pure_delay_is_recovered_to_one_sample() {
    let s = sweep();
    let x = s.generate();
    for delay in [0usize, 1, 37, 4800] {
        let mut rec = vec![0.0; delay];
        rec.extend_from_slice(&x);
        rec.extend(std::iter::repeat_n(0.0, 1000));
        let dec = Deconvolver::new(&s, rec.len()).unwrap();
        let ir = dec.impulse_response(&rec, 0, 16_384).unwrap();
        let peak = find_peak(&ir.samples).unwrap();
        assert_eq!(peak.index, delay, "delay {delay}");
        assert!((peak.position - delay as f64).abs() <= 1.0);
    }
}

#[test]
fn gain_is_recovered_within_0_01_db_in_band() {
    let s = sweep();
    let gain: f64 = 0.3162; // ≈ −10 dB
    let rec: Vec<f64> = s.generate().iter().map(|v| v * gain).collect();
    let dec = Deconvolver::new(&s, rec.len()).unwrap();
    let ir = dec
        .impulse_response(&rec, dec.max_pre_roll(), 32_768)
        .unwrap();
    let fr = ir.frequency_response(65_536).unwrap();
    let expected = 20.0 * gain.log10();
    for (f, v) in fr.freqs.iter().zip(&fr.values) {
        if (20.0..=20_000.0).contains(f) {
            assert!((db(*v) - expected).abs() < 0.01, "{f} Hz: {} dB", db(*v));
        }
    }
}

#[test]
fn butterworth_hp_and_lp_recovered_within_0_1_db_and_2_degrees() {
    let s = sweep();
    let x = s.generate();
    for highpass in [true, false] {
        let filt = Biquad::butterworth(1000.0, highpass);
        let rec = filt.process(&x, 4800);
        let dec = Deconvolver::new(&s, rec.len()).unwrap();
        let ir = dec
            .impulse_response(&rec, dec.max_pre_roll(), 32_768)
            .unwrap();
        let fr = ir.frequency_response(65_536).unwrap();
        for (f, v) in fr.freqs.iter().zip(&fr.values) {
            if !(50.0..=10_000.0).contains(f) {
                continue;
            }
            let truth = filt.response(*f);
            assert!((db(*v) - db(truth)).abs() < 0.1, "hp={highpass} {f} Hz mag");
            let pd = phase_diff_deg(v.arg().to_degrees(), truth.arg().to_degrees());
            assert!(pd < 2.0, "hp={highpass} {f} Hz phase off by {pd}°");
        }
    }
}

#[test]
fn harmonic_distortion_lands_before_t0_and_is_discarded() {
    let s = sweep();
    let x = s.generate();
    // Memoryless 2nd-order nonlinearity. At −30 dBFS the x² term is ~10 % of x.
    let distorted: Vec<f64> = x.iter().map(|v| v + 3.0 * v * v).collect();
    let dec = Deconvolver::new(&s, x.len()).unwrap();
    let pre = dec.max_pre_roll();
    let clean = dec.impulse_response(&x, pre, 8192).unwrap();
    let dist = dec.impulse_response(&distorted, pre, 8192).unwrap();
    let peak = find_peak(&clean.samples).unwrap().value.abs();
    assert_eq!(dist.t0_index, pre);

    // Inside the kept window the distortion changes nothing that matters.
    let max_diff = |a: &[f64], b: &[f64]| {
        a.iter()
            .zip(b)
            .fold(0.0f64, |m, (p, q)| m.max((p - q).abs()))
    };
    assert!(max_diff(&clean.samples, &dist.samples) < 1e-3 * peak);

    // It does exist: further back, around −harmonic_offset(2), the two IRs differ clearly.
    let off2 = (s.harmonic_offset_s(2) * FS) as usize;
    let wide = 2 * off2;
    let clean_w = dec.impulse_response(&x, wide, 16).unwrap();
    let dist_w = dec.impulse_response(&distorted, wide, 16).unwrap();
    let around = wide - off2 - 200..wide - off2 + 200;
    let d = max_diff(&clean_w.samples[around.clone()], &dist_w.samples[around]);
    assert!(d > 0.01 * peak, "2nd harmonic IR not found ({d})");
}

#[test]
fn drift_of_20_ppm_over_10_s_is_compensated_to_under_one_sample() {
    let reference = LogSweep::new(200.0, 20_000.0, 0.5, FS).unwrap();
    let spacing_s = 10.0;
    let spacing = (spacing_s * FS) as usize;
    for ppm in [20.0, -20.0] {
        let eps = ppm * 1e-6;
        // Capture clock runs at FS·(1+eps): sample n is taken at true time n / (FS·(1+eps)).
        let total = spacing + (reference.duration_s * FS) as usize + 4800;
        let rec: Vec<f64> = (0..total)
            .map(|n| {
                let t = n as f64 / (FS * (1.0 + eps));
                reference.value_at(t) + reference.value_at(t - spacing_s)
            })
            .collect();
        let dec = Deconvolver::new(&reference, rec.len()).unwrap();
        let half = spacing / 2;
        let (p1, p2) = peak_pair(&dec, &rec, half);

        let measured = p2 - p1;
        let est_eps = measured / spacing as f64 - 1.0;
        assert!(
            (est_eps - eps).abs() < 0.5e-6,
            "estimated {} ppm",
            est_eps * 1e6
        );

        // Before compensation the second peak is ~9.6 samples off; after, < 1 sample.
        assert!((measured - spacing as f64).abs() > 5.0);
        let fixed = Resampler::default().resample(&rec, 1.0 + est_eps);
        let dec = Deconvolver::new(&reference, fixed.len()).unwrap();
        let (q1, q2) = peak_pair(&dec, &fixed, half);
        assert!(
            ((q2 - q1) - spacing as f64).abs() < 1.0,
            "{ppm} ppm: {}",
            q2 - q1
        );
    }
}

/// Sub-sample positions (relative to t0) of the peaks before and after `half`.
fn peak_pair(dec: &Deconvolver, rec: &[f64], half: usize) -> (f64, f64) {
    let pre = dec.max_pre_roll();
    let ir = dec.impulse_response(rec, pre, rec.len() - 1).unwrap();
    let split = pre + half;
    let p1 = find_peak(&ir.samples[..split]).unwrap().position - pre as f64;
    let p2 = find_peak(&ir.samples[split..]).unwrap().position + half as f64;
    (p1, p2)
}

#[test]
fn min_phase_of_min_phase_filter_matches_true_phase_within_1_degree() {
    let n_fft = 65_536;
    for filt in [
        Biquad::peaking(1000.0, 2.0, 6.0),
        Biquad::peaking(150.0, 0.7, -8.0),
    ] {
        let mag: Vec<f64> = (0..=n_fft / 2)
            .map(|k| filt.response(k as f64 * FS / n_fft as f64).norm())
            .collect();
        let mp = min_phase_uniform(&mag).unwrap();
        for (k, v) in mp.iter().enumerate() {
            let f = k as f64 * FS / n_fft as f64;
            if !(10.0..=20_000.0).contains(&f) {
                continue;
            }
            let pd = phase_diff_deg(v.arg().to_degrees(), filt.response(f).arg().to_degrees());
            assert!(pd < 1.0, "{f} Hz: {pd}°");
        }
    }
}

#[test]
fn min_phase_from_log_grid_and_excess_delay() {
    let filt = Biquad::peaking(1000.0, 2.0, 6.0);
    let delay_s = 100.0 / FS;
    let grid = log_grid(10.0, 20_000.0, 96);
    let measured = FreqResponse {
        values: grid
            .iter()
            .map(|&f| filt.response(f) * Complex64::from_polar(1.0, -2.0 * PI * f * delay_s))
            .collect(),
        freqs: grid,
    };
    let opts = MinPhaseOptions {
        n_fft: 65_536,
        sample_rate_hz: FS,
    };
    let mp = min_phase(&measured, &opts).unwrap();
    for (f, v) in mp.freqs.iter().zip(&mp.values) {
        if (20.0..=15_000.0).contains(f) {
            let pd = phase_diff_deg(v.arg().to_degrees(), filt.response(*f).arg().to_degrees());
            assert!(pd < 1.0, "{f} Hz: {pd}°");
        }
    }
    let d = excess_delay_s(&measured, &mp, 200.0, 10_000.0).unwrap();
    // 0.1 µs ≈ 0.005 samples: a regression over a smooth excess phase does far better.
    assert!(
        (d - delay_s).abs() < 0.1e-6,
        "excess delay {d} s vs {delay_s} s"
    );
}
