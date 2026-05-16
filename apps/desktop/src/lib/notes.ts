import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

export interface NotesStatus {
  folder: string | null;
  current_session: string | null;
}

export function getNotesStatus(): Promise<NotesStatus> {
  return invoke<NotesStatus>("get_notes_status");
}

export function setNotesFolder(folder: string): Promise<void> {
  return invoke<void>("set_notes_folder", { folder });
}

/// Open the native folder picker. Returns null if the user cancelled.
export async function pickNotesFolder(): Promise<string | null> {
  const picked = await open({ directory: true, multiple: false });
  if (!picked || typeof picked !== "string") return null;
  await setNotesFolder(picked);
  return picked;
}
