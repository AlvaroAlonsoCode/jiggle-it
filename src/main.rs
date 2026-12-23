use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use core_graphics::display::CGDisplay;
use core_graphics::event::{CGEvent, CGEventTapLocation, CGEventType, CGMouseButton, EventField};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use dispatch2::DispatchQueue;
use eframe::egui;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSGlassEffectView, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::menu::accelerator::{
    Accelerator, Code as MenuCode, Modifiers as MenuModifiers,
};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

const HOTKEY_LABEL: &str = "⌃⌥J";

struct Settings {
    /// None means run until stopped.
    limit: Option<Duration>,
    interval: Duration,
    /// How far the pointer travels, in points.
    distance: f64,
    deadline: Option<Instant>,
    last_move: Option<Instant>,
}

struct State {
    running: AtomicBool,
    settings: Mutex<Settings>,
    ctx: OnceLock<egui::Context>,
}

static STATE: State = State {
    running: AtomicBool::new(false),
    settings: Mutex::new(Settings {
        limit: None,
        interval: Duration::from_secs(30),
        distance: 20.0,
        deadline: None,
        last_move: None,
    }),
    ctx: OnceLock::new(),
};

fn is_running() -> bool {
    STATE.running.load(Ordering::SeqCst)
}

fn start() {
    let mut s = STATE.settings.lock().unwrap();
    s.deadline = s.limit.map(|d| Instant::now() + d);
    STATE.running.store(true, Ordering::SeqCst);
    drop(s);
    notify();
}

fn stop() {
    STATE.running.store(false, Ordering::SeqCst);
    STATE.settings.lock().unwrap().deadline = None;
    notify();
}

fn toggle() {
    if is_running() { stop() } else { start() }
}

fn remaining() -> Option<Duration> {
    let deadline = STATE.settings.lock().unwrap().deadline?;
    Some(deadline.saturating_duration_since(Instant::now()))
}

fn format_duration(d: Duration) -> String {
    let secs = d.as_secs();
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

/// Repaint the window and refresh the menu bar item. Safe to call from any thread.
fn notify() {
    if let Some(ctx) = STATE.ctx.get() {
        ctx.request_repaint();
    }
    DispatchQueue::main().exec_async(refresh_tray);
}

// ---------- mouse ----------

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
    fn CGEventSourceSecondsSinceLastEventType(state: CGEventSourceStateID, event_type: u32) -> f64;
}

/// Time since the last keyboard, mouse or trackpad input, ours included.
fn idle_time() -> Duration {
    const ANY_INPUT: u32 = !0;
    let secs = unsafe { CGEventSourceSecondsSinceLastEventType(CGEventSourceStateID::HIDSystemState, ANY_INPUT) };
    Duration::try_from_secs_f64(secs).unwrap_or_default()
}

/// Posting mouse events needs the Accessibility permission; without it they're silently dropped.
fn has_accessibility() -> bool {
    unsafe { CGPreflightPostEventAccess() || AXIsProcessTrusted() }
}

/// Registers the app in the Accessibility list and shows the system prompt if it isn't allowed yet.
fn request_accessibility() {
    unsafe { CGRequestPostEventAccess() };
}

/// Appends to ~/Library/Logs/Jiggle It.log, which is the only way to see what happened when
/// the app runs from Finder.
fn log(msg: &str) {
    use std::io::Write;
    let Some(home) = std::env::var_os("HOME") else { return };
    let path = std::path::Path::new(&home).join("Library/Logs/Jiggle It.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "{secs} {msg}");
    }
}

/// Uniform random value in `lo..hi`.
fn rand_range(lo: f64, hi: f64) -> f64 {
    lo + fastrand::f64() * (hi - lo)
}

/// Normally distributed noise (Box-Muller).
fn gauss(sigma: f64) -> f64 {
    let u = fastrand::f64().max(f64::MIN_POSITIVE);
    sigma * (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * fastrand::f64()).cos()
}

/// The wait before the next move: the chosen interval give or take 40%, so moves don't land on a beat.
fn next_wait(interval: Duration) -> Duration {
    interval.mul_f64(rand_range(0.6, 1.4))
}

