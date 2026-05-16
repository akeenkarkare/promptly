import { useState } from "react";
import { llmAsk } from "../lib/llm";

interface Props {
  onError: (msg: string) => void;
}

export function AskButton({ onError }: Props) {
  const [busy, setBusy] = useState(false);

  async function handleAsk() {
    setBusy(true);
    try {
      await llmAsk();
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <button
      type="button"
      className="ask-button"
      onClick={handleAsk}
      disabled={busy}
      title="Suggest a response based on the recent transcript"
    >
      {busy ? "Asking…" : "Ask"}
    </button>
  );
}
