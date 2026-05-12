import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";

export type ChannelTag = "mic" | "system";
export type ModelSize = "tiny-en" | "base-en" | "small-en" | "medium-en";

export interface InputDevice {
  name: string;
  default: boolean;
}

export interface ModelStatus {
  size: ModelSize;
  present: boolean;
  path: string;
  approx_bytes: number;
}

export interface TranscriptDelta {
  started_at: number;
  channel: ChannelTag;
  text: string;
}

export interface DownloadProgress {
  done: number;
  total: number;
}

export function listInputDevices(): Promise<InputDevice[]> {
  return invoke<InputDevice[]>("list_input_devices");
}

export function getModelStatus(size?: ModelSize): Promise<ModelStatus> {
  return invoke<ModelStatus>("get_model_status", { size });
}

export function ensureModel(size?: ModelSize): Promise<string> {
  return invoke<string>("ensure_model", { size });
}

export function startCapture(size?: ModelSize): Promise<void> {
  return invoke<void>("start_capture", { size });
}

export function stopCapture(): Promise<void> {
  return invoke<void>("stop_capture");
}

export function captureStatus(): Promise<boolean> {
  return invoke<boolean>("capture_status");
}

export function onTranscript(cb: (d: TranscriptDelta) => void): Promise<UnlistenFn> {
  return listen<TranscriptDelta>("transcript:append", (e) => cb(e.payload));
}

export function onModelDownload(cb: (p: DownloadProgress) => void): Promise<UnlistenFn> {
  return listen<DownloadProgress>("model:download", (e) => cb(e.payload));
}

