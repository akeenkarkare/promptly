import { useEffect, useState } from "react";
import { CaptureControls } from "./components/CaptureControls";
import { CapabilityCard } from "./components/CapabilityCard";
import { Transcript } from "./components/Transcript";
import { getCapabilities, StealthCaps } from "./lib/capabilities";
import { onTranscript, TranscriptDelta } from "./lib/audio";
import "./App.css";

function App() {
  const [caps, setCaps] = useState<StealthCaps | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [lines, setLines] = useState<TranscriptDelta[]>([]);

  useEffect(() => {
    getCapabilities()
      .then(setCaps)
      .catch((e) => setError(String(e)));

    const unlisten = onTranscript((d) => {
      setLines((prev) => [...prev, d]);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  return (
    <div className="overlay" data-tauri-drag-region>
      <header className="overlay-header" data-tauri-drag-region>
        <span className="overlay-title">Promptly</span>
        <span className="overlay-status">M2 · audio + STT</span>
      </header>

      <section className="overlay-body">
        {error && <div className="error">{error}</div>}
        {caps && <CapabilityCard caps={caps} />}
        {!caps && !error && <div className="loading">Detecting capabilities…</div>}

        <CaptureControls onError={setError} />
        <Transcript lines={lines} />
      </section>
    </div>
  );
}

export default App;
