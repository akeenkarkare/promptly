import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";

export type Persona = "generic" | "interviewer" | "coding-buddy" | "sales-coach";

export const PERSONAS: { id: Persona; label: string }[] = [
  { id: "generic", label: "Generic" },
  { id: "interviewer", label: "Interviewer" },
  { id: "coding-buddy", label: "Coding Buddy" },
  { id: "sales-coach", label: "Sales Coach" },
];

export interface StartEvent {
  question: string;
}
export interface TokenEvent {
  text: string;
}
export interface DoneEvent {
  question: string;
}
export interface ErrorEvent {
  message: string;
}

export function listOllamaModels(): Promise<string[]> {
  return invoke<string[]>("list_ollama_models");
}

export interface OllamaStatus {
  installed: boolean;
  reachable: boolean;
  models: string[];
  recommended_pull: string;
}

export function ollamaStatus(): Promise<OllamaStatus> {
  return invoke<OllamaStatus>("ollama_status");
}

export interface PullProgressEvent {
  model: string;
  status: string;
  done: number;
  total: number;
}

export interface PullDoneEvent {
  model: string;
}

export interface PullErrorEvent {
  model: string;
  message: string;
}

export function pullModel(model: string): Promise<void> {
  return invoke<void>("pull_model", { model });
}

export function onPullProgress(cb: (e: PullProgressEvent) => void): Promise<UnlistenFn> {
  return listen<PullProgressEvent>("pull:progress", (e) => cb(e.payload));
}

export function onPullDone(cb: (e: PullDoneEvent) => void): Promise<UnlistenFn> {
  return listen<PullDoneEvent>("pull:done", (e) => cb(e.payload));
}

export function onPullError(cb: (e: PullErrorEvent) => void): Promise<UnlistenFn> {
  return listen<PullErrorEvent>("pull:error", (e) => cb(e.payload));
}

export function getPersona(): Promise<Persona> {
  return invoke<Persona>("get_persona");
}

export function setPersona(persona: Persona): Promise<void> {
  return invoke<void>("set_persona", { persona });
}

export function getModel(): Promise<string> {
  return invoke<string>("get_model");
}

export function setModel(model: string): Promise<void> {
  return invoke<void>("set_model", { model });
}

export function llmAsk(question?: string): Promise<void> {
  return invoke<void>("llm_ask", { question });
}

export function llmCancel(): Promise<void> {
  return invoke<void>("llm_cancel");
}

export function onHotkeyAsk(cb: () => void): Promise<UnlistenFn> {
  return listen<null>("hotkey:ask", () => cb());
}

export function onLlmStart(cb: (e: StartEvent) => void): Promise<UnlistenFn> {
  return listen<StartEvent>("llm:start", (e) => cb(e.payload));
}

export function onLlmToken(cb: (e: TokenEvent) => void): Promise<UnlistenFn> {
  return listen<TokenEvent>("llm:token", (e) => cb(e.payload));
}

export function onLlmDone(cb: (e: DoneEvent) => void): Promise<UnlistenFn> {
  return listen<DoneEvent>("llm:done", (e) => cb(e.payload));
}

export function onLlmError(cb: (e: ErrorEvent) => void): Promise<UnlistenFn> {
  return listen<ErrorEvent>("llm:error", (e) => cb(e.payload));
}
