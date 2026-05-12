import { useEffect, useState } from "react";
import {
  captureStatus,
  DownloadProgress,
  getModelStatus,
  onModelDownload,
  startCapture,
  stopCapture,
} from "../lib/audio";

interface Props {
  onError: (msg: string) => void;
}

export function CaptureControls({ onError }: Props) {
  const [running, setRunning] = useState(false);
  const [busy, setBusy] = useState(false);
  const [modelPresent, setModelPresent] = useState<boolean | null>(null);
  const [progress, setProgress] = useState<DownloadProgress | null>(null);

  useEffect(() => {
    captureStatus().then(setRunning).catch(() => {});
    getModelStatus().then((s) => setModelPresent(s.present)).catch(() => {});
    const unlisten = onModelDownload((p) => setProgress(p));
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  async function handleStart() {
    setBusy(true);
    setProgress(null);
    try {
      await startCapture();
      setRunning(true);
      // Clear the download bar once capture is running — by this point the
      // model is on disk, regardless of whether we downloaded or used cache.
      setProgress(null);
      const status = await getModelStatus();
      setModelPresent(status.present);
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function handleStop() {
    setBusy(true);
    try {
      await stopCapture();
      setRunning(false);
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const pct =
    progress && progress.total > 0 ? Math.min(100, (progress.done * 100) / progress.total) : null;

  return (
    <div className="capture-controls">
      {!running ? (
        <button className="primary" onClick={handleStart} disabled={busy}>
          {busy ? (modelPresent === false ? "Preparing…" : "Starting…") : "Start capture"}
        </button>
      ) : (
        <button className="secondary" onClick={handleStop} disabled={busy}>
          Stop
        </button>
      )}
      {pct !== null && progress && (
        <div className="dl-progress">
          <div className="dl-bar" style={{ width: `${pct}%` }} />
          <span className="dl-label">
            Downloading Whisper model — {(progress.done / 1024 / 1024).toFixed(1)} /{" "}
            {(progress.total / 1024 / 1024).toFixed(1)} MB
          </span>
        </div>
      )}
    </div>
  );
}
