//! The shim reports crossing counts and bounds, not segments or distances.
//! Index the same evaluated triangles lazily for those measurements.
use glam::DVec3 as Point;

pub(super) type Tri = [Point; 3];

#[derive(Clone, Copy)]
pub(super) struct Bounds(pub Point, pub Point);

impl Bounds {
    pub fn of(points: &[Point]) -> Self {
        points
            .iter()
            .fold(Self(Point::MAX, Point::MIN), |Self(lo, hi), &p| {
                Self(lo.min(p), hi.max(p))
            })
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.0.cmple(other.1).all() && self.1.cmpge(other.0).all()
    }

    fn distance_squared(self, p: Point) -> f64 {
        p.distance_squared(p.clamp(self.0, self.1))
    }
}

struct Node {
    bounds: Bounds,
    children: Option<Box<[Node; 2]>>,
    range: std::ops::Range<usize>,
}

impl Node {
    fn build(tris: &mut [Tri], start: usize, depth: usize) -> Self {
        let bounds = Bounds::of(tris.as_flattened());
        let range = start..start + tris.len();
        let children = (tris.len() > 8).then(|| {
            let axis = (bounds.1 - bounds.0).max_position();
            let mid = tris.len() / 2;
            let key = |t: &Tri| t[0][axis] + t[1][axis] + t[2][axis];
            tris.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
            let (left, right) = tris.split_at_mut(mid);
            // Partition first: the traversal order determines both the sample
            // stride and the order of floating-point outline additions.
            let mut build = || Self::build(left, start, depth + 1);
            let mut right = || Self::build(right, start + mid, depth + 1);
            Box::new(if mid >= 32768 && depth < 2 {
                std::thread::scope(|s| {
                    let left = s.spawn(build);
                    let right = right();
                    [left.join().unwrap(), right]
                })
            } else {
                [build(), right()]
            })
        });
        Self {
            bounds,
            children,
            range,
        }
    }

    fn visit(&self, tris: &[Tri], test: &impl Fn(Bounds) -> bool, f: &mut impl FnMut(Tri)) {
        if !test(self.bounds) {
            return;
        }
        if let Some(children) = &self.children {
            for child in children.iter() {
                child.visit(tris, test, f);
            }
        } else {
            for &t in &tris[self.range.clone()] {
                f(t);
            }
        }
    }

    fn nearest(&self, tris: &[Tri], p: Point, best: &mut f64) {
        if self.bounds.distance_squared(p) >= *best {
            return;
        }
        if let Some(children) = &self.children {
            let i = usize::from(
                children[0].bounds.distance_squared(p) > children[1].bounds.distance_squared(p),
            );
            children[i].nearest(tris, p, best);
            children[1 - i].nearest(tris, p, best);
        } else {
            for &t in &tris[self.range.clone()] {
                *best = best.min(distance_squared(t, p));
            }
        }
    }
}

fn edges([a, b, c]: Tri) -> [(Point, Point); 3] {
    [(a, b), (b, c), (c, a)]
}

fn normal([a, b, c]: Tri) -> Point {
    (b - a).cross(c - a)
}

fn distance_squared(t: Tri, p: Point) -> f64 {
    let n = normal(t);
    if n.length_squared() > 0.
        && edges(t)
            .iter()
            .all(|&(a, b)| n.dot((b - a).cross(p - a)) >= 0.)
    {
        return n.dot(p - t[0]).powi(2) / n.length_squared();
    }
    edges(t)
        .into_iter()
        .map(|(a, b)| {
            let d = b - a;
            let u = ((p - a).dot(d) / d.length_squared()).clamp(0., 1.);
            p.distance_squared(a + d * u)
        })
        .fold(f64::INFINITY, f64::min)
}

