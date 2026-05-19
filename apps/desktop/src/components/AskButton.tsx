import { useEffect, useState } from "react";
import {
  llmAsk,
  llmCancel,
  onHotkeyAsk,
  onLlmDone,
  onLlmError,
  onLlmStart,
} from "../lib/llm";

interface Props {
  onError: (msg: string) => void;
}

export function AskButton({ onError }: Props) {
  /// "asking" between llm:start and llm:done/error. Source of truth is
  /// Rust events, not local optimism — auto-suggest also flips this so
  /// the button correctly becomes Stop during an automatic stream.
  const [asking, setAsking] = useState(false);

  useEffect(() => {
    const unlisteners: Promise<() => void>[] = [
      onLlmStart(() => setAsking(true)),
      onLlmDone(() => setAsking(false)),
      onLlmError(() => setAsking(false)),
      // Cmd/Ctrl+Shift+Return mirrors a click on the Ask button.
      onHotkeyAsk(() => {
        // If a stream is in flight, hotkey cancels it; otherwise it asks.
        // This matches what clicking the button does in either state.
        // We read the latest `asking` via a functional setState dance to
        // avoid stale-closure issues.
        setAsking((prev) => {
          if (prev) {
            llmCancel().catch((e) => onError(String(e)));
          } else {
            llmAsk().catch((e) => onError(String(e)));
          }
          return prev;
        });
      }),
    ];
    return () => {
      for (const u of unlisteners) u.then((fn) => fn());
    };
  }, [onError]);

  async function handle() {
    try {
      if (asking) {
        await llmCancel();
      } else {
        await llmAsk();
      }
    } catch (e) {
      onError(String(e));
    }
  }

  return (
    <button
      type="button"
      className={asking ? "ask-button stop" : "ask-button"}
      onClick={handle}
      title={
        asking
          ? "Cancel the current answer (Cmd+Shift+Return)"
          : "Suggest a response based on the recent transcript (Cmd+Shift+Return)"
      }
    >
      {asking ? "Stop" : "Ask"}
    </button>
  );
}