/// Move the pointer the way a hand would: a random distance around `distance`, along a slight
/// curve, fast in the middle and slow at both ends, sometimes overshooting and correcting.
/// Real HID events reset the system idle timer, which a plain cursor warp doesn't.
fn jiggle(distance: f64) {
    let Ok(source) = CGEventSource::new(CGEventSourceStateID::HIDSystemState) else { return };
    let Ok(current) = CGEvent::new(source.clone()) else { return };
    let start = current.location();

    let display = CGDisplay::displays_with_point(start, 1)
        .ok()
        .and_then(|(ids, n)| (n > 0).then(|| CGDisplay::new(ids[0])))
        .unwrap_or_else(CGDisplay::main)
        .bounds();
    let clamp = |p: CGPoint| {
        CGPoint::new(
            p.x.clamp(display.origin.x + 5.0, display.origin.x + display.size.width - 5.0),
            p.y.clamp(display.origin.y + 5.0, display.origin.y + display.size.height - 5.0),
        )
    };

    let distance = distance * rand_range(0.5, 1.5);
    let angle = fastrand::f64() * std::f64::consts::TAU;
    let target = clamp(CGPoint::new(start.x + distance * angle.cos(), start.y + distance * angle.sin()));

    let mut pos = start;
    if fastrand::f64() < 0.3 {
        let overshoot = rand_range(1.04, 1.12);
        let past = clamp(CGPoint::new(
            start.x + (target.x - start.x) * overshoot,
            start.y + (target.y - start.y) * overshoot,
        ));
        pos = glide(&source, pos, past);
        thread::sleep(Duration::from_millis(fastrand::u64(40..120)));
    }
    pos = glide(&source, pos, target);

    // Hands rarely stop dead: a few small drifts after arriving.
    for _ in 0..fastrand::usize(0..3) {
        thread::sleep(Duration::from_millis(fastrand::u64(120..450)));
        let drift = clamp(CGPoint::new(pos.x + gauss(6.0), pos.y + gauss(6.0)));
        pos = glide(&source, pos, drift);
    }

    let end = CGEvent::new(source).map(|e| e.location()).unwrap_or(start);
    log(&format!(
        "jiggle: allowed={} from ({:.0},{:.0}) target ({:.0},{:.0}) now ({:.0},{:.0})",
        has_accessibility(), start.x, start.y, target.x, target.y, end.x, end.y
    ));
}

/// One stroke from `from` to `to`, posted as whole-pixel mouse events at an uneven ~125 Hz,
/// like a USB mouse. Returns where the pointer ended up.
fn glide(source: &CGEventSource, from: CGPoint, to: CGPoint) -> CGPoint {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy);
    if length < 1.0 {
        return from;
    }
    // Bend the path sideways by up to a fifth of its length.
    let bend = gauss(0.1) * length;
    let ctrl = (from.x + dx / 2.0 - dy / length * bend, from.y + dy / 2.0 + dx / length * bend);
    // Longer moves take longer, but not proportionally.
    let duration = (120.0 + 28.0 * length.sqrt() * rand_range(0.8, 1.25)).min(1200.0);

    let began = Instant::now();
    let mut last = (from.x.round(), from.y.round());
    loop {
        thread::sleep(Duration::from_micros(fastrand::u64(6_000..11_000)));
        let t = (began.elapsed().as_secs_f64() * 1000.0 / duration).min(1.0);
        // Minimum-jerk profile: the speed curve of a relaxed arm movement.
        let s = t * t * t * (10.0 - 15.0 * t + 6.0 * t * t);
        let (u, v) = ((1.0 - s) * (1.0 - s), 2.0 * (1.0 - s) * s);
        let jitter = if t < 1.0 { 0.35 } else { 0.0 };
        let x = (u * from.x + v * ctrl.0 + s * s * to.x + gauss(jitter)).round();
        let y = (u * from.y + v * ctrl.1 + s * s * to.y + gauss(jitter)).round();
        if (x, y) != last {
            post_move(source, CGPoint::new(x, y), (x - last.0) as i64, (y - last.1) as i64);
            last = (x, y);
        }
        if t >= 1.0 {
            return CGPoint::new(x, y);
        }
    }
}

