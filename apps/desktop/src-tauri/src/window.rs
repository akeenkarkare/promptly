//! Overlay window setup: frameless, transparent, always-on-top, content-protected.

use tauri::{Manager, WebviewWindow};

pub fn configure_overlay(win: &WebviewWindow) {
    // True-hide path: Win → SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE);
    // macOS ≤ 14 → NSWindow.sharingType = .none. Both wired by Tauri here.
    let _ = win.set_content_protected(true);

    // Above fullscreen apps on macOS, across all spaces.
    let _ = win.set_visible_on_all_workspaces(true);
    let _ = win.set_always_on_top(true);

    // Click-through is toggled at runtime via a hotkey; default to interactive
    // so the user can configure things on first run.
    let _ = win.set_ignore_cursor_events(false);
}

pub fn configure_overlay_for_app(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        configure_overlay(&win);
    }
}
