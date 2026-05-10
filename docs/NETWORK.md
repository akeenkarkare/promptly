# Promptly network audit

Promptly's privacy promise: **zero telemetry, no analytics, no account, no
phone-home of any kind.** This document lists every outbound network endpoint
the app may contact, why, and whether it is opt-in or always-on.

## Always allowed (local only)

| Host | Purpose |
|---|---|
| `http://localhost:11434` | Local Ollama server. User configurable; can be changed in Settings → Models. |

That's it. With "Run fully offline" enabled in Settings, even non-local
hosts in the allowlist below are blocked at the `reqwest` middleware layer.

## Opt-in (BYOK cloud providers)

Contacted only when the user enters an API key for that provider in
Settings → Cloud (BYOK) and explicitly switches the active LLM provider to
it. Keys are stored in the OS keychain (`keyring-rs`) — never on disk in
plaintext, never logged.

| Host | Provider | Why |
|---|---|---|
| `https://api.anthropic.com` | Anthropic | Claude chat completions |
| `https://api.openai.com` | OpenAI | GPT chat completions |
| `https://generativelanguage.googleapis.com` | Google | Gemini chat completions |

## Never contacted

- **No analytics SDKs.** Sentry, PostHog, Segment, Mixpanel, Amplitude, etc.
  are all banned at the dependency level by `deny.toml`.
- **No auto-update endpoints.** `tauri-plugin-updater` is intentionally not
  installed. Update notifications are not part of the app.
- **No crash reporting.** Stack traces stay on the user's machine.
- **No model registry pings.** Whisper models are downloaded from a
  user-visible URL on first use, with a confirmation dialog.

## How this is enforced

1. **Content Security Policy.** `tauri.conf.json`'s `connect-src` directive
   restricts the renderer to exactly the hosts listed above.
2. **`cargo deny check`** runs in CI and fails if any banned crate is
   pulled in transitively.
3. **Network integration test (M4+).** A test will assert that no
   `reqwest::Client` request leaves the allowlist during a 5-minute
   simulated session.

If you find a network call that doesn't appear in this list, please open
an issue — it's a bug.
