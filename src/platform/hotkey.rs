use std::sync::Arc;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::app::Jiggler;

pub const LABEL: &str = "⌃⌥J";

/// The shortcut works for as long as the returned manager is kept.
pub fn register(jiggler: Arc<Jiggler>) -> Option<GlobalHotKeyManager> {
    let manager = GlobalHotKeyManager::new().ok()?;
    let hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyJ);
    if let Err(e) = manager.register(hotkey) {
        eprintln!("couldn't register {LABEL}: {e}");
        return None;
    }
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            jiggler.toggle();
        }
    }));
    Some(manager)
}
