# Security

## Reporting vulnerabilities

Please open a GitHub security advisory or email the maintainers privately
before filing a public issue.

## Threat model summary

Promptly is a desktop app that processes meeting audio locally. The
primary threats we care about:

1. **Audio leaving the device.** Mitigated: local Whisper, local Ollama
   default, network audit in [docs/NETWORK.md](docs/NETWORK.md), CSP
   `connect-src` allowlist, banned analytics crates (`deny.toml`).
2. **Cloud API keys leaking.** Mitigated: keys stored only in the OS
   keychain via `keyring-rs` (Keychain / Credential Manager / libsecret).
   Never written to disk in plaintext, never logged.
3. **Overlay visible during screen share.** Partially mitigated. See the
   honest capability matrix in-product and in the README:
   - Windows 10 2004+ / macOS ≤ 14: true hide via OS APIs.
   - macOS 15.4+ / Linux: auto-hide on capture detected (best effort).
4. **Notes files containing sensitive transcript data.** Stored unencrypted
   in a user-chosen folder. Users are encouraged to put that folder on an
   encrypted volume (FileVault, BitLocker, LUKS).

## Out of scope for v1

- Hardened-runtime escape, kernel-mode capture (a video recorder pointed
  at the screen will always defeat any window-exclusion API).
- Multi-user / shared-machine threat models.
