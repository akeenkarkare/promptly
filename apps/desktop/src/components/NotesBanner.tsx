import { useEffect, useState } from "react";
import { getNotesStatus, NotesStatus, pickNotesFolder } from "../lib/notes";

export function NotesBanner() {
  const [status, setStatus] = useState<NotesStatus | null>(null);

  useEffect(() => {
    getNotesStatus().then(setStatus).catch(() => setStatus({ folder: null, current_session: null }));
  }, []);

  async function pick() {
    const f = await pickNotesFolder();
    if (f) setStatus({ folder: f, current_session: null });
  }

  if (!status) return null;
  const display = status.folder ? shortenPath(status.folder) : "Pick folder…";
  return (
    <div className="notes-banner">
      <span className="notes-label">Notes:</span>
      <button
        type="button"
        className="notes-folder-btn"
        onClick={pick}
        title={status.folder ?? "Pick a folder to save session notes"}
      >
        {display}
      </button>
    </div>
  );
}

/// Trim long paths for the tiny banner. "/Users/akeen/Documents" -> ".../Documents".
function shortenPath(p: string): string {
  const cleaned = p.replace(/\/$/, "");
  const parts = cleaned.split("/").filter(Boolean);
  if (parts.length <= 2) return cleaned;
  return ".../" + parts.slice(-2).join("/");
}
