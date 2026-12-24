use std::time::{Duration, Instant};

use fastrand::Rng;

use super::rand_range;

#[derive(Clone)]
pub struct Settings {
    /// None means run until stopped.
    pub limit: Option<Duration>,
    pub interval: Duration,
    /// How far the pointer travels, in points.
    pub distance: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { limit: None, interval: Duration::from_secs(30), distance: 20.0 }
    }
}

#[derive(Debug, PartialEq)]
pub enum Tick {
    Nothing,
    /// Move the pointer about this far.
    Move(f64),
    /// The time limit was reached and the session stopped.
    TimeUp,
}

#[derive(Default)]
pub struct Session {
    pub settings: Settings,
    running: bool,
    deadline: Option<Instant>,
    last_move: Option<Instant>,
    /// How long the machine has to sit untouched before the next move. Our own moves reset the
    /// idle clock too, so while you're away they still come about once per wait.
    wait: Option<Duration>,
}

impl Session {
    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn start(&mut self, now: Instant) {
        self.running = true;
        self.deadline = self.settings.limit.map(|limit| now + limit);
        self.wait = None;
    }

    pub fn stop(&mut self) {
        self.running = false;
        self.deadline = None;
    }

    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.deadline.map(|deadline| deadline.saturating_duration_since(now))
    }

    pub fn last_move(&self) -> Option<Instant> {
        self.last_move
    }

    pub fn moved(&mut self, now: Instant) {
        self.last_move = Some(now);
    }

    /// `idle` is the time since the last input of any kind.
    pub fn tick(&mut self, now: Instant, idle: Duration, rng: &mut Rng) -> Tick {
        if !self.running {
            return Tick::Nothing;
        }
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.stop();
            return Tick::TimeUp;
        }
        let interval = self.settings.interval;
        if idle < *self.wait.get_or_insert_with(|| next_wait(interval, rng)) {
            return Tick::Nothing;
        }
        self.wait = None;
        Tick::Move(self.settings.distance)
    }
}

/// The wait before the next move: the chosen interval give or take 40%, so moves don't land on a beat.
fn next_wait(interval: Duration, rng: &mut Rng) -> Duration {
    interval.mul_f64(rand_range(rng, 0.6, 1.4))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn started(limit: Option<Duration>, now: Instant) -> Session {
        let settings = Settings { limit, interval: MINUTE, distance: 50.0 };
        let mut session = Session { settings, ..Default::default() };
        session.start(now);
        session
    }

    #[test]
    fn does_nothing_until_started() {
        let mut session = Session::default();
        assert_eq!(session.tick(Instant::now(), MINUTE * 60, &mut Rng::with_seed(1)), Tick::Nothing);
    }

    #[test]
    fn moves_within_forty_percent_of_the_interval() {
        let now = Instant::now();
        for seed in 0..200 {
            let mut rng = Rng::with_seed(seed);
            let mut session = started(None, now);
            assert_eq!(session.tick(now, MINUTE.mul_f64(0.59), &mut rng), Tick::Nothing);
            assert_eq!(session.tick(now, MINUTE.mul_f64(1.41), &mut rng), Tick::Move(50.0));
        }
    }

    #[test]
    fn waits_again_after_a_move() {
        let now = Instant::now();
        let mut rng = Rng::with_seed(1);
        let mut session = started(None, now);
        assert_eq!(session.tick(now, MINUTE * 2, &mut rng), Tick::Move(50.0));
        assert_eq!(session.tick(now, Duration::ZERO, &mut rng), Tick::Nothing);
    }

    #[test]
    fn stops_at_the_limit() {
        let now = Instant::now();
        let mut rng = Rng::with_seed(1);
        let mut session = started(Some(MINUTE), now);
        assert_eq!(session.remaining(now + MINUTE / 4), Some(MINUTE * 3 / 4));
        assert_eq!(session.tick(now + MINUTE - Duration::from_millis(1), Duration::ZERO, &mut rng), Tick::Nothing);
        assert_eq!(session.tick(now + MINUTE, MINUTE * 2, &mut rng), Tick::TimeUp);
        assert!(!session.is_running());
        assert_eq!(session.remaining(now), None);
    }

    #[test]
    fn runs_on_without_a_limit() {
        let now = Instant::now();
        let mut session = started(None, now);
        assert_eq!(session.remaining(now), None);
        assert_eq!(session.tick(now + MINUTE * 10_000, Duration::ZERO, &mut Rng::with_seed(1)), Tick::Nothing);
        assert!(session.is_running());
    }
}