fn post_move(source: &CGEventSource, point: CGPoint, dx: i64, dy: i64) {
    let Ok(ev) = CGEvent::new_mouse_event(source.clone(), CGEventType::MouseMoved, point, CGMouseButton::Left)
    else {
        return;
    };
    // Real mouse events carry the relative motion too; apps that read deltas would see none otherwise.
    ev.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_X, dx);
    ev.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_Y, dy);
    ev.post(CGEventTapLocation::HID);
}

fn jiggler_loop() {
    // How long the machine has to sit untouched before the next move. Our own moves reset the
    // idle clock too, so while you're away they still come about once per wait.
    let mut wait: Option<Duration> = None;
    loop {
        thread::sleep(Duration::from_millis(250));
        if !is_running() {
            wait = None;
            continue;
        }
        let (interval, distance, deadline) = {
            let s = STATE.settings.lock().unwrap();
            (s.interval, s.distance, s.deadline)
        };
        if deadline.is_some_and(|d| Instant::now() >= d) {
            stop();
            continue;
        }
        if idle_time() >= *wait.get_or_insert_with(|| next_wait(interval)) {
            jiggle(distance);
            STATE.settings.lock().unwrap().last_move = Some(Instant::now());
            wait = None;
            notify();
        }
    }
}

// ---------- menu bar ----------

struct Tray {
    icon: TrayIcon,
    toggle: MenuItem,
}

thread_local! {
    // AppKit objects, so they live on the main thread only.
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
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

fn refresh_tray() {
    let running = is_running();
    TRAY.with_borrow(|tray| {
        let Some(tray) = tray else { return };
        tray.toggle.set_text(if running { "Stop Jiggling" } else { "Start Jiggling" });
        let _ = tray.icon.set_icon_templated(Some(make_icon(running)));
        tray.icon.set_tooltip(Some(if running { "Jiggle It! (on)" } else { "Jiggle It! (off)" })).ok();
    });
}

fn setup_tray() {
    // Shows the global shortcut next to the item; the global hotkey does the actual work.
    let shortcut = Accelerator::new(MenuModifiers::CONTROL | MenuModifiers::ALT, MenuCode::KeyJ);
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
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        if event.id == toggle_id {
            toggle();
        } else if event.id == show_id {
            if let Some(ctx) = STATE.ctx.get() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.request_repaint();
            }
        } else if event.id == quit_id {
            std::process::exit(0);
        }
    })));

    TRAY.set(Some(Tray { icon, toggle: toggle_item }));
    refresh_tray();
}

fn setup_hotkey() -> Option<GlobalHotKeyManager> {
    let manager = GlobalHotKeyManager::new().ok()?;
    let hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyJ);
    if let Err(e) = manager.register(hotkey) {
        eprintln!("couldn't register {HOTKEY_LABEL}: {e}");
        return None;
    }
    GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            toggle();
        }
    }));
    Some(manager)
}

// ---------- window ----------

/// The teal from the app icon.
const ACCENT: egui::Color32 = egui::Color32::from_rgb(0x1D, 0xA3, 0x74);
const WINDOW_WIDTH: f32 = 340.0;
const MARGIN: f32 = 16.0;
/// Room for the traffic lights, since the content runs under the title bar.
const TITLE_BAR: f32 = 40.0;
/// Between blocks, and between a card's edge and what's in it.
const GAP: f32 = 12.0;
const CARD_RADIUS: f32 = 20.0;
const CARD_TITLE_HEIGHT: f32 = 20.0;
const CONTROL_HEIGHT: f32 = 72.0;
/// Under the selected value of a wheel, and the size of a button in a card.
const CAPSULE_HEIGHT: f32 = 28.0;
/// The wheels are drums seen from the front, with this angle between values.
const WHEEL_RADIUS: f32 = 44.0;
const WHEEL_ANGLE: f32 = 0.6;
/// Where values have faded out, just short of the second one from the middle.
const WHEEL_HORIZON: f32 = 1.05;
const TOGGLE_HEIGHT: f32 = 60.0;

const SECONDS: [u32; 23] =
    [5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 90, 120, 150, 180, 240, 300, 360, 420, 480, 540, 600];
