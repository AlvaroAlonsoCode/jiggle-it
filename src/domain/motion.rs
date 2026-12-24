//! Moves the way a hand would: a random distance, along slight curves, fast in the middle and
//! slow at both ends, sometimes overshooting and correcting.

use std::f64::consts::TAU;
use std::time::Duration;

use fastrand::Rng;

use super::rand_range;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn round(self) -> Self {
        Self { x: self.x.round(), y: self.y.round() }
    }
}

/// Where the pointer may go.
pub struct Area {
    pub min: Point,
    pub max: Point,
}

impl Area {
    fn clamp(&self, p: Point) -> Point {
        Point { x: p.x.clamp(self.min.x, self.max.x), y: p.y.clamp(self.min.y, self.max.y) }
    }
}

pub struct Plan {
    pub target: Point,
    pub strokes: Vec<Stroke>,
}

impl Plan {
    /// A move from `start` that covers about `distance`.
    pub fn new(start: Point, distance: f64, area: &Area, rng: &mut Rng) -> Self {
        let distance = distance * rand_range(rng, 0.5, 1.5);
        let angle = rng.f64() * TAU;
        let target = area.clamp(Point { x: start.x + distance * angle.cos(), y: start.y + distance * angle.sin() });
        let mut plan = Self { target, strokes: Vec::new() };

        let mut pos = start;
        let mut pause = Duration::ZERO;
        if rng.f64() < 0.3 {
            let overshoot = rand_range(rng, 1.04, 1.12);
            let past = area.clamp(Point {
                x: start.x + (target.x - start.x) * overshoot,
                y: start.y + (target.y - start.y) * overshoot,
            });
            pos = plan.stroke(pause, pos, past, rng);
            pause = Duration::from_millis(rng.u64(40..120));
        }
        pos = plan.stroke(pause, pos, target, rng);

        // Hands rarely stop dead: a few small drifts after arriving.
        for _ in 0..rng.usize(0..3) {
            let pause = Duration::from_millis(rng.u64(120..450));
            let drift = area.clamp(Point { x: pos.x + gauss(rng, 6.0), y: pos.y + gauss(rng, 6.0) });
            pos = plan.stroke(pause, pos, drift, rng);
        }
        plan
    }

    /// Adds a stroke, unless it's too short to notice. Returns where the pointer ends up.
    fn stroke(&mut self, pause: Duration, from: Point, to: Point, rng: &mut Rng) -> Point {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let length = dx.hypot(dy);
        if length < 1.0 {
            return from;
        }
        // Bend the path sideways by up to a fifth of its length.
        let bend = gauss(rng, 0.1) * length;
        let ctrl = Point { x: from.x + dx / 2.0 - dy / length * bend, y: from.y + dy / 2.0 + dx / length * bend };
        // Longer moves take longer, but not proportionally.
        let millis = (120.0 + 28.0 * length.sqrt() * rand_range(rng, 0.8, 1.25)).min(1200.0);
        self.strokes.push(Stroke { pause, from, ctrl, to, duration: Duration::from_secs_f64(millis / 1000.0) });
        to.round()
    }
}

pub struct Stroke {
    /// How long to rest before it.
    pub pause: Duration,
    pub from: Point,
    ctrl: Point,
    to: Point,
    pub duration: Duration,
}

impl Stroke {
    /// Where the pointer is, in whole pixels, this long into the stroke.
    pub fn at(&self, elapsed: Duration, rng: &mut Rng) -> Point {
        let t = elapsed.div_duration_f64(self.duration).min(1.0);
        // Minimum-jerk profile: the speed curve of a relaxed arm movement.
        let s = t * t * t * (10.0 - 15.0 * t + 6.0 * t * t);
        let (u, v) = ((1.0 - s) * (1.0 - s), 2.0 * (1.0 - s) * s);
        let jitter = if t < 1.0 { 0.35 } else { 0.0 };
        Point {
            x: u * self.from.x + v * self.ctrl.x + s * s * self.to.x + gauss(rng, jitter),
            y: u * self.from.y + v * self.ctrl.y + s * s * self.to.y + gauss(rng, jitter),
        }
        .round()
    }
}

/// Normally distributed noise (Box-Muller).
fn gauss(rng: &mut Rng, sigma: f64) -> f64 {
    let u = rng.f64().max(f64::MIN_POSITIVE);
    sigma * (-2.0 * u.ln()).sqrt() * (TAU * rng.f64()).cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area { min: Point { x: 5.0, y: 5.0 }, max: Point { x: 1435.0, y: 895.0 } };
    const CENTRE: Point = Point { x: 720.0, y: 450.0 };

    fn distance(a: Point, b: Point) -> f64 {
        (a.x - b.x).hypot(a.y - b.y)
    }

    #[test]
    fn target_is_half_to_one_and_a_half_times_the_distance_away() {
        for seed in 0..500 {
            let plan = Plan::new(CENTRE, 100.0, &SCREEN, &mut Rng::with_seed(seed));
            let length = distance(CENTRE, plan.target);
            assert!((49.9..150.1).contains(&length), "seed {seed}: {length}");
        }
    }

    #[test]
    fn stays_on_the_screen() {
        for seed in 0..500 {
            let plan = Plan::new(SCREEN.min, 1000.0, &SCREEN, &mut Rng::with_seed(seed));
            for end in plan.strokes.iter().map(|s| s.to).chain([plan.target]) {
                assert_eq!(end, SCREEN.clamp(end), "seed {seed}");
            }
        }
    }

    #[test]
    fn strokes_follow_on_from_each_other() {
        for seed in 0..500 {
            let mut rng = Rng::with_seed(seed);
            let plan = Plan::new(CENTRE, 100.0, &SCREEN, &mut rng);
            assert_eq!(plan.strokes[0].from, CENTRE);
            for pair in plan.strokes.windows(2) {
                assert_eq!(pair[0].at(pair[0].duration, &mut rng), pair[1].from, "seed {seed}");
            }
        }
    }

    #[test]
    fn a_stroke_starts_slowly_and_lands_exactly() {
        let mut rng = Rng::with_seed(1);
        let plan = Plan::new(CENTRE, 400.0, &SCREEN, &mut rng);
        let stroke = &plan.strokes[0];
        let length = distance(stroke.from, stroke.to);
        assert!(distance(stroke.from, stroke.at(stroke.duration / 10, &mut rng)) < length * 0.05);
        assert_eq!(stroke.at(stroke.duration * 2, &mut rng), stroke.to.round());
    }
}
