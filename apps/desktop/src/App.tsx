import { useEffect, useState } from "react";
import { AnswerStream } from "./components/AnswerStream";
import { AskButton } from "./components/AskButton";
import { CaptureControls } from "./components/CaptureControls";
import { CapabilityCard } from "./components/CapabilityCard";
import { NotesBanner } from "./components/NotesBanner";
import { OnboardingBanner } from "./components/OnboardingBanner";
import { PersonaPicker } from "./components/PersonaPicker";
import { Transcript } from "./components/Transcript";
import { getCapabilities, StealthCaps } from "./lib/capabilities";
import { onTranscript, TranscriptDelta } from "./lib/audio";
import { getPersona, Persona, setPersona } from "./lib/llm";
import "./App.css";

function App() {
  const [caps, setCaps] = useState<StealthCaps | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [lines, setLines] = useState<TranscriptDelta[]>([]);
  const [persona, setPersonaState] = useState<Persona>("generic");

  useEffect(() => {
    getCapabilities().then(setCaps).catch((e) => setError(String(e)));
    getPersona().then(setPersonaState).catch(() => {});

    const unlisten = onTranscript((d) => {
      setLines((prev) => [...prev, d]);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  async function handlePersonaChange(p: Persona) {
    setPersonaState(p);
    try {
      await setPersona(p);
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div className="overlay" data-tauri-drag-region>
      <header className="overlay-header" data-tauri-drag-region>
        <span className="overlay-title">Promptly</span>
        <NotesBanner />
      </header>

      <section className="overlay-body">
        {error && <div className="error">{error}</div>}
        <OnboardingBanner />
        {caps && <CapabilityCard caps={caps} />}
        {!caps && !error && <div className="loading">Detecting capabilities…</div>}

        <PersonaPicker active={persona} onChange={handlePersonaChange} />

        <div className="ctl-row">
          <CaptureControls onError={setError} />
          <AskButton onError={setError} />
        </div>

        <AnswerStream />
        <Transcript lines={lines} />
      </section>
    </div>
  );
}

export default App;
