import { useEffect, useState } from "react";
import {
  DoneEvent,
  ErrorEvent,
  onLlmDone,
  onLlmError,
  onLlmStart,
  onLlmToken,
  StartEvent,
  TokenEvent,
} from "../lib/llm";

interface Entry {
  /// Trigger question, or "" for auto-suggest.
  question: string;
  text: string;
  state: "loading" | "streaming" | "done" | "error";
}

export function AnswerStream() {
  const [entries, setEntries] = useState<Entry[]>([]);

  useEffect(() => {
    const unlisteners: Promise<() => void>[] = [
      onLlmStart((e: StartEvent) => {
        // Open a placeholder card immediately. Sits in "loading" until
        // the first token lands (Ollama cold-load can take 5-15s).
        setEntries((prev) => [
          ...prev,
          { question: e.question, text: "", state: "loading" },
        ]);
      }),

      onLlmToken((e: TokenEvent) => {
        setEntries((prev) => {
          if (prev.length === 0) {
            // Token without start — defensive, shouldn't happen.
            return [{ question: "", text: e.text, state: "streaming" }];
          }
          const last = prev[prev.length - 1];
          // If the last entry is already done/error, this token is a new stream.
          if (last.state === "done" || last.state === "error") {
            return [...prev, { question: "", text: e.text, state: "streaming" }];
          }
          // First token of an existing loading/streaming card.
          const next = prev.slice(0, -1);
          next.push({
            ...last,
            state: "streaming",
            text: last.text + e.text,
          });
          return next;
        });
      }),

      onLlmDone((e: DoneEvent) => {
        setEntries((prev) => {
          if (prev.length === 0) return prev;
          const next = prev.slice();
          const last = next[next.length - 1];
          next[next.length - 1] = { ...last, question: e.question, state: "done" };
          return next;
        });
      }),

      onLlmError((e: ErrorEvent) => {
        setEntries((prev) => {
          const next = prev.slice();
          if (
            next.length > 0 &&
            (next[next.length - 1].state === "streaming" ||
              next[next.length - 1].state === "loading")
          ) {
            next[next.length - 1] = {
              ...next[next.length - 1],
              state: "error",
              text: e.message,
            };
          } else {
            next.push({ question: "", text: e.message, state: "error" });
          }
          return next;
        });
      }),
    ];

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
          {e.state === "loading" ? (
            <div className="answer-loading">
              <span className="dot" />
              <span className="dot" />
              <span className="dot" />
            </div>
          ) : (
            <div className="answer-text">{e.text}</div>
          )}
        </div>
      ))}
    </div>
  );
}
