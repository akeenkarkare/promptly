import { useEffect, useRef } from "react";
import { TranscriptDelta } from "../lib/audio";

interface Props {
  lines: TranscriptDelta[];
}

export function Transcript({ lines }: Props) {
  const endRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: "smooth", block: "end" });
  }, [lines.length]);

  if (lines.length === 0) {
    return <div className="transcript-empty">Start capture to see live transcription.</div>;
  }
  return (
    <div className="transcript">
      {lines.map((l, i) => (
        <div key={`${l.started_at}-${i}`} className={`tline tline-${l.channel}`}>
          <span className="tline-tag">{l.channel === "mic" ? "you" : "them"}</span>
          <span className="tline-text">{l.text}</span>
        </div>
      ))}
      <div ref={endRef} />
    </div>
  );
}
