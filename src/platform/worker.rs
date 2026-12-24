use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use super::pointer;
use crate::app::Jiggler;

/// Moves the pointer in the background whenever the jiggler says so.
pub fn spawn(jiggler: Arc<Jiggler>) {
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_millis(250));
            if let Some(distance) = jiggler.tick(Instant::now(), pointer::idle_time()) {
                pointer::jiggle(distance);
                jiggler.moved();
            }
        }
    });
}
