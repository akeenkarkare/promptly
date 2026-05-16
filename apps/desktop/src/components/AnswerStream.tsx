import { useEffect, useState } from "react";
import { DoneEvent, ErrorEvent, onLlmDone, onLlmError, onLlmToken, TokenEvent } from "../lib/llm";

interface Entry {
  /// Trigger question, or "" for auto-suggest.
  question: string;
  text: string;
  state: "streaming" | "done" | "error";
}

export function AnswerStream() {
  const [entries, setEntries] = useState<Entry[]>([]);

  useEffect(() => {
    const unlisteners: Promise<() => void>[] = [];

    unlisteners.push(
      onLlmToken((e: TokenEvent) => {
        setEntries((prev) => {
          const last = prev[prev.length - 1];
          // First token after `done` means a new stream started; open a new entry.
          if (!last || last.state !== "streaming") {
            return [...prev, { question: "", text: e.text, state: "streaming" }];
          }
          const next = prev.slice(0, -1);
          next.push({ ...last, text: last.text + e.text });
          return next;
        });
      }),
    );

    unlisteners.push(
      onLlmDone((e: DoneEvent) => {
        setEntries((prev) => {
          if (prev.length === 0) return prev;
          const next = prev.slice();
          const last = next[next.length - 1];
          next[next.length - 1] = { ...last, question: e.question, state: "done" };
          return next;
        });
      }),
    );

    unlisteners.push(
      onLlmError((e: ErrorEvent) => {
        setEntries((prev) => {
          const next = prev.slice();
          if (next.length > 0 && next[next.length - 1].state === "streaming") {
            next[next.length - 1] = { ...next[next.length - 1], state: "error", text: e.message };
          } else {
            next.push({ question: "", text: e.message, state: "error" });
          }
          return next;
        });
      }),
    );

    return () => {
      for (const u of unlisteners) u.then((fn) => fn());
    };
  }, []);

  if (entries.length === 0) return null;

  return (
    <div className="answers">
      {entries.map((e, i) => (
        <div key={i} className={`answer answer-${e.state}`}>
          {e.question ? (
            <div className="answer-q">"{e.question}"</div>
          ) : (
            <div className="answer-q answer-q-auto">auto-suggest</div>
          )}
          <div className="answer-text">{e.text}</div>
        </div>
      ))}
    </div>
  );
}
