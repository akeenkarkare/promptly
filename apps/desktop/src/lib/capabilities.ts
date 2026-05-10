import { invoke } from "@tauri-apps/api/core";

export type Os = "windows" | "macos" | "linux" | "other";
export type AutoHide = "none" | "mac_screen_capture_kit" | "linux_portal_dbus";
export type SysAudioBackend =
  | "wasapi"
  | "core_audio_taps"
  | "sc_stream_fallback"
  | "pipe_wire"
  | "pulse_audio"
  | "unsupported";

export interface SysAudioCaps {
  supported: boolean;
  backend: SysAudioBackend;
  note: string;
}

export interface StealthCaps {
  os: Os;
  os_version: string;
  true_hide_from_capture: boolean;
  auto_hide_on_share: AutoHide;
  system_audio: SysAudioCaps;
  notes: string[];
}

export function getCapabilities(): Promise<StealthCaps> {
  return invoke<StealthCaps>("get_capabilities");
}