const DISTANCES: [u32; 28] = [
    10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 150, 200, 250, 300, 350, 400, 450, 500, 550, 600, 650, 700, 750, 800,
    850, 900, 950, 1000,
];

/// The AppKit views behind egui's transparent surface: a blurred backdrop for the whole window
/// and a pane of glass wherever `glass_capsule` reserved a spot.
struct Glass {
    host: Retained<NSView>,
    content: Retained<NSView>,
    panes: Vec<(egui::Id, Retained<NSGlassEffectView>)>,
}

impl Glass {
    fn new(window: &impl HasWindowHandle) -> Option<Self> {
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
    fn available() -> bool {
        AnyClass::get(c"NSGlassEffectView").is_some()
    }

    /// Moves a pane to where egui laid out its capsule. `scale` is egui's zoom.
    fn place(&mut self, id: egui::Id, rect: egui::Rect, scale: f32, look: GlassLook) {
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
        let tint = look.tinted.then(|| {
            let [r, g, b, _] = ACCENT.to_array().map(|c| c as f64 / 255.0);
            NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 0.85)
        });
        glass.setTintColor(tint.as_deref());
    }
}

/// Handed from `glass_capsule` to `Glass::place` through egui's memory, under the capsule's id.
#[derive(Clone, Copy)]
struct GlassLook {
    tinted: bool,
    enabled: bool,
}

/// A capsule of glass that lights up under the pointer. The caller paints what's on it.
fn glass_capsule(ui: &egui::Ui, id: egui::Id, response: &egui::Response, rect: egui::Rect, tinted: bool) {
    let radius = rect.height() / 2.0;
    if Glass::available() {
        let look = GlassLook { tinted, enabled: ui.is_enabled() };
        ui.data_mut(|d| d.insert_temp(id, look));
        // Not cleared, or the card would lose its fill in the corners around the capsule.
        egui::EmbeddedView::new(id).clear(false).show_in(ui, rect);
        // macOS drops the tint in background windows, which would leave white text on pale grey.
        if tinted && !ui.input(|i| i.viewport().focused.unwrap_or(false)) {
            ui.painter().rect_filled(rect, radius, ACCENT);
        }
    } else {
        let fill = if tinted { ACCENT } else { overlay(ui.visuals(), 24) };
        ui.painter().rect_filled(rect, radius, fill);
    }
    let light = if response.is_pointer_button_down_on() {
        34
    } else if response.hovered() {
        16
    } else {
        0
    };
    ui.painter().rect_filled(rect, radius, egui::Color32::from_white_alpha(light));
    if response.has_focus() {
        ui.painter().rect_stroke(rect, radius, egui::Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
    }
}

/// White on dark, black on light: the translucent layer macOS puts under controls.
fn overlay(visuals: &egui::Visuals, alpha: u8) -> egui::Color32 {
    if visuals.dark_mode { egui::Color32::from_white_alpha(alpha) } else { egui::Color32::from_black_alpha(alpha) }
}

fn semibold(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).size(size).variation("wght", 600.0)
}

/// Use San Francisco, falling back to egui's own font if Apple ever moves the file.
fn setup_font(ctx: &egui::Context) {
    let Ok(bytes) = std::fs::read("/System/Library/Fonts/SFNS.ttf") else { return };
    let mut font = egui::FontData::from_owned(bytes);
    font.tweak.hinting = Some(false);
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("SF".to_owned(), std::sync::Arc::new(font));
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "SF".to_owned());
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.selection.bg_fill = ACCENT;
        v.extreme_bg_color = overlay(v, 20);
        let fills = [overlay(v, 24), overlay(v, 38), overlay(v, 54)];
        let w = &mut v.widgets;
        for (state, fill) in [&mut w.inactive, &mut w.hovered, &mut w.active].into_iter().zip(fills) {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = egui::Stroke::NONE;
            state.corner_radius = 255.0.into();
            state.expansion = 0.0;
        }
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        style.spacing.interact_size.y = 26.0;
        for (kind, size) in [(egui::TextStyle::Body, 13.0), (egui::TextStyle::Button, 13.0), (egui::TextStyle::Small, 11.0)] {
            style.text_styles.insert(kind, egui::FontId::proportional(size));
        }
    });
}

