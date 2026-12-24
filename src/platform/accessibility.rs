#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
}

/// Posting mouse events needs the Accessibility permission; without it they're silently dropped.
pub fn is_allowed() -> bool {
    unsafe { CGPreflightPostEventAccess() || AXIsProcessTrusted() }
}

/// Registers the app in the Accessibility list and shows the system prompt if it isn't allowed yet.
pub fn request() {
    unsafe { CGRequestPostEventAccess() };
}

pub fn open_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

/// Both answers for the log, since macOS doesn't always give the same one.
pub fn describe() -> String {
    format!("ax={} post_event={}", unsafe { AXIsProcessTrusted() }, unsafe { CGPreflightPostEventAccess() })
}
