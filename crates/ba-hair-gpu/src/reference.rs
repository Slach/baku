//! Independent static elastica in angle coordinates. No time integration,
//! GPU or shader constants. Midpoint quadrature, damped Newton in f64.
use crate::{Binding, Error, Fibre};
#[derive(Debug, Clone)]
pub struct Equilibrium {
    pub angles: Vec<f64>,
    pub lengths: Vec<f64>,
    pub tip: [f64; 2],
    pub force: [f64; 2],
    pub moment: f64,
    pub residual: f64,
}
impl Equilibrium {
    pub fn sample(&self, s: f64) -> [f64; 2] {
        let mut a = s;
        let mut out = [0., 0.];
        for (&theta, &l) in self.angles.iter().zip(&self.lengths) {
            let step = l.min(a);
            out[0] += step * theta.sin();
            out[1] += step * theta.cos();
            a -= step;
            if a <= 0. {
                break;
            }
        }
        out
    }
    pub fn angle(&self, s: f64) -> f64 {
        let [a, b] = self.sample(s - 0.005);
        let [x, y] = self.sample(s + 0.005);
        (x - a).atan2(y - b)
    }
}
pub fn settle(
    lengths: &[f64],
    f: Fibre,
    gravity: f64,
    tangent: f64,
    boundary: Binding,
    load: [f64; 2],
) -> Result<Equilibrium, Error> {
    f.validate()?;
    let n = lengths.len();
    if n < 2 || lengths.iter().any(|&l| !(1e-6..=0.25).contains(&l)) {
        return Err(Error::Invalid("invalid elastica quadrature"));
    }
    let l = lengths.iter().sum::<f64>();
    let w = gravity * f.mass_per_metre();
    let k0 = boundary.rotational_stiffness(f, lengths[0]);
    let mut theta = vec![0.; n];
    let (mut a, mut b, mut r) = (vec![0.; n], vec![0.; n], vec![0.; n]);
    let mut residual = 0.;
    for _ in 0..80 {
        let mut s = 0.;
        residual = 0.;
        for i in 0..n {
            let li = lengths[i];
            let behind = l - s - li * 0.5;
            s += li;
            let force = w * behind + load[1];
            let (si, co) = f64::sin_cos(theta[i]);
            let left = if i == 0 {
                k0
            } else {
                2. * f.ei() / (li + lengths[i - 1])
            };
            let right = if i + 1 == n {
                0.
            } else {
                2. * f.ei() / (li + lengths[i + 1])
            };
            let prev = if i == 0 { tangent } else { theta[i - 1] };
            r[i] = li * (load[0] * co - force * si)
                + left * (prev - theta[i])
                + right * (theta.get(i + 1).copied().unwrap_or_default() - theta[i]);
            residual = f64::max(residual, r[i].abs());
            a[i] = li * (load[0] * si + force * co) + left + right;
            b[i] = -right;
            if i > 0 {
                let m = -left / a[i - 1];
                a[i] -= m * b[i - 1];
                r[i] -= m * r[i - 1];
            }
            if a[i] <= 0. {
                return Err(Error::Invalid("unsupported buckling branch"));
            }
        }
        if residual < 1e-17 {
            break;
        }
        for i in (0..n).rev() {
            r[i] = (r[i] - b[i] * r.get(i + 1).copied().unwrap_or_default()) / a[i];
            theta[i] += r[i].clamp(-0.45, 0.45);
        }
    }
    if !residual.is_finite() || residual > 1e-13 {
        return Err(Error::Invalid("equilibrium did not converge"));
    }
    let mut result = Equilibrium {
        moment: k0 * (tangent - theta[0]),
        angles: theta,
        lengths: lengths.to_vec(),
        tip: [0.; 2],
        force: [-load[0], -load[1] - l * w],
        residual,
    };
    result.tip = result.sample(l);
    Ok(result)
}

/// Connected visible interval about a labelled centre. Missing or clipped
/// sidebanks are an invalid measurement, not a zero-width part.
pub fn part_width(visibility: &[f64], center: usize, pitch_mm: f64) -> Result<f64, Error> {
    if center == 0
        || center + 1 >= visibility.len()
        || !pitch_mm.is_finite()
        || pitch_mm <= 0.
        || visibility.iter().any(|x| !(0.0..=1.).contains(x))
    {
        return Err(Error::Invalid("invalid coverage scan"));
    }
    if visibility[center] <= 0.5 {
        return Ok(0.);
    }
    let mut a = center;
    let mut b = center;
    while a > 0 && visibility[a - 1] > 0.5 {
        a -= 1
    }
    while b + 1 < visibility.len() && visibility[b + 1] > 0.5 {
        b += 1
    }
    if a == 0 || b + 1 == visibility.len() {
        return Err(Error::Invalid("open part; missing bank"));
    }
    Ok((b - a + 1) as f64 * pitch_mm)
}