/// One option: its name, something optional on the right of it, and the control underneath,
/// which gets the same rect in every card.
fn card(
    ui: &mut egui::Ui,
    title: &str,
    trailing: impl FnOnce(&mut egui::Ui),
    control: impl FnOnce(&mut egui::Ui, egui::Rect),
) {
    let width = (WINDOW_WIDTH - 2.0 * MARGIN - GAP) / 2.0;
    let height = GAP + CARD_TITLE_HEIGHT + 8.0 + CONTROL_HEIGHT + GAP;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let visuals = ui.visuals();
    let fill = if visuals.dark_mode { overlay(visuals, 14) } else { egui::Color32::from_white_alpha(130) };
    let stroke = egui::Stroke::new(0.5, overlay(visuals, 26));
    ui.painter().rect(rect, CARD_RADIUS, fill, stroke, egui::StrokeKind::Inside);

    let inner = rect.shrink(GAP);
    let (title_rect, _) = inner.split_top_bottom_at_y(inner.top() + CARD_TITLE_HEIGHT);
    let (_, control_rect) = inner.split_top_bottom_at_y(inner.bottom() - CONTROL_HEIGHT);
    let row = egui::UiBuilder::new().max_rect(title_rect);
    let mut title_ui = ui.new_child(row.layout(egui::Layout::left_to_right(egui::Align::Center)));
    title_ui.label(semibold(title, 13.0).color(title_ui.visuals().strong_text_color()));
    title_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), trailing);
    // In a child, so whatever the control allocates can't push the next card along.
    control(&mut ui.new_child(egui::UiBuilder::new().max_rect(control_rect)), control_rect);
}

/// Stretches laid-out text. Font sizes can't do this: they'd scale both ways alike, and in steps.
fn scale_galley(galley: &mut egui::Galley, scale: egui::Vec2) {
    for placed in &mut galley.rows {
        placed.pos = (placed.pos.to_vec2() * scale).to_pos2();
        let visuals = &mut std::sync::Arc::make_mut(&mut placed.row).visuals;
        for vertex in &mut visuals.mesh.vertices {
            vertex.pos = (vertex.pos.to_vec2() * scale).to_pos2();
        }
        visuals.mesh_bounds = visuals.mesh.calc_bounds();
    }
}

