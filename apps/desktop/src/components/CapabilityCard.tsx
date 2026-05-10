import { StealthCaps } from "../lib/capabilities";

interface Props {
  caps: StealthCaps;
}

export function CapabilityCard({ caps }: Props) {
  const trueHide = caps.true_hide_from_capture;
  const headline = trueHide
    ? "Hidden from screen share"
    : caps.auto_hide_on_share === "none"
      ? "Visible to screen share"
      : "Auto-hide when share is detected";

  return (
    <div className="capcard">
      <div className="capcard-row">
        <span className={`capcard-dot ${trueHide ? "good" : "warn"}`} />
        <span className="capcard-headline">{headline}</span>
      </div>
      <div className="capcard-meta">
        {caps.os} {caps.os_version} · audio: {caps.system_audio.backend.replace(/_/g, " ")}
      </div>
      <ul className="capcard-notes">
        {caps.notes.map((n, i) => (
          <li key={i}>{n}</li>
        ))}
      </ul>
    </div>
  );
}