// Slice each triangle by the other's plane, then overlap the two intervals
// along the line common to both planes. Strict straddling excludes touch.
fn segment(a: Tri, b: Tri) -> Option<(Point, Point)> {
    let dir = normal(a).cross(normal(b)).try_normalize()?;
    let slice = |t: Tri, plane: Tri| {
        let n = normal(plane);
        let d = t.map(|p| (p - plane[0]).dot(n));
        if !d.iter().any(|&x| x < 0.) || !d.iter().any(|&x| x > 0.) {
            return None;
        }
        let mut pts = [Point::ZERO; 2];
        let mut count = 0;
        for i in 0..3 {
            let j = (i + 1) % 3;
            if (d[i] < 0.) != (d[j] < 0.) {
                pts[count] = t[i].lerp(t[j], d[i] / (d[i] - d[j]));
                count += 1;
            }
        }
        if pts[0].dot(dir) > pts[1].dot(dir) {
            pts.swap(0, 1);
        }
        Some(pts)
    };
    let [a0, a1] = slice(a, b)?;
    let [b0, b1] = slice(b, a)?;
    let lo = if a0.dot(dir) > b0.dot(dir) { a0 } else { b0 };
    let hi = if a1.dot(dir) < b1.dot(dir) { a1 } else { b1 };
    ((hi - lo).dot(dir) > 0.).then_some((lo, hi))
}

pub(super) struct Surface {
    root: Node,
    tris: Vec<Tri>,
    closed: bool,
}

impl Surface {
    pub fn new(points: &[Point], faces: &[[usize; 3]]) -> Self {
        let mut tris: Vec<_> = faces.iter().map(|face| face.map(|i| points[i])).collect();
        // Blender indices are non-negative i32s. Pack each undirected edge
        // into one word and check exact multiplicity without a hash table.
        let closed = || {
            let mut edges = Vec::with_capacity(3 * faces.len());
            for &[a, b, c] in faces {
                for (u, v) in [(a, b), (b, c), (c, a)] {
                    edges.push(((u.min(v) as u64) << 32) | u.max(v) as u64);
                }
            }
            edges.sort_unstable();
            edges.chunk_by(|a, b| a == b).all(|group| group.len() == 2)
        };
        let (root, closed) = if faces.len() >= 32768 {
            std::thread::scope(|s| {
                let check = s.spawn(closed);
                (Node::build(&mut tris, 0, 0), check.join().unwrap())
            })
        } else {
            (Node::build(&mut tris, 0, 0), closed())
        };
        Self { root, closed, tris }
    }

    // Signed exits minus entries: an inward shell subtracts a cavity rather
    // than filling it. Discard ambiguous rays instead of merging nearby hits
    // (which would lose real intersections through very thin walls).
    fn winding(&self, p: Point, dir: Point) -> Option<i64> {
        let intersects = |Bounds(lo, hi): Bounds| {
            ((lo - p) / dir).max_element().max(0.) <= ((hi - p) / dir).min_element()
        };
        let mut winding = 0;
        let mut grazed = false;
        self.root.visit(&self.tris, &intersects, &mut |[a, b, c]| {
            let h = dir.cross(c - a);
            let det = (b - a).dot(h);
            if det == 0. {
                return;
            }
            let u = (p - a).dot(h) / det;
            let q = (p - a).cross(b - a);
            let v = dir.dot(q) / det;
            let edge = u.min(v).min(1. - u - v);
            if edge >= -1e-10 && (c - a).dot(q) / det > 0. {
                if edge <= 1e-10 {
                    grazed = true;
                } else {
                    winding += if det < 0. { 1 } else { -1 };
                }
            }
        });
        (!grazed).then_some(winding)
    }

    fn depth(&self, p: Point) -> Option<f64> {
        if !self.closed || !p.cmpge(self.root.bounds.0).all() || !p.cmple(self.root.bounds.1).all()
        {
            return None;
        }
        let winding = [
            Point::new(1., 0.61982371, 0.37139531),
            Point::new(0.27182818, 1., 0.73205081),
            Point::new(0.41421356, 0.14159265, 1.),
        ]
        .into_iter()
        .find_map(|dir| self.winding(p, dir))?;
        if winding <= 0 {
            return None;
        }
        let mut d = f64::INFINITY;
        self.root.nearest(&self.tris, p, &mut d);
        let eps = (self.root.bounds.1 - self.root.bounds.0).max_element() * 1e-8;
        (d > eps * eps).then(|| d.sqrt())
    }

    fn sample_inside(&self, other: &Self, depths: &mut Vec<f64>) -> bool {
        if !other.closed {
            return false;
        }
        let start = depths.len();
        // Vertices, edge midpoints and face interiors also cover coarse boxes
        // with no strictly interior vertices. Bound work on dense meshes.
        let stride = self.tris.len().div_ceil(4096).max(1);
        for &t in self.tris.iter().step_by(stride) {
            for (a, b) in edges(t) {
                depths.extend(other.depth(a));
                depths.extend(other.depth((a + b) * 0.5));
            }
            depths.extend(other.depth((t[0] + t[1] + t[2]) / 3.));
        }
        depths.len() > start
    }