/// A picker wheel. Scroll, drag, click a neighbour or use the arrow keys to turn it.
fn wheel(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    name: &str,
    value: &mut u32,
    options: &[u32],
    label: impl Fn(u32) -> String,
) -> egui::Response {
    use egui::accesskit::Action;

    let id = ui.scope_id().with(name);
    let mut response = ui.interact(rect, id, egui::Sense::click_and_drag());
    let last = options.len() - 1;
    let current = options.iter().position(|o| o == value).unwrap_or(0);
    let mut index = current;

    // The position in rows, fractional while the wheel turns, and when it was last pushed.
    let (mut pos, mut pushed) = ui.data(|d| d.get_temp::<(f32, f64)>(id)).unwrap_or((current as f32, 0.0));
    let (now, dt) = ui.input(|i| (i.time, i.stable_dt.min(0.1)));
    let scroll = if response.hovered() { ui.input(|i| i.smooth_scroll_delta().y) } else { 0.0 };
    let travel = response.drag_delta().y + scroll;
    if travel != 0.0 {
        pos = (pos - travel / (WHEEL_RADIUS * WHEEL_ANGLE)).clamp(0.0, last as f32);
        index = pos.round() as usize;
        pushed = now;
    }

    let mut step = 0;
    if let Some(p) = response.interact_pointer_pos().filter(|_| response.clicked()) {
        let height = ((p.y - rect.center().y) / WHEEL_RADIUS).clamp(-1.0, 1.0);
        step += (height.asin() / WHEEL_ANGLE).round() as i32;
    }
    if response.has_focus() {
        let arrows = egui::EventFilter { vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
        step += ui.input(|i| i.num_presses(egui::Key::ArrowDown) as i32 - i.num_presses(egui::Key::ArrowUp) as i32);
    }
    if ui.is_enabled() {
        step += ui.input(|i| {
            i.num_accesskit_action_requests(id, Action::Increment) as i32
                - i.num_accesskit_action_requests(id, Action::Decrement) as i32
        });
    }
    index = (index as i32 + step).clamp(0, last as i32) as usize;

    // Settle on a row once let go. The short wait lets slow scrolling add up instead of snapping back.
    if !response.dragged() && now - pushed > 0.12 {
        let left = index as f32 - pos;
        pos = if left.abs() < 0.01 { index as f32 } else { pos + left * (1.0 - (-18.0 * dt).exp()) };
    }
    if pos != index as f32 {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(id, (pos, pushed)));

    if index != current {
        *value = options[index];
        response.mark_changed();
    }
    let (enabled, number) = (ui.is_enabled(), *value as f64);
    response.widget_info(|| egui::WidgetInfo::slider(enabled, number, format!("{name}, {}", label(options[index]))));
    ui.ctx().accesskit_node_builder(id, |node| {
        node.add_action(Action::Increment);
        node.add_action(Action::Decrement);
    });

    let capsule = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), CAPSULE_HEIGHT));
    glass_capsule(ui, id.with("glass"), &response, capsule, false);
    let color = ui.visuals().strong_text_color();
    let painter = ui.painter_at(rect);
    for (i, option) in options.iter().enumerate() {
        let angle = (i as f32 - pos) * WHEEL_ANGLE;
        if angle.abs() >= WHEEL_HORIZON {
            continue;
        }
        let mut galley = egui::WidgetText::from(semibold(label(*option), 17.0)).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        );
        // Values shrink as they turn away, and flatten because they're seen at a slant.
        let size = 1.0 / (1.0 + 2.0 * (1.0 - angle.cos()));
        let scale = egui::vec2(size, size * angle.cos().sqrt());
        let center = rect.center() + egui::vec2(0.0, WHEEL_RADIUS * angle.sin());
        let origin = center - galley.size() * scale / 2.0;
        scale_galley(std::sync::Arc::make_mut(&mut galley), scale);
        painter.galley(origin, galley, color.gamma_multiply((1.0 - (angle / WHEEL_HORIZON).powi(2)).powf(1.5)));
    }
    response
}

/// A macOS switch. egui only has checkboxes.
fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(36.0, 18.0), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let (enabled, value) = (ui.is_enabled(), *on);
    response.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::Switch, enabled, value, label));

    let t = ui.ctx().animate_bool_responsive(response.id, *on);
    let track = overlay(ui.visuals(), 48).lerp_to_gamma(ACCENT, t);
    ui.painter().rect_filled(rect, rect.height() / 2.0, track);
    // The knob is a wide pill, as in macOS since 26.
    let knob = egui::vec2(21.0, 14.0);
    let x = egui::lerp(rect.left() + 2.0..=rect.right() - 2.0 - knob.x, t);
    let knob = egui::Rect::from_min_size(egui::pos2(x, rect.top() + 2.0), knob);
    ui.painter().rect_filled(knob, knob.height() / 2.0, egui::Color32::WHITE);
    response
}

struct App {
    limited: bool,
    limit_minutes: u32,
    interval_secs: u32,
    distance: u32,
    glass: Option<Glass>,
    _hotkeys: Option<GlobalHotKeyManager>,
}

impl App {
    fn push_settings(&self) {
        let mut s = STATE.settings.lock().unwrap();
        s.interval = Duration::from_secs(self.interval_secs as u64);
        s.distance = self.distance as f64;
        s.limit = self.limited.then(|| Duration::from_secs(self.limit_minutes as u64 * 60));
    }

