use std::thread;
use std::time::{Duration, Instant};

use core_graphics::display::CGDisplay;
use core_graphics::event::{CGEvent, CGEventTapLocation, CGEventType, CGMouseButton, EventField};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use fastrand::Rng;

use super::accessibility;
use super::log::log;
use crate::domain::motion::{Area, Plan, Point, Stroke};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: CGEventSourceStateID, event_type: u32) -> f64;
}

/// Time since the last keyboard, mouse or trackpad input, ours included.
pub fn idle_time() -> Duration {
    const ANY_INPUT: u32 = !0;
    let secs = unsafe { CGEventSourceSecondsSinceLastEventType(CGEventSourceStateID::HIDSystemState, ANY_INPUT) };
    Duration::try_from_secs_f64(secs).unwrap_or_default()
}

/// Moves the pointer about `distance` and returns once it's there. Real HID events reset the
/// system idle timer, which a plain cursor warp doesn't.
pub fn jiggle(distance: f64) {
    let Ok(source) = CGEventSource::new(CGEventSourceStateID::HIDSystemState) else { return };
    let Some(start) = location(&source) else { return };
    let mut rng = Rng::new();
    let plan = Plan::new(start, distance, &display_around(start), &mut rng);
    for stroke in &plan.strokes {
        thread::sleep(stroke.pause);
        glide(&source, stroke, &mut rng);
    }

    let (target, end) = (plan.target, location(&source).unwrap_or(start));
    log(&format!(
        "jiggle: allowed={} from ({:.0},{:.0}) target ({:.0},{:.0}) now ({:.0},{:.0})",
        accessibility::is_allowed(), start.x, start.y, target.x, target.y, end.x, end.y
    ));
}

fn location(source: &CGEventSource) -> Option<Point> {
    let p = CGEvent::new(source.clone()).ok()?.location();
    Some(Point { x: p.x, y: p.y })
}

/// The display the pointer is on, minus a small border.
fn display_around(p: Point) -> Area {
    let bounds = CGDisplay::displays_with_point(CGPoint::new(p.x, p.y), 1)
        .ok()
        .and_then(|(ids, n)| (n > 0).then(|| CGDisplay::new(ids[0])))
        .unwrap_or_else(CGDisplay::main)
        .bounds();
    let (origin, size) = (bounds.origin, bounds.size);
    Area {
        min: Point { x: origin.x + 5.0, y: origin.y + 5.0 },
        max: Point { x: origin.x + size.width - 5.0, y: origin.y + size.height - 5.0 },
    }
}

/// Posts a stroke as mouse events at an uneven ~125 Hz, like a USB mouse.
fn glide(source: &CGEventSource, stroke: &Stroke, rng: &mut Rng) {
    let began = Instant::now();
    let mut last = stroke.from.round();
    loop {
        thread::sleep(Duration::from_micros(rng.u64(6_000..11_000)));
        let elapsed = began.elapsed();
        let pos = stroke.at(elapsed, rng);
        if pos != last {
            post_move(source, pos, (pos.x - last.x) as i64, (pos.y - last.y) as i64);
            last = pos;
        }
        if elapsed >= stroke.duration {
            return;
        }
    }
}

fn post_move(source: &CGEventSource, to: Point, dx: i64, dy: i64) {
    let to = CGPoint::new(to.x, to.y);
    let Ok(ev) = CGEvent::new_mouse_event(source.clone(), CGEventType::MouseMoved, to, CGMouseButton::Left) else {
        return;
    };
    // Real mouse events carry the relative motion too; apps that read deltas would see none otherwise.
    ev.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_X, dx);
    ev.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_Y, dy);
    ev.post(CGEventTapLocation::HID);
}
