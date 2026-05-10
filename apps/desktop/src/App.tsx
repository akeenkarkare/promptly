import { useEffect, useState } from "react";
import { CapabilityCard } from "./components/CapabilityCard";
import { getCapabilities, StealthCaps } from "./lib/capabilities";
import "./App.css";

function App() {
  const [caps, setCaps] = useState<StealthCaps | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getCapabilities()
      .then(setCaps)
      .catch((e) => setError(String(e)));
  }, []);

  return (
    <div className="overlay" data-tauri-drag-region>
      <header className="overlay-header" data-tauri-drag-region>
        <span className="overlay-title">Promptly</span>
        <span className="overlay-status">M1 · skeleton</span>
      </header>

      <section className="overlay-body">
        {error && <div className="error">Failed to load capabilities: {error}</div>}
        {caps && <CapabilityCard caps={caps} />}
        {!caps && !error && <div className="loading">Detecting capabilities…</div>}

        <div className="placeholder">
          Live transcript and copilot arrive in M2 / M3.
        </div>
      </section>
    </div>
  );
}

export default App;
