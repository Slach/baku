//! Per-loop UVs preserve seams and winding. Evaluate the metric in world
//! space, so nonuniform scale, skinning and other deformations count.
use super::geometry::Tri;
use glam::DVec2;
use std::f64::consts::SQRT_2;

#[derive(Clone, Copy)]
struct Metric {
    ratio: f64,
    density: f64,
    flipped: bool,
}

fn metric([p, q, r]: Tri, [u, v, w]: [DVec2; 3]) -> Option<Metric> {
    let (a, b) = (q - p, r - p);
    let twice_area = a.cross(b).length();
    if twice_area == 0. {
        return None;
    }
    // Columns of J = [v-u,w-u] * inverse([|a|, dot(a,b)/|a|; 0, area/|a|]).
    let len = a.length();
    let x = (v - u) / len;
    let y = ((w - u) * len - x * a.dot(b)) / twice_area;
    let det = (v - u).perp_dot(w - u) / twice_area;
    let trace = x.length_squared() + y.length_squared();
    // sigma_max² / |det J| avoids cancellation in the smaller eigenvalue.
    let largest = (trace + (trace * trace - 4. * det * det).max(0.).sqrt()) * 0.5;
    Some(Metric {
        ratio: largest / det.abs(),
        density: det.abs().sqrt(),
        flipped: det < 0.,
    })
}

pub(super) struct Issue {
    pub samples: usize,
    pub kind: &'static str,
    pub triangle: usize,
    pub value: f64,
    pub error: bool,
}

// Preserve every entry for snapshot I/O. In an ordinary scan, only maxima
// and their ties can ever become visible peaks; fold the other samples into
// the first winner of each kind. Keep the original loop order for ties.
pub(super) fn compact(issues: &mut Vec<Issue>) {
    for kind in ["uv_anisotropy", "uv_density", "uv_flipped", "uv_collapsed"] {
        let Some(peak) = issues
            .iter()
            .filter(|i| i.kind == kind)
            .map(|i| i.value)
            .reduce(f64::max)
        else {
            continue;
        };
        let len = issues.len();
        issues.retain(|i| i.kind != kind || i.value >= peak);
        let discarded = len - issues.len();
        let first = issues.iter_mut().find(|i| i.kind == kind).unwrap();
        first.samples += discarded;
    }
}

pub(super) fn analyze(
    len: usize,
    get: impl Fn(usize) -> (Tri, [DVec2; 3]) + Sync,
    mut emit: impl FnMut(Issue),
) {
    let mut metrics = vec![None; len];
    super::parallel_mut(&mut metrics, 16384, |i, slot| {
        let (t, uv) = get(i);
        *slot = metric(t, uv);
    });
    let mut densities: Vec<_> = metrics
        .iter()
        .flatten()
        .map(|m| m.density)
        .filter(|d| *d > 0.)
        .collect();
    let n = densities.len();
    let median = if n == 0 {
        0.
    } else {
        let (lower, mid, _) = densities.select_nth_unstable_by(n / 2, f64::total_cmp);
        let left = if n.is_multiple_of(2) {
            *lower.iter().max_by(|a, b| a.total_cmp(b)).unwrap()
        } else {
            *mid
        };
        (left + *mid) * 0.5
    };
    for (triangle, m) in metrics.into_iter().enumerate() {
        let Some(m) = m else { continue };
        let mut report = |kind, value, error| {
            emit(Issue {
                samples: 1,
                kind,
                triangle,
                value,
                error,
            })
        };
        if m.density == 0. {
            report("uv_collapsed", 1., true);
            continue;
        }
        if m.flipped {
            report("uv_flipped", 1., false);
        }
        // Changing the triangulation's first corner can introduce a few ulps
        // when building the tangent basis. Equality must stay below a strict cutoff.
        let above = |value: f64, limit: f64| value - limit > 32. * f64::EPSILON;
        if above(m.ratio, 1.5) {
            report("uv_anisotropy", m.ratio, above(m.ratio, 2.5));
        }
        let deviation = (m.density / median).max(median / m.density);
        if above(deviation, SQRT_2) {
            report("uv_density", deviation, above(deviation, 2.));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    #[test]
    fn rotation_scale_and_shear() {
        let tri = [DVec3::ZERO, DVec3::Z, DVec3::X];
        let uv = [DVec2::ZERO, DVec2::Y, -DVec2::X];
        let m = metric(tri, uv).unwrap();
        assert_eq!((m.ratio, m.density, m.flipped), (1., 1., false));
        let shear = metric(tri, [DVec2::ZERO, DVec2::X, DVec2::ONE]).unwrap();
        assert!((shear.ratio - 2.61803398875).abs() < 1e-10);
        let flipped = metric(tri, [uv[0], uv[2], uv[1]]).unwrap();
        assert!(flipped.flipped);
    }

    #[test]
    fn strict_anisotropy_cutoffs_are_independent_of_loop_order() {
        let tri = [DVec3::ZERO, DVec3::X, DVec3::Y];
        for (s, expected) in [
            (1.5, None),
            (1.5001, Some(false)),
            (2.5, Some(false)),
            (2.5001, Some(true)),
        ] {
            let uv = [DVec2::ZERO, DVec2::X * s, DVec2::Y];
            for i in 0..3 {
                let mut t = tri;
                let mut u = uv;
                t.rotate_left(i);
                u.rotate_left(i);
                let mut severity = None;
                analyze(1, |_| (t, u), |issue| severity = Some(issue.error));
                assert_eq!(severity, expected);
            }
        }
    }

    #[test]
    fn median_is_linear_and_thresholds_are_strict() {
        let tri = [DVec3::ZERO, DVec3::X, DVec3::Y];
        let mut out = vec![];
        analyze(
            5,
            |i| {
                let s = [1., 1., 1., 2., 3.][i];
                (tri, [DVec2::ZERO, DVec2::X * s, DVec2::Y * s])
            },
            |i| out.push((i.kind, i.triangle, i.error)),
        );
        assert_eq!(out, vec![("uv_density", 3, false), ("uv_density", 4, true)]);
    }
}
