# Security Policy

RustDrop is built as an **offline-first, local-only** file-sharing application with zero cloud services, zero user accounts, and zero telemetry.

## Core Security Guarantees

- **Ephemeral Wi-Fi Direct Credentials**
  - Each Wi-Fi Direct session generates a unique `DIRECT-RD-XXXXXX` SSID and a 16-character CSPRNG WPA2 passphrase.
  - Credentials exist **in memory only** — never logged, never saved to SQLite or settings, and cleared on stop or error.
- **Zero-Leak Pairing Tokens**
  - Pairing tokens are 256-bit CSPRNG values placed in the URL fragment (`#token=...`) rather than the query string so they are not recorded in HTTP logs.
  - Token comparison uses constant-time equality (`subtle::ConstantTimeEq`).
  - Rotating the server or stopping Wi-Fi Direct invalidates all active tokens and paired device sessions immediately.
- **Strict Device Authorization & Revocation**
  - Every file listing, download, upload, progress, cancel, and SSE endpoint requires an active Bearer session token.
  - One device cannot cancel or inspect another device's transfer.
  - Revoking a device invalidates its active session and blocks future pairing until explicitly re-allowed.
- **Path Traversal & Filesystem Protection**
  - Mobile clients never receive original Windows filesystem paths.
  - Outgoing downloads only serve files explicitly registered by the desktop user.
  - Incoming uploads stream to temporary `.part` files inside the explicitly chosen destination folder and are atomically renamed only after completion.
  - Filenames are sanitized against traversal (`..`, `/`, `\`) and reserved Windows device names.
  - `open_received_file` and `reveal_received_file` canonicalize paths and verify containment inside the selected destination folder.
- **Local-Only Persistence**
  - Transfer history and user settings are stored locally in SQLite inside the Windows app data directory. No file contents, passwords, or pairing tokens are stored.
- **Firewall Guidance**
  - Never disable Windows Firewall. When prompted, allow RustDrop on **Private networks** only.

## Reporting a Vulnerability

If you discover a security issue in RustDrop, please report it responsibly by opening a private security advisory in your repository host or contacting the maintainers directly before public disclosure. Include:

1. A concise description of the issue and affected component.
2. Steps to reproduce (using test files, not personal data).
3. Your Windows version, Wi-Fi adapter/driver, and Android version if relevant.
