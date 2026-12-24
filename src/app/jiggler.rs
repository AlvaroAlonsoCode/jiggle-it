use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::domain::session::{Session, Settings, Tick};

/// The one running session, shared by the window, the menu bar, the shortcut and the worker.
pub struct Jiggler {
    session: Mutex<Session>,
    on_change: Box<dyn Fn() + Send + Sync>,
}

impl Jiggler {
    /// `on_change` runs on whichever thread made the change.
    pub fn new(on_change: impl Fn() + Send + Sync + 'static) -> Self {
        Self { session: Mutex::default(), on_change: Box::new(on_change) }
    }

    pub fn is_running(&self) -> bool {
        self.session().is_running()
    }

    pub fn toggle(&self) {
        let mut session = self.session();
        if session.is_running() { session.stop() } else { session.start(Instant::now()) }
        drop(session);
        (self.on_change)();
    }

    pub fn configure(&self, settings: Settings) {
        self.session().settings = settings;
    }

    pub fn remaining(&self) -> Option<Duration> {
        self.session().remaining(Instant::now())
    }

    pub fn last_move(&self) -> Option<Instant> {
        self.session().last_move()
    }

    /// Called a few times a second. Returns how far to move the pointer when a move is due.
    pub fn tick(&self, now: Instant, idle: Duration) -> Option<f64> {
        let tick = self.session().tick(now, idle, &mut fastrand::Rng::new());
        match tick {
            Tick::Nothing => None,
            Tick::Move(distance) => Some(distance),
            Tick::TimeUp => {
                (self.on_change)();
                None
            }
        }
    }

    pub fn moved(&self) {
        self.session().moved(Instant::now());
        (self.on_change)();
    }

    fn session(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn counting() -> (Jiggler, Arc<AtomicUsize>) {
        let changes = Arc::new(AtomicUsize::new(0));
        let counter = changes.clone();
        (Jiggler::new(move || { counter.fetch_add(1, Ordering::SeqCst); }), changes)
    }

    #[test]
    fn toggle_starts_and_stops() {
        let (jiggler, changes) = counting();
        jiggler.toggle();
        assert!(jiggler.is_running());
        jiggler.toggle();
        assert!(!jiggler.is_running());
        assert_eq!(changes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn asks_for_a_move_after_enough_idle_time() {
        let (jiggler, _) = counting();
        jiggler.configure(Settings { limit: None, interval: MINUTE, distance: 70.0 });
        assert_eq!(jiggler.tick(Instant::now(), MINUTE * 2), None);
        jiggler.toggle();
        assert_eq!(jiggler.tick(Instant::now(), Duration::ZERO), None);
        assert_eq!(jiggler.tick(Instant::now(), MINUTE * 2), Some(70.0));
        assert_eq!(jiggler.last_move(), None);
        jiggler.moved();
        assert!(jiggler.last_move().is_some());
    }

    #[test]
    fn reports_when_the_time_is_up() {
        let (jiggler, changes) = counting();
        jiggler.configure(Settings { limit: Some(MINUTE), ..Default::default() });
        jiggler.toggle();
        assert!(jiggler.remaining().is_some());
        assert_eq!(jiggler.tick(Instant::now() + MINUTE * 2, MINUTE * 2), None);
        assert!(!jiggler.is_running());
        assert_eq!(changes.load(Ordering::SeqCst), 2);
    }
}
