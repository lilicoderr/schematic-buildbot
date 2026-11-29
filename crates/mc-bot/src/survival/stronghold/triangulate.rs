//! Locating a stronghold from thrown eyes of ender: pure geometry on the horizontal plane.
//! A throw is a point and the direction the eye flew; two or more lines give the estimate.

use crate::world::Vec3;

pub type P = (f64, f64);

/// Smallest horizontal travel (blocks) from which a direction is trusted.
pub const MIN_TRAVEL: f64 = 1.5;
/// Lines closer than this to parallel (sine of the angle between them) are not intersected.
pub const MIN_SINE: f64 = 0.04; // about 2.3 degrees: 200 blocks apart seen from 2500 away is 4.6
/// Throws should be at least this far apart.
pub const MIN_SEPARATION: f64 = 200.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Throw {
    pub from: P,
    /// Unit direction (x, z).
    pub dir: P,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub at: P,
    /// Root mean square distance of the estimate from the throw lines.
    pub spread: f64,
}

/// The throw an eye's first positions describe, `None` when it did not travel far enough.
pub fn throw_from_samples(samples: &[Vec3]) -> Option<Throw> {
    let (a, b) = (samples.first()?, samples.last()?);
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let len = dx.hypot(dz);
    (len >= MIN_TRAVEL).then_some(Throw { from: (a.x, a.z), dir: (dx / len, dz / len) })
}

fn cross(a: P, b: P) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

/// Where two throw lines meet, only when both point at it and they are not near parallel.
pub fn intersect(a: &Throw, b: &Throw) -> Option<P> {
    let det = cross(a.dir, b.dir);
    if det.abs() < MIN_SINE {
        return None;
    }
    let w = (b.from.0 - a.from.0, b.from.1 - a.from.1);
    let t = cross(w, b.dir) / det;
    let s = cross(w, a.dir) / det;
    (t > 0.0 && s > 0.0).then_some((a.from.0 + a.dir.0 * t, a.from.1 + a.dir.1 * t))
}

/// Distance of `p` from the line of `t` and how far along the throw it lies.
pub fn offset(t: &Throw, p: P) -> (f64, f64) {
    let w = (p.0 - t.from.0, p.1 - t.from.1);
    (cross(t.dir, w).abs(), w.0 * t.dir.0 + w.1 * t.dir.1)
}

/// The point nearest to all lines (least squares); every line must point at it.
pub fn estimate(throws: &[Throw]) -> Option<Estimate> {
    if throws.len() < 2 {
        return None;
    }
    // sum of (I - d d^T) p = sum of (I - d d^T) from
    let (mut a, mut b, mut d) = (0.0, 0.0, 0.0);
    let (mut rx, mut rz) = (0.0, 0.0);
    for t in throws {
        let (m00, m01, m11) = (1.0 - t.dir.0 * t.dir.0, -t.dir.0 * t.dir.1, 1.0 - t.dir.1 * t.dir.1);
        a += m00;
        b += m01;
        d += m11;
        rx += m00 * t.from.0 + m01 * t.from.1;
        rz += m01 * t.from.0 + m11 * t.from.1;
    }
    let det = a * d - b * b;
    if det.abs() < MIN_SINE * MIN_SINE {
        return None;
    }
    let at = ((d * rx - b * rz) / det, (a * rz - b * rx) / det);
    let mut sum = 0.0;
    for t in throws {
        let (dist, along) = offset(t, at);
        if along <= 0.0 {
            return None;
        }
        sum += dist * dist;
    }
    Some(Estimate { at, spread: (sum / throws.len() as f64).sqrt() })
}

/// Where to stand for the next throw: `dist` blocks sideways of the first throw's start.
pub fn next_throw_spot(first: &Throw, dist: f64, left: bool) -> P {
    let side = if left { (first.dir.1, -first.dir.0) } else { (-first.dir.1, first.dir.0) };
    (first.from.0 + side.0 * dist, first.from.1 + side.1 * dist)
}

/// The seed's stronghold that the throw lines fit best, within `tolerance` blocks of every line.
pub fn snap(throws: &[Throw], strongholds: &[(i32, i32)], tolerance: f64) -> Option<(i32, i32)> {
    let fit = |s: &(i32, i32)| -> Option<f64> {
        let p = (f64::from(s.0), f64::from(s.1));
        let mut sum = 0.0;
        for t in throws {
            let (dist, along) = offset(t, p);
            if along <= 0.0 || dist > tolerance {
                return None;
            }
            sum += dist;
        }
        Some(sum)
    };
    strongholds.iter().filter_map(|s| fit(s).map(|f| (f, *s))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|f| f.1)
}

