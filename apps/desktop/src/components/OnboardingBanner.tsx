import { useCallback, useEffect, useState } from "react";
import {
  ollamaStatus,
  OllamaStatus,
  onPullDone,
  onPullError,
  onPullProgress,
  pullModel,
  PullProgressEvent,
} from "../lib/llm";

type Phase =
  | { kind: "loading" }
  | { kind: "not-installed" }
  | { kind: "not-running" }
  | { kind: "pulling"; model: string; pct: number; status: string }
  | { kind: "pull-error"; model: string; message: string }
  | { kind: "ready"; model: string };

export function OnboardingBanner() {
  const [phase, setPhase] = useState<Phase>({ kind: "loading" });

  const refresh = useCallback(async () => {
    try {
      const s = await ollamaStatus();
      setPhase(mapStatus(s, autoPullIfEmpty));
    } catch (e) {
      // If the command itself fails, surface as not-running.
      console.warn("ollamaStatus failed", e);
      setPhase({ kind: "not-running" });
    }
  }, []);

  // Triggered when Ollama is up but has zero models: start a pull of the
  // recommended default and let the listeners drive the UI.
  const autoPullIfEmpty = useCallback((model: string) => {
    setPhase({ kind: "pulling", model, pct: 0, status: "starting" });
    pullModel(model).catch((e) => {
      setPhase({ kind: "pull-error", model, message: String(e) });
    });
  }, []);

  useEffect(() => {
    refresh();

    const unlisteners: Promise<() => void>[] = [
      onPullProgress((e: PullProgressEvent) => {
        setPhase((prev) => {
          if (prev.kind !== "pulling" || prev.model !== e.model) return prev;
          const pct = e.total > 0 ? Math.min(100, (e.done * 100) / e.total) : prev.pct;
          return { kind: "pulling", model: e.model, pct, status: e.status };
        });
      }),
      onPullDone((e) => {
        setPhase({ kind: "ready", model: e.model });
      }),
      onPullError((e) => {
        setPhase({ kind: "pull-error", model: e.model, message: e.message });
      }),
    ];

    return () => {
      for (const u of unlisteners) u.then((fn) => fn());
    };
  }, [refresh]);

  // Once we land in "ready", auto-hide after a beat.
  const [hidden, setHidden] = useState(false);
  useEffect(() => {
    if (phase.kind === "ready") {
      const t = setTimeout(() => setHidden(true), 4000);
      return () => clearTimeout(t);
    }
    setHidden(false);
  }, [phase.kind]);

  if (phase.kind === "loading" || hidden) return null;

  return <div className={`onboard onboard-${phase.kind}`}>{renderBody(phase, refresh)}</div>;
}

function mapStatus(s: OllamaStatus, autoPull: (model: string) => void): Phase {
  if (!s.reachable) {
    return s.installed ? { kind: "not-running" } : { kind: "not-installed" };
  }
  if (s.models.length === 0) {
    // Reachable but empty — auto-pull the recommended default.
    autoPull(s.recommended_pull);
    return { kind: "pulling", model: s.recommended_pull, pct: 0, status: "starting" };
  }
  return { kind: "ready", model: s.models[0] };
}

function renderBody(phase: Phase, refresh: () => void) {
  switch (phase.kind) {
    case "not-installed":
      return (
        <>
          <div className="onboard-title">Ollama not installed</div>
          <div className="onboard-body">
            Promptly needs Ollama for local AI suggestions.{" "}
            <a href="https://ollama.com/download" target="_blank" rel="noreferrer">
              Download Ollama
            </a>{" "}
            (or <code>brew install ollama</code> on macOS), then click recheck.
          </div>
          <button type="button" className="onboard-btn" onClick={refresh}>
            Recheck
          </button>
        </>
      );

    case "not-running":
      return (
        <>
          <div className="onboard-title">Ollama isn't running</div>
          <div className="onboard-body">
            Start the Ollama app or run <code>ollama serve</code> in your terminal.
          </div>
          <button type="button" className="onboard-btn" onClick={refresh}>
            Recheck
          </button>
        </>
      );

    case "pulling": {
      const pct = phase.pct.toFixed(0);
      return (
        <>
          <div className="onboard-title">
            Pulling {phase.model}… <span className="onboard-pct">{pct}%</span>
          </div>
          <div className="onboard-body">{phase.status}</div>
          <div className="onboard-bar">
            <div className="onboard-bar-fill" style={{ width: `${pct}%` }} />
          </div>
        </>
      );
    }

    case "pull-error":
      return (
        <>
          <div className="onboard-title">Pull failed: {phase.model}</div>
          <div className="onboard-body">{phase.message}</div>
          <button type="button" className="onboard-btn" onClick={refresh}>
            Retry
          </button>
        </>
      );

    case "ready":
      return (
        <>
          <div className="onboard-title">Ready · {phase.model}</div>
        </>
      );
  }
}
