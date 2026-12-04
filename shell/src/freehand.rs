//! Port of perfect-freehand 1.2.0 (MIT, Steve Ruiz): the exact version and
//! options Excalidraw 0.18.1 uses to outline freedraw strokes, so the native
//! live ink matches the element Excalidraw renders after pen-up.

use std::f64::consts::PI;

type V = [f64; 2];

const RATE_OF_PRESSURE_CHANGE: f64 = 0.275;
const FIXED_PI: f64 = PI + 1e-4;
// Excalidraw's getStroke options (size is strokeWidth * 4.25).
const THINNING: f64 = 0.6;
const SMOOTHING: f64 = 0.5;
const STREAMLINE: f64 = 0.5;

fn easing(t: f64) -> f64 {
    (t * PI / 2.0).sin()
}
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: V, s: f64) -> V {
    [a[0] * s, a[1] * s]
}
fn per(a: V) -> V {
    [a[1], -a[0]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn dist2(a: V, b: V) -> f64 {
    let d = sub(a, b);
    d[0] * d[0] + d[1] * d[1]
}
fn dist(a: V, b: V) -> f64 {
    (a[1] - b[1]).hypot(a[0] - b[0])
}
fn uni(a: V) -> V {
    mul(a, 1.0 / a[0].hypot(a[1]))
}
fn lrp(a: V, b: V, t: f64) -> V {
    add(a, mul(sub(b, a), t))
}
fn rot_around(a: V, c: V, r: f64) -> V {
    let (s, co) = r.sin_cos();
    let (px, py) = (a[0] - c[0], a[1] - c[1]);
    [px * co - py * s + c[0], px * s + py * co + c[1]]
}
fn radius(size: f64, pressure: f64) -> f64 {
    size * easing(0.5 - THINNING * (0.5 - pressure))
}

struct Point {
    point: V,
    pressure: f64,
    vector: V,
    distance: f64,
    running_length: f64,
}

/// Input points are `[x, y, pressure]`; a NaN pressure means "none given".
fn stroke_points(input: &[[f64; 3]], size: f64, last: bool) -> Vec<Point> {
    if input.is_empty() {
        return vec![];
    }
    let t = 0.15 + (1.0 - STREAMLINE) * 0.85;
    let mut n = input.to_vec();
    if n.len() == 2 {
        let c = n[1];
        n.truncate(1);
        for i in 1..5 {
            let q = lrp([n[0][0], n[0][1]], [c[0], c[1]], i as f64 / 4.0);
            n.push([q[0], q[1], f64::NAN]);
        }
    }
    if n.len() == 1 {
        n.push([n[0][0] + 1.0, n[0][1] + 1.0, n[0][2]]);
    }
    let pressure = |p: f64, missing: f64| if p >= 0.0 { p } else { missing };
    let mut out = vec![Point {
        point: [n[0][0], n[0][1]],
        pressure: pressure(n[0][2], 0.25),
        vector: [1.0, 1.0],
        distance: 0.0,
        running_length: 0.0,
    }];
    let (mut started, mut total, j) = (false, 0.0, n.len() - 1);
    let mut prev = out[0].point;
    for (c, q) in n.iter().enumerate().skip(1) {
        let p = if last && c == j { [q[0], q[1]] } else { lrp(prev, [q[0], q[1]], t) };
        if p == prev {
            continue;
        }
        let g = dist(p, prev);
        total += g;
        if c < j && !started {
            if total < size {
                continue;
            }
            started = true;
        }
        out.push(Point {
            point: p,
            pressure: pressure(q[2], 0.5),
            vector: uni(sub(prev, p)),
            distance: g,
            running_length: total,
        });
        prev = p;
    }
    out[0].vector = out.get(1).map_or([0.0, 0.0], |p| p.vector);
    out
}

fn outline_points(e: &[Point], size: f64, simulate: bool, last: bool) -> Vec<V> {
    if e.is_empty() || size <= 0.0 {
        return vec![];
    }
    let n = e.len();
    let total = e[n - 1].running_length;
    let min_dist2 = (size * SMOOTHING).powi(2);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut prev_pressure = e[..n.min(10)].iter().fold(e[0].pressure, |acc, p| {
        let mut pr = p.pressure;
        if simulate {
            let sp = (p.distance / size).min(1.0);
            let rp = (1.0 - sp).min(1.0);
            pr = (acc + (rp - acc) * (sp * RATE_OF_PRESSURE_CHANGE)).min(1.0);
        }
        (acc + pr) / 2.0
    });
    let mut r = radius(size, e[n - 1].pressure);
    let mut first_radius = None;
    let mut prev_vector = e[0].vector;
    let (mut pl, mut pr) = (e[0].point, e[0].point);
    let (mut tl, mut tr) = (pl, pr);
    let mut short = false;
    for i in 0..n {
        let Point { point, vector, distance, running_length, .. } = e[i];
        let mut pressure = e[i].pressure;
        if i < n - 1 && total - running_length < 3.0 {
            continue;
        }
        if simulate {
            let sp = (distance / size).min(1.0);
            let rp = (1.0 - sp).min(1.0);
            pressure = (prev_pressure + (rp - prev_pressure) * (sp * RATE_OF_PRESSURE_CHANGE)).min(1.0);
        }
        r = radius(size, pressure);
        first_radius.get_or_insert(r);
        r = r.max(0.01); // no tapers: taper factors are 1
        let next_vector = if i < n - 1 { e[i + 1].vector } else { vector };
        let next_dpr = if i < n - 1 { dot(vector, next_vector) } else { 1.0 };
        let prev_dpr = dot(vector, prev_vector);
        let is_point_sharp_corner = prev_dpr < 0.0 && !short;
        let is_next_sharp_corner = next_dpr < 0.0;
        if is_point_sharp_corner || is_next_sharp_corner {
            let offset = mul(per(prev_vector), r);
            let mut s = 0.0;
            while s <= 1.0 {
                tl = rot_around(sub(point, offset), point, FIXED_PI * s);
                left.push(tl);
                tr = rot_around(add(point, offset), point, FIXED_PI * -s);
                right.push(tr);
                s += 1.0 / 13.0;
            }
            pl = tl;
            pr = tr;
            if is_next_sharp_corner {
                short = true;
            }
            continue;
        }
        short = false;
        if i == n - 1 {
            let offset = mul(per(vector), r);
            left.push(sub(point, offset));
            right.push(add(point, offset));
            continue;
        }
        let offset = mul(per(lrp(next_vector, vector, next_dpr)), r);
        tl = sub(point, offset);
        if i <= 1 || dist2(pl, tl) > min_dist2 {
            left.push(tl);
            pl = tl;
        }
        tr = add(point, offset);
        if i <= 1 || dist2(pr, tr) > min_dist2 {
            right.push(tr);
            pr = tr;
        }
        prev_pressure = pressure;
        prev_vector = vector;
    }
    let first = e[0].point;
    let lastp = if n > 1 { e[n - 1].point } else { add(e[0].point, [1.0, 1.0]) };
    if n == 1 {
        // A dot: a full circle around the first point.
        let start = add(first, mul(uni(per(sub(first, lastp))), -first_radius.unwrap_or(r)));
        let mut dot = Vec::new();
        let mut s = 1.0 / 13.0;
        while s <= 1.0 {
            dot.push(rot_around(start, first, FIXED_PI * 2.0 * s));
            s += 1.0 / 13.0;
        }
        return dot;
    }
    let mut start_cap = Vec::new();
    let anchor = right.first().copied().unwrap_or(first);
    let mut s = 1.0 / 13.0;
    while s <= 1.0 {
        start_cap.push(rot_around(anchor, first, FIXED_PI * s));
        s += 1.0 / 13.0;
    }
    let mut end_cap = Vec::new();
    let direction = per([-e[n - 1].vector[0], -e[n - 1].vector[1]]);
    let start = add(lastp, mul(direction, r));
    let mut s = 1.0 / 29.0;
    while s < 1.0 {
        end_cap.push(rot_around(start, lastp, FIXED_PI * 3.0 * s));
        s += 1.0 / 29.0;
    }
    let _ = last; // tapers are off, so `last` only matters for stroke_points
    right.reverse();
    left.extend(end_cap);
    left.extend(right);
    left.extend(start_cap);
    left
}

/// Outline polygon of a freedraw stroke, in the input's coordinate space.
/// `size` is Excalidraw's `strokeWidth * 4.25`; `simulate` mirrors the
/// element's `simulatePressure` (pressure is then ignored).
pub fn outline(points: &[[f64; 3]], size: f64, simulate: bool, last: bool) -> Vec<V> {
    outline_points(&stroke_points(points, size, last), size, simulate, last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pen() -> Vec<[f64; 3]> {
        (0..24)
            .map(|i| {
                let i = i as f64;
                [i * 4.5, 30.0 * (i / 4.0).sin(), 0.2 + 0.3 * (i / 5.0).sin().abs()]
            })
            .collect()
    }

    /// Reference values from perfect-freehand 1.2.0 (node_modules) with
    /// Excalidraw's options, size 2 * 4.25.
    fn check(o: &[V], len: usize, sum: f64, first: V, last: V) {
        assert_eq!(o.len(), len);
        let s: f64 = o.iter().map(|p| p[0] + 2.0 * p[1]).sum();
        assert!((s - sum).abs() < 1e-9, "sum {s} != {sum}");
        for (a, b) in [(o[0], first), (o[o.len() - 1], last)] {
            assert!((a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12, "{a:?} != {b:?}");
        }
    }

    #[test]
    fn matches_perfect_freehand_1_2_0() {
        let size = 2.0 * 4.25;
        check(&outline(&pen(), size, false, false), 84, 3978.1084904540176,
            [3.4713046593550829, -2.1721650474407901], [3.4715218585029399, -2.1718179061146108]);
        check(&outline(&pen(), size, false, true), 84, 4302.6023152796770,
            [3.4713046593550829, -2.1721650474407901], [3.4715218585029399, -2.1718179061146108]);
        let sim: Vec<_> = pen().iter().map(|p| [p[0], p[1], f64::NAN]).collect();
        check(&outline(&sim, size, true, true), 84, 4266.8195836130617,
            [3.7973724320739350, -2.3762015952234745], [3.7976100332461975, -2.3758218460998952]);
        check(&outline(&[[5.0, 5.0, 0.4]], size, false, true), 44, 733.68542611873863,
            [9.8311780179594042, 2.1688219820405963], [7.8316611216045011, 0.16910512399780764]);
    }
}