/// Whether `p` lies in one of the stronghold rings around the world origin (some slack).
pub fn ring_plausible(p: P) -> bool {
    let r = p.0.hypot(p.1);
    (0..8).any(|k| {
        let lo = 1280.0 + 3072.0 * f64::from(k);
        r >= lo - 200.0 && r <= lo + 1536.0 + 200.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aim(from: P, at: P) -> Throw {
        let (dx, dz) = (at.0 - from.0, at.1 - from.1);
        let l = dx.hypot(dz);
        Throw { from, dir: (dx / l, dz / l) }
    }

    /// Deterministic wobble of `deg * k` degrees.
    fn noisy(t: Throw, deg: f64, k: f64) -> Throw {
        let a = t.dir.1.atan2(t.dir.0) + (deg * k).to_radians();
        Throw { from: t.from, dir: (a.cos(), a.sin()) }
    }

    #[test]
    fn two_exact_throws_meet_at_the_target() {
        let target = (1500.0, -2200.0);
        let (a, b) = (aim((0.0, 0.0), target), aim((300.0, 50.0), target));
        let e = estimate(&[a, b]).unwrap();
        assert!((e.at.0 - 1500.0).abs() < 1e-6 && (e.at.1 + 2200.0).abs() < 1e-6);
        let p = intersect(&a, &b).unwrap();
        assert!((p.0 - 1500.0).abs() < 1e-6);
    }

    #[test]
    fn a_tenth_of_a_degree_stays_within_150_blocks() {
        let target = (-1800.0, 1900.0);
        let a = noisy(aim((0.0, 0.0), target), 0.1, 1.0);
        let spot = next_throw_spot(&a, 250.0, true);
        let b = noisy(aim(spot, target), 0.1, -1.0);
        let e = estimate(&[a, b]).unwrap();
        let err = (e.at.0 - target.0).hypot(e.at.1 - target.1);
        assert!(err < 150.0, "error {err}");
    }

    #[test]
    fn near_parallel_lines_are_refused() {
        let target = (2000.0, 0.0);
        let a = aim((0.0, 0.0), target);
        let b = aim((0.0, 10.0), target);
        assert!(intersect(&a, &b).is_none());
        assert!(estimate(&[a, b]).is_none());
    }

    #[test]
    fn a_line_pointing_away_is_refused() {
        let a = Throw { from: (0.0, 0.0), dir: (1.0, 0.0) };
        let b = Throw { from: (100.0, 100.0), dir: (0.0, 1.0) };
        assert!(intersect(&a, &b).is_none());
    }

    #[test]
    fn three_throws_average_out_noise() {
        let target = (2400.0, 800.0);
        let a = noisy(aim((0.0, 0.0), target), 0.3, 1.0);
        let b = noisy(aim((100.0, 400.0), target), 0.3, -1.0);
        let c = noisy(aim((200.0, -300.0), target), 0.3, 0.5);
        let e = estimate(&[a, b, c]).unwrap();
        assert!((e.at.0 - target.0).hypot(e.at.1 - target.1) < 120.0);
        assert!(e.spread < 30.0);
    }

    #[test]
    fn next_spot_is_perpendicular_and_far() {
        let a = Throw { from: (10.0, 20.0), dir: (1.0, 0.0) };
        let s = next_throw_spot(&a, 220.0, false);
        assert!((s.0 - 10.0).abs() < 1e-9 && (s.1 - 240.0).abs() < 1e-9);
        let l = next_throw_spot(&a, 220.0, true);
        assert!((l.1 + 200.0).abs() < 1e-9);
    }

    #[test]
    fn samples_give_a_direction_or_nothing() {
        let v = |x: f64, z: f64| Vec3::new(x, 70.0, z);
        let t = throw_from_samples(&[v(0.0, 0.0), v(3.0, 4.0)]).unwrap();
        assert!((t.dir.0 - 0.6).abs() < 1e-9 && (t.dir.1 - 0.8).abs() < 1e-9);
        assert!(throw_from_samples(&[v(0.0, 0.0), v(0.5, 0.5)]).is_none());
        assert!(throw_from_samples(&[]).is_none());
    }

    #[test]
    fn snap_picks_the_seed_stronghold_on_the_lines() {
        let target = (1500.0, -2200.0);
        let a = noisy(aim((0.0, 0.0), target), 0.1, 1.0);
        let b = noisy(aim((300.0, 50.0), target), 0.1, -1.0);
        let seeds = [(-1600, 1400), (1480, -2190), (2600, 900), (1900, -2000)];
        assert_eq!(snap(&[a, b], &seeds, 40.0), Some((1480, -2190)));
        assert_eq!(snap(&[a, b], &[(-1600, 1400)], 40.0), None);
    }

    #[test]
    fn rings() {
        assert!(ring_plausible((1500.0, -2200.0)));
        assert!(!ring_plausible((100.0, 100.0)));
        assert!(!ring_plausible((3600.0, 0.0)));
    }
}
