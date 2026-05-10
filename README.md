# Promptly

A free, local, private, cross-platform live-meeting copilot. Listens to
mic + system audio, transcribes locally with Whisper, answers via local
Ollama, and saves Markdown notes — without sending your meetings to
anyone's cloud.

## Why another Cluely clone?

Existing OSS alternatives stop at macOS + Windows, require cloud STT, or
ship analytics SDKs. Promptly fills the real gaps:

1. **All 3 OSes from day 1.** Windows, macOS, Linux (X11 + Wayland).
2. **Truly offline by default.** Local Whisper + local Ollama. No cloud
   dependency to function.
3. **Honest stealth capability matrix.** In-product card tells you exactly
   what hide-from-share can and can't do on your OS — see [NETWORK.md](docs/NETWORK.md).
4. **Zero telemetry, no account, no analytics SDK.** Enforced by CI
   (`cargo deny check`) and a CSP `connect-src` allowlist.

## Status

**M1 — skeleton.** Tauri 2 + React overlay with capability detection and
content-protected window. Audio + STT + LLM land in M2–M3. See
[the plan](https://github.com/akeen/promptly/blob/main/.claude-plan.md).

## Build from source

### macOS / Windows

```bash
cd apps/desktop
npm install
npm run tauri dev
```

### Linux

```bash
./scripts/install-linux-deps.sh
cd apps/desktop
npm install
npm run tauri dev
```

## License

MIT OR Apache-2.0.