    pub fn measure(&self, other: &Self, crossings: u64, mm: f64) -> Option<Measurement> {
        let mut depths = vec![];
        let a_in_b = self.sample_inside(other, &mut depths);
        let b_in_a = other.sample_inside(self, &mut depths);
        if crossings == 0 && !a_in_b && !b_in_a {
            return None;
        }
        let mut outline = 0.;
        let mut contacts = vec![];
        if crossings > 0 {
            for &a in &self.tris {
                let bounds = Bounds::of(&a);
                other
                    .root
                    .visit(&other.tris, &|b| bounds.overlaps(b), &mut |b| {
                        if let Some((lo, hi)) = segment(a, b) {
                            outline += lo.distance(hi);
                            // Probe just inside narrow crossings that miss the regular samples.
                            let mid = (lo + hi) * 0.5;
                            // Probe actual seams, not empty corners of their bounding box.
                            if contacts.len() < 48 {
                                contacts.extend([lo, mid, hi]);
                            }
                            for (t, solid) in [(a, other), (b, self)] {
                                for p in t {
                                    for f in [0.5, 0.125, 0.03125, 0.0078125] {
                                        if let Some(d) = solid.depth(mid.lerp(p, f)) {
                                            depths.push(d);
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    });
            }
        }
        let p95 = depths.len().saturating_sub(1) * 95 / 100;
        let (max, p95) = if depths.is_empty() {
            (None, None)
        } else {
            let (_, value, above) = depths.select_nth_unstable_by(p95, f64::total_cmp);
            let largest = above.iter().copied().fold(*value, f64::max);
            (Some(largest * mm), Some(*value * mm))
        };
        Some(Measurement {
            contacts,
            a_in_b,
            b_in_a,
            outline_mm: outline * mm,
            max,
            p95,
        })
    }
}

pub(super) struct Measurement {
    pub contacts: Vec<Point>,
    pub a_in_b: bool,
    pub b_in_a: bool,
    pub outline_mm: f64,
    pub max: Option<f64>,
    pub p95: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shell(
        lo: Point,
        hi: Point,
        inward: bool,
        points: &mut Vec<Point>,
        faces: &mut Vec<[usize; 3]>,
    ) {
        let base = points.len();
        for z in [lo.z, hi.z] {
            for (x, y) in [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)] {
                points.push(Point::new(x, y, z));
            }
        }
        for [a, b, c, d] in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [5, 1, 2, 6],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ] {
            for mut t in [[a, b, c], [a, c, d]] {
                if inward {
                    t.reverse();
                }
                faces.push(t.map(|i| base + i));
            }
        }
    }

    #[test]
    fn oriented_room_and_diagonal() {
        let (mut points, mut faces) = (vec![], vec![]);
        shell(
            Point::splat(-350.),
            Point::splat(350.),
            false,
            &mut points,
            &mut faces,
        );
        assert_eq!(Surface::new(&points, &faces).depth(Point::ZERO), Some(350.));
        // The first ray exits the cavity exactly on the inner X wall's diagonal.
        shell(
            Point::new(-200., -176., -11.),
            Point::new(200., 242., 291.),
            true,
            &mut points,
            &mut faces,
        );
        let room = Surface::new(&points, &faces);
        assert_eq!(room.depth(Point::ZERO), None);
        assert_eq!(room.depth(Point::X * 250.), Some(50.));
        let (mut points, mut faces) = (vec![], vec![]);
        shell(
            Point::splat(-2.),
            Point::splat(2.),
            true,
            &mut points,
            &mut faces,
        );
        assert_eq!(Surface::new(&points, &faces).depth(Point::ZERO), None);
    }

    #[test]
    fn outline_is_segment_length_not_box_perimeter() {
        let a = [Point::ZERO, Point::X * 2., Point::Y * 2.];
        let b = [
            Point::new(0.5, 0., -1.),
            Point::new(0.5, 0., 1.),
            Point::new(0.5, 3., 0.),
        ];
        let (lo, hi) = segment(a, b).unwrap();
        assert!((lo.distance(hi) - 1.5).abs() < 1e-9);
        assert!(segment(a, a).is_none());
        assert_eq!(distance_squared(a, Point::new(2., 2., 1.)), 3.);
    }
}