    /// The state and the start/stop button in one: it says what's going on, and a click flips it.
    fn toggle_button(&self, ui: &mut egui::Ui, running: bool) {
        let title = if running { "Jiggling" } else { "Idle" };
        let hint = match (running, remaining()) {
            (true, Some(left)) => format!("{} left · click to stop", format_duration(left)),
            (true, None) => "Click to stop".to_owned(),
            (false, _) => "Click to start".to_owned(),
        };

        let size = egui::vec2(ui.available_width(), TOGGLE_HEIGHT);
        let response = ui.allocate_exact_size(size, egui::Sense::click()).1;
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, format!("{title}. {hint}"))
        });
        let rect = response.rect;
        let radius = rect.height() / 2.0;
        let strong = if running { egui::Color32::WHITE } else { ui.visuals().strong_text_color() };
        let weak = strong.gamma_multiply(0.7);

        glass_capsule(ui, response.id.with("glass"), &response, rect, running);

        let center = egui::pos2(rect.left() + radius, rect.center().y);
        let disc_radius = radius - GAP;
        if running {
            // A slow pulse while the window is in front; a still halo otherwise, so a background
            // window doesn't redraw for hours.
            let focused = ui.input(|i| i.viewport().focused.unwrap_or(false));
            let t = if focused { (ui.input(|i| i.time) % 1.6 / 1.6) as f32 } else { 0.5 };
            ui.painter().circle_filled(center, disc_radius + 7.0 * t, egui::Color32::WHITE.gamma_multiply(0.3 * (1.0 - t)));
            ui.ctx().request_repaint_after(Duration::from_millis(if focused { 33 } else { 1000 }));
        }
        let (disc, glyph) = if running { (egui::Color32::WHITE, ACCENT) } else { (ACCENT, egui::Color32::WHITE) };
        ui.painter().circle_filled(center, disc_radius, disc);
        if running {
            ui.painter().rect_filled(egui::Rect::from_center_size(center, egui::vec2(13.0, 13.0)), 3.0, glyph);
        } else {
            let play = [(-4.5, -7.5), (8.0, 0.0), (-4.5, 7.5)].map(|(x, y)| center + egui::vec2(x, y));
            // The stroke rounds the corners a little, like the system symbol.
            ui.painter().add(egui::Shape::convex_polygon(play.to_vec(), glyph, egui::Stroke::new(1.5, glyph)));
        }

        let text = egui::Rect::from_min_max(
            egui::pos2(center.x + disc_radius + GAP, rect.center().y - 19.5),
            egui::pos2(rect.right() - 20.0, rect.center().y + 19.5),
        );
        let mut labels = ui.new_child(egui::UiBuilder::new().max_rect(text));
        labels.spacing_mut().item_spacing.y = 4.0;
        labels.add(egui::Label::new(semibold(title, 16.0).color(strong)).selectable(false));
        labels.add(egui::Label::new(egui::RichText::new(hint).size(12.0).color(weak)).selectable(false));
        ui.painter().text(
            text.right_center(),
            egui::Align2::RIGHT_CENTER,
            HOTKEY_LABEL,
            egui::FontId::proportional(13.0),
            weak,
        );

        if response.clicked() {
            toggle();
        }
        if let Some(last) = STATE.settings.lock().unwrap().last_move.filter(|_| running) {
            response.on_hover_text(format!("Last move {} s ago", last.elapsed().as_secs()));
        }
    }

    fn accessibility_banner(&self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(ui.visuals().warn_fg_color.gamma_multiply(0.12))
            .corner_radius(CARD_RADIUS)
            .inner_margin(GAP)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(semibold("Accessibility access needed", 13.0).color(ui.visuals().strong_text_color()));
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("macOS blocks the pointer until you allow Jiggle It!")
                        .small()
                        .color(ui.visuals().strong_text_color().gamma_multiply(0.8)),
                );
                ui.add_space(8.0);
                if ui.button("Open Accessibility Settings").clicked() {
                    let _ = std::process::Command::new("open")
                        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
                        .spawn();
                }
            });
        // Pick up the permission as soon as it's granted.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }

    /// Returns the bottom edge of the options.
    fn settings(&mut self, ui: &mut egui::Ui, running: bool) -> f32 {
        let mut changed = false;
        let response = ui.add_enabled_ui(!running, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
            ui.horizontal(|ui| {
                card(ui, "Every", |_| {}, |ui, rect| {
                    changed |= wheel(ui, rect, "Every", &mut self.interval_secs, &SECONDS, |s| format!("{s} s"))
                        .on_hover_text("Moves only after this long without your input; each wait varies by up to 40% either way")
                        .changed();
                });
                card(ui, "Distance", |_| {}, |ui, rect| {
                    changed |= wheel(ui, rect, "Distance", &mut self.distance, &DISTANCES, |d| format!("{d} px"))
                        .on_hover_text("Each move goes between half and one and a half times this")
                        .changed();
                });
            });
            ui.horizontal(|ui| {
                let mut limited = self.limited;
                card(
                    ui,
                    "Stop after",
                    |ui| {
                        switch(ui, &mut limited, "Stop after");
                    },
                    |ui, rect| {
                        ui.add_enabled_ui(self.limited, |ui| {
                            // Every quarter of an hour, up to a day.
                            let quarters: [u32; 96] = std::array::from_fn(|i| (i as u32 + 1) * 15);
                            changed |= wheel(ui, rect, "Stop after", &mut self.limit_minutes, &quarters, |m| {
                                match (m / 60, m % 60) {
                                    (0, m) => format!("{m} min"),
                                    (h, 0) => format!("{h} h"),
                                    (h, m) => format!("{h} h {m} min"),
                                }
                            })
                            .changed();
                        });
                    },
                );
                changed |= limited != self.limited;
                self.limited = limited;
                card(ui, "Test", |_| {}, |ui, rect| {
                    // In line with the values selected on the wheels.
                    let capsule = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), CAPSULE_HEIGHT));
                    let id = ui.scope_id().with("move once");
                    let response = ui.interact(capsule, id, egui::Sense::click());
                    let enabled = ui.is_enabled();
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, "Move once")
                    });
                    glass_capsule(ui, id.with("glass"), &response, capsule, false);
                    let color = ui.visuals().strong_text_color();
                    let text = egui::Label::new(egui::RichText::new("Move once").color(color)).selectable(false);
                    ui.put(capsule, text);
                    if response.on_hover_text("Move the pointer once now").clicked() {
                        let distance = self.distance as f64;
                        thread::spawn(move || jiggle(distance));
                    }
                });
            });
        });
        if changed {
            self.push_settings();
        }
        // By the pointer, because next to the options it would cover the toggle button.
        egui::Tooltip::for_disabled(&response.response)
            .at_pointer()
            .show(|ui| ui.label("Stop jiggling to change these"));
        response.response.rect.bottom()
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Closing the window keeps the app in the menu bar; quit from there.
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let running = is_running();
        let margin = egui::Margin { top: TITLE_BAR as i8, ..egui::Margin::same(MARGIN as i8) };
        let panel = egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(margin))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.toggle_button(ui, running);
                ui.add_space(GAP);

                if !has_accessibility() {
                    self.accessibility_banner(ui);
                    ui.add_space(GAP);
                }
                // The panel itself always fills the window, so measure to the last widget.
                self.settings(ui, running)
            });

        // Fit the window to its content, which grows when the Accessibility banner shows.
        let height = (panel.inner + MARGIN).round();
        let current = ui.ctx().input(|i| i.viewport().inner_rect.map(|r| r.height()));
        if current.is_some_and(|h| (h - height).abs() > 1.0) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(WINDOW_WIDTH, height)));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        let Some(glass) = &mut self.glass else { return };
        for view in &output.platform_output.embedded_views {
            if let Some(look) = ctx.data(|d| d.get_temp(view.id)) {
                glass.place(view.id, view.rect, ctx.zoom_factor(), look);
            }
        }
    }
}

fn main() -> eframe::Result {
    thread::spawn(jiggler_loop);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Jiggle It!")
            .with_inner_size([WINDOW_WIDTH, 300.0])
            .with_resizable(false)
            .with_transparent(true)
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .expect("valid icon png"),
            ),
        ..Default::default()
    };

    eframe::run_native(
        "Jiggle It!",
        options,
        Box::new(|cc| {
            let _ = STATE.ctx.set(cc.egui_ctx.clone());
            log(&format!(
                "launch: ax={} post_event={}",
                unsafe { AXIsProcessTrusted() },
                unsafe { CGPreflightPostEventAccess() }
            ));
            if !has_accessibility() {
                request_accessibility();
            }
            setup_font(&cc.egui_ctx);
            setup_style(&cc.egui_ctx);
            setup_tray();
            let app = App {
                limited: false,
                limit_minutes: 60,
                interval_secs: 30,
                distance: 20,
                glass: Glass::new(cc),
                _hotkeys: setup_hotkey(),
            };
            app.push_settings();
            Ok(Box::new(app))
        }),
    )
}
