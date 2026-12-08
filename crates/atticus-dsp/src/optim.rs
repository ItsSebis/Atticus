//! Derivative-free minimisation (Nelder–Mead), shared by the crossover optimiser and the
//! T/S parameter fit.

/// Minimise `f` with Nelder–Mead (α = 1, γ = 2, ρ = ½, σ = ½), restarted around the best
/// point with a smaller simplex while that still helps. `f` returns `None` to stop (cancel).
pub fn nelder_mead_with_restarts(
    f: &mut dyn FnMut(&[f64]) -> Option<f64>,
    x0: Vec<f64>,
    max_evals: usize,
) -> Vec<f64> {
    let mut best = x0;
    let Some(mut best_f) = f(&best) else {
        return best;
    };
    let mut step = 0.3; // ≈ ±35 % on the first simplex
    let mut used = 1usize;
    for _ in 0..8 {
        let Some((x, fx, n)) = nelder_mead(f, &best, best_f, step, max_evals.saturating_sub(used))
        else {
            return best;
        };
        used += n;
        let improved = fx < best_f * (1.0 - 1e-9) - 1e-15;
        if fx < best_f {
            best = x;
            best_f = fx;
        }
        if !improved || used >= max_evals {
            break;
        }
        step *= 0.5;
    }
    best
}

/// One Nelder–Mead run. Returns (best x, best f, evaluations) or `None` when cancelled.
fn nelder_mead(
    f: &mut dyn FnMut(&[f64]) -> Option<f64>,
    x0: &[f64],
    f0: f64,
    step: f64,
    max_evals: usize,
) -> Option<(Vec<f64>, f64, usize)> {
    let n = x0.len();
    let mut simplex: Vec<(Vec<f64>, f64)> = Vec::with_capacity(n + 1);
    simplex.push((x0.to_vec(), f0));
    let mut evals = 0;
    for i in 0..n {
        let mut x = x0.to_vec();
        x[i] += step;
        let fx = f(&x)?;
        evals += 1;
        simplex.push((x, fx));
    }
    while evals < max_evals {
        simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (f_best, f_worst) = (simplex[0].1, simplex[n].1);
        let size = simplex[1..]
            .iter()
            .map(|(x, _)| {
                x.iter()
                    .zip(&simplex[0].0)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f64::max)
            })
            .fold(0.0, f64::max);
        if (f_worst - f_best).abs() <= 1e-12 * (1.0 + f_best.abs()) && size < 1e-7 {
            break;
        }
        let centroid: Vec<f64> = (0..n)
            .map(|j| simplex[..n].iter().map(|(x, _)| x[j]).sum::<f64>() / n as f64)
            .collect();
        let along = |t: f64| -> Vec<f64> {
            centroid
                .iter()
                .zip(&simplex[n].0)
                .map(|(c, w)| c + t * (w - c))
                .collect()
        };
        let xr = along(-1.0);
        let fr = f(&xr)?;
        evals += 1;
        if fr < simplex[0].1 {
            let xe = along(-2.0);
            let fe = f(&xe)?;
            evals += 1;
            simplex[n] = if fe < fr { (xe, fe) } else { (xr, fr) };
        } else if fr < simplex[n - 1].1 {
            simplex[n] = (xr, fr);
        } else {
            let (xc, fc) = if fr < f_worst {
                let xc = along(-0.5);
                let fc = f(&xc)?;
                (xc, fc)
            } else {
                let xc = along(0.5);
                let fc = f(&xc)?;
                (xc, fc)
            };
            evals += 1;
            if fc < fr.min(f_worst) {
                simplex[n] = (xc, fc);
            } else {
                // Shrink towards the best point.
                let x_best = simplex[0].0.clone();
                for item in simplex.iter_mut().skip(1) {
                    let x: Vec<f64> = item
                        .0
                        .iter()
                        .zip(&x_best)
                        .map(|(a, b)| b + 0.5 * (a - b))
                        .collect();
                    let fx = f(&x)?;
                    evals += 1;
                    *item = (x, fx);
                }
            }
        }
    }
    simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (x, fx) = simplex.swap_remove(0);
    Some((x, fx, evals))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nelder_mead_finds_rosenbrock_minimum() {
        let mut f = |x: &[f64]| Some((1.0 - x[0]).powi(2) + 100.0 * (x[1] - x[0] * x[0]).powi(2));
        let x = nelder_mead_with_restarts(&mut f, vec![-1.2, 1.0], 20_000);
        assert!(
            (x[0] - 1.0).abs() < 1e-4 && (x[1] - 1.0).abs() < 1e-4,
            "{x:?}"
        );
    }
}
