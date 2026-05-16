import { PERSONAS, Persona } from "../lib/llm";

interface Props {
  active: Persona;
  onChange: (p: Persona) => void;
}

export function PersonaPicker({ active, onChange }: Props) {
  return (
    <div className="persona-row" role="tablist" aria-label="Active persona">
      {PERSONAS.map((p) => (
        <button
          key={p.id}
          type="button"
          role="tab"
          aria-selected={p.id === active}
          className={p.id === active ? "persona-chip active" : "persona-chip"}
          onClick={() => onChange(p.id)}
        >
          {p.label}
        </button>
      ))}
    </div>
  );
}
