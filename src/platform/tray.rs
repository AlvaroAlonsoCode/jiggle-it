use std::cell::RefCell;
use std::sync::Arc;

use dispatch2::DispatchQueue;
use tray_icon::menu::accelerator::{Accelerator, Code, Modifiers};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::app::Jiggler;

struct Tray {
    icon: TrayIcon,
    toggle: MenuItem,
    jiggler: Arc<Jiggler>,
}

thread_local! {
    // AppKit objects, so they live on the main thread only.
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

/// Matches the menu bar item to the current state. Safe to call from any thread.
pub fn refresh() {
    DispatchQueue::main().exec_async(refresh_now);
}

fn refresh_now() {
    TRAY.with_borrow(|tray| {
        let Some(tray) = tray else { return };
        let running = tray.jiggler.is_running();
        tray.toggle.set_text(if running { "Stop Jiggling" } else { "Start Jiggling" });
        let _ = tray.icon.set_icon_templated(Some(make_icon(running)));
        tray.icon.set_tooltip(Some(if running { "Jiggle It! (on)" } else { "Jiggle It! (off)" })).ok();
    });
}

pub fn setup(jiggler: Arc<Jiggler>, open_window: impl Fn() + Send + Sync + 'static) {
    // Shows the global shortcut next to the item; the global hotkey does the actual work.
    let shortcut = Accelerator::new(Modifiers::CONTROL | Modifiers::ALT, Code::KeyJ);
    let toggle_item = MenuItem::new("", true, Some(shortcut));
    let show = MenuItem::new("Open Jiggle It!…", true, None);
    let quit = MenuItem::new("Quit Jiggle It!", true, None);
    let menu = Menu::new();
    menu.append_items(&[
        &toggle_item,
        &PredefinedMenuItem::separator(),
        &show,
        &PredefinedMenuItem::separator(),
        &quit,
    ])
    .expect("build tray menu");

    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_icon_templated(make_icon(false))
        .build()
        .expect("create menu bar item");

    let (toggle_id, show_id, quit_id) = (toggle_item.id().clone(), show.id().clone(), quit.id().clone());
    let toggled = jiggler.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if event.id == toggle_id {
            toggled.toggle();
        } else if event.id == show_id {
            open_window();
        } else if event.id == quit_id {
            std::process::exit(0);
        }
    })));

    TRAY.set(Some(Tray { icon, toggle: toggle_item, jiggler }));
    refresh_now();
}

/// The app icon's pointer and side lines as a template image: outlined when idle, filled when jiggling.
fn make_icon(filled: bool) -> Icon {
    const WIDTH: u32 = 52;
    const HEIGHT: u32 = 44;
    const SCALE: f32 = 1.7;
    const ROUND: f32 = 1.7;
    const STROKE: f32 = 3.2;
    const POINTER: [(f32, f32); 4] = [(0.0, 0.0), (17.0, 7.0), (9.2, 9.2), (7.0, 17.0)];
    // Same offset as the app icon, so the pointer looks centred.
    const CENTER: f32 = 7.0;
    const LINE_X: f32 = 21.8;
    const LINE_HALF_HEIGHT: f32 = 8.5;
    const LINE_BULGE: f32 = 1.8;
    const LINE_WIDTH: f32 = 3.0;
    const LINE_ALPHA: f32 = 0.6;

    let (cx, cy) = (WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0);
    let pts = POINTER.map(|(x, y)| (cx + (x - CENTER) * SCALE, cy + (y - CENTER) * SCALE));

    // Signed distance to the pointer's edge, negative inside.
    let pointer_sdf = |px: f32, py: f32| {
        let mut dist = f32::MAX;
        let mut inside = false;
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let (ex, ey) = (b.0 - a.0, b.1 - a.1);
            let t = (((px - a.0) * ex + (py - a.1) * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
            dist = dist.min((px - a.0 - ex * t).hypot(py - a.1 - ey * t));
            if (a.1 > py) != (b.1 > py) && px < a.0 + (py - a.1) / (b.1 - a.1) * ex {
                inside = !inside;
            }
        }
        if inside { -dist } else { dist }
    };

    // Distance to the nearest side line. They mirror each other, so one shallow parabola covers both.
    let line_dist = |px: f32, py: f32| {
        let (x, y) = ((px - cx).abs(), py - cy);
        let ly = y.clamp(-LINE_HALF_HEIGHT, LINE_HALF_HEIGHT);
        let lx = LINE_X + LINE_BULGE * (1.0 - (ly / LINE_HALF_HEIGHT).powi(2));
        (x - lx).hypot(y - ly)
    };

    // 4x4 supersampling for anti-aliased edges.
    let mut rgba = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let mut coverage = 0.0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let (px, py) = (x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0);
                    let d = pointer_sdf(px, py);
                    if d < ROUND && (filled || d > ROUND - STROKE) {
                        coverage += 1.0;
                    } else if line_dist(px, py) < LINE_WIDTH / 2.0 {
                        coverage += LINE_ALPHA;
                    }
                }
            }
            rgba.extend_from_slice(&[0, 0, 0, (coverage * 255.0 / 16.0) as u8]);
        }
    }
    Icon::from_rgba(rgba, WIDTH, HEIGHT).expect("valid icon")
}
