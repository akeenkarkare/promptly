//! Honest per-OS stealth capability detection.
//!
//! The headline feature of Promptly is "hidden from screen share". The truth is
//! that this only works fully on Windows 10 2004+ and macOS ≤ 14. On macOS 15.4+
//! Apple removed the `NSWindow.sharingType` exclusion path, and on Linux there
//! is no per-window exclusion API at all. For those, we fall back to *auto-hide
//! on capture detected* (M4): poll `SCShareableContent` on macOS, subscribe to
//! `org.freedesktop.portal.ScreenCast` on Linux.
//!
//! This module returns a struct describing what's actually possible on this
//! machine. The renderer surfaces it verbatim in a CapabilityCard — being
//! honest is itself the differentiator versus competitors who silently degrade.

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Windows,
    MacOs,
    Linux,
    Other,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoHide {
    None,
    MacScreenCaptureKit,
    LinuxPortalDbus,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SysAudioBackend {
    Wasapi,
    CoreAudioTaps,
    ScStreamFallback,
    PipeWire,
    PulseAudio,
    Unsupported,
}

#[derive(Debug, Clone, Serialize)]
pub struct SysAudioCaps {
    pub supported: bool,
    pub backend: SysAudioBackend,
    pub note: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct StealthCaps {
    pub os: Os,
    pub os_version: String,
    pub true_hide_from_capture: bool,
    pub auto_hide_on_share: AutoHide,
    pub system_audio: SysAudioCaps,
    pub notes: Vec<&'static str>,
}

pub fn detect() -> StealthCaps {
    let info = os_info::get();
    let version = info.version().to_string();

    #[cfg(target_os = "windows")]
    {
        return StealthCaps {
            os: Os::Windows,
            os_version: version,
            true_hide_from_capture: true,
            auto_hide_on_share: AutoHide::None,
            system_audio: SysAudioCaps {
                supported: true,
                backend: SysAudioBackend::Wasapi,
                note: "WASAPI loopback on default render endpoint.",
            },
            notes: vec![
                "Hidden from screen share via WDA_EXCLUDEFROMCAPTURE.",
                "Covers BitBlt, DXGI Desktop Duplication, and Windows Graphics Capture.",
            ],
        };
    }

    #[cfg(target_os = "macos")]
    {
        // Parse the leading major version. os_info returns e.g. "14.5".
        let major = version
            .split('.')
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let minor = version
            .split('.')
            .nth(1)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);

        // True hide works on macOS ≤ 14. Apple broke it in 15.4+; treat all 15.x
        // as broken to be safe (some pre-15.4 may still work, but we don't lie).
        let true_hide = major <= 14;
        let auto_hide = if true_hide { AutoHide::None } else { AutoHide::MacScreenCaptureKit };

        // Core Audio Taps exist 14.2+; below that we'll need an SCStream fallback.
        let tap_supported = major > 14 || (major == 14 && minor >= 2);

        return StealthCaps {
            os: Os::MacOs,
            os_version: version,
            true_hide_from_capture: true_hide,
            auto_hide_on_share: auto_hide,
            system_audio: SysAudioCaps {
                supported: true,
                backend: if tap_supported {
                    SysAudioBackend::CoreAudioTaps
                } else {
                    SysAudioBackend::ScStreamFallback
                },
                note: if tap_supported {
                    "Core Audio Taps (CATapDescription) — first-party, no virtual driver."
                } else {
                    "ScreenCaptureKit audio fallback (macOS 14.0–14.1)."
                },
            },
            notes: if true_hide {
                vec!["Hidden from screen share via NSWindow.sharingType = .none."]
            } else {
                vec![
                    "Apple removed window exclusion in macOS 15.4+.",
                    "Auto-hide on share detected (SCShareableContent poll).",
                ]
            },
        };
    }

    #[cfg(target_os = "linux")]
    {
        return StealthCaps {
            os: Os::Linux,
            os_version: version,
            true_hide_from_capture: false,
            auto_hide_on_share: AutoHide::LinuxPortalDbus,
            system_audio: SysAudioCaps {
                supported: true,
                backend: SysAudioBackend::PipeWire,
                note: "PipeWire monitor source (default.monitor); PulseAudio fallback.",
            },
            notes: vec![
                "X11 has no per-window capture exclusion API.",
                "Wayland xdg-desktop-portal ScreenCast has none either (by design).",
                "Auto-hide on share detected (DBus org.freedesktop.portal.ScreenCast).",
            ],
        };
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        StealthCaps {
            os: Os::Other,
            os_version: version,
            true_hide_from_capture: false,
            auto_hide_on_share: AutoHide::None,
            system_audio: SysAudioCaps {
                supported: false,
                backend: SysAudioBackend::Unsupported,
                note: "Unsupported OS.",
            },
            notes: vec!["Promptly does not support this OS."],
        }
    }
}
