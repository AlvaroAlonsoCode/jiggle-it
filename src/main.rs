//! Jiggle It! keeps a Mac awake by moving the pointer like a hand would.
//!
//! `ui` and `platform` use `app`, `app` uses `domain`, and nothing points back outwards.

mod app;
mod domain;
mod platform;
mod ui;

use std::sync::Arc;

use app::Jiggler;
use platform::glass::Glass;
use platform::log::log;
use platform::{accessibility, hotkey, tray, worker};
use ui::theme;
use ui::window::{self, Window};

fn main() -> eframe::Result {
    eframe::run_native(
        "Jiggle It!",
        window::native_options(),
        Box::new(|cc| {
            log(&format!("launch: {}", accessibility::describe()));
            if !accessibility::is_allowed() {
                accessibility::request();
            }
            theme::setup(&cc.egui_ctx);

            let ctx = cc.egui_ctx.clone();
            let jiggler = Arc::new(Jiggler::new(move || {
                ctx.request_repaint();
                tray::refresh();
            }));
            let ctx = cc.egui_ctx.clone();
            tray::setup(jiggler.clone(), move || window::open(&ctx));
            worker::spawn(jiggler.clone());
            let hotkeys = hotkey::register(jiggler.clone());
            Ok(Box::new(Window::new(jiggler, Glass::new(cc), hotkeys)))
        }),
    )
}
