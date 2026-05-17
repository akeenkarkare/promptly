import { useEffect, useState } from "react";
import { llmAsk, onLlmDone, onLlmError, onLlmStart } from "../lib/llm";

interface Props {
  onError: (msg: string) => void;
}

export function AskButton({ onError }: Props) {
  /// "asking" while a stream is in flight (start → done/error). Source of
  /// truth is the Rust side via the LLM events, not local optimism, so
  /// auto-suggest also disables the button while running.
  const [asking, setAsking] = useState(false);

  useEffect(() => {
    const unlisteners: Promise<() => void>[] = [
      onLlmStart(() => setAsking(true)),
      onLlmDone(() => setAsking(false)),
      onLlmError(() => setAsking(false)),
    ];
    return () => {
      for (const u of unlisteners) u.then((fn) => fn());
    };
  }, []);

  async function handleAsk() {
    try {
      await llmAsk();
    } catch (e) {
      onError(String(e));
    }
  }

  return (
    <button
      type="button"
      className="ask-button"
      onClick={handleAsk}
      disabled={asking}
      title="Suggest a response based on the recent transcript"
    >
      Ask
    </button>
  );
}
