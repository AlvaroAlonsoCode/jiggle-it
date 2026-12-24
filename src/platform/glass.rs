use eframe::egui;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSGlassEffectView, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The AppKit views behind egui's transparent surface: a blurred backdrop for the whole window
/// and a pane of glass under every capsule.
pub struct Glass {
    host: Retained<NSView>,
    content: Retained<NSView>,
    panes: Vec<(egui::Id, Retained<NSGlassEffectView>)>,
}

impl Glass {
    pub fn new(window: &impl HasWindowHandle) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
        // SAFETY: the handle comes from the live root window, so it points to its content view.
        let content = unsafe { Retained::retain(handle.ns_view.cast::<NSView>().as_ptr()) }?;
        // Siblings of winit's view rather than children, so they end up below what egui draws.
        let host = unsafe { content.superview() }?;

        let backdrop = NSVisualEffectView::new(mtm);
        backdrop.setMaterial(NSVisualEffectMaterial::Popover);
        backdrop.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        backdrop.setFrame(host.bounds());
        backdrop.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        host.addSubview_positioned_relativeTo(&backdrop, NSWindowOrderingMode::Below, Some(&content));
        Some(Self { host, content, panes: Vec::new() })
    }

    /// Glass arrived in macOS 26; before that egui paints plain capsules.
    pub fn available() -> bool {
        AnyClass::get(c"NSGlassEffectView").is_some()
    }

    /// Moves a pane to where egui laid out its capsule. `scale` is egui's zoom.
    pub fn place(&mut self, id: egui::Id, rect: egui::Rect, scale: f32, look: GlassLook) {
        let index = self.panes.iter().position(|(pane, _)| *pane == id).unwrap_or_else(|| {
            let mtm = MainThreadMarker::new().expect("egui runs on the main thread");
            let glass = NSGlassEffectView::new(mtm);
            self.host.addSubview_positioned_relativeTo(&glass, NSWindowOrderingMode::Below, Some(&self.content));
            self.panes.push((id, glass));
            self.panes.len() - 1
        });
        let glass = &self.panes[index].1;
        let rect = rect * scale;
        // AppKit counts from the bottom left.
        let y = self.host.bounds().size.height - rect.bottom() as f64;
        glass.setFrame(NSRect::new(
            NSPoint::new(rect.left() as f64, y),
            NSSize::new(rect.width() as f64, rect.height() as f64),
        ));
        glass.setCornerRadius(rect.height() as f64 / 2.0);
        glass.setAlphaValue(if look.enabled { 1.0 } else { 0.5 });
        let tint = look.tint.map(|tint| {
            let [r, g, b, _] = tint.to_array().map(|c| c as f64 / 255.0);
            NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 0.85)
        });
        glass.setTintColor(tint.as_deref());
    }
}

#[derive(Clone, Copy)]
pub struct GlassLook {
    pub tint: Option<egui::Color32>,
    pub enabled: bool,
}
