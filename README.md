<p align="center">
  <img src="docs/banner.svg" alt="RustDrop — Offline-First Windows to Android File Sharing" width="100%" />
</p>

<p align="center">
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-stable-orange?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" /></a>
  <a href="https://v2.tauri.app/"><img src="https://img.shields.io/badge/Tauri-2.x-24C8DB?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri 2" /></a>
  <a href="https://react.dev/"><img src="https://img.shields.io/badge/React-19-61DAFB?style=for-the-badge&logo=react&logoColor=black" alt="React 19" /></a>
  <a href="https://www.typescriptlang.org/"><img src="https://img.shields.io/badge/TypeScript-5.9-3178C6?style=for-the-badge&logo=typescript&logoColor=white" alt="TypeScript" /></a>
  <a href="https://vite.dev/"><img src="https://img.shields.io/badge/Vite-6-646CFF?style=for-the-badge&logo=vite&logoColor=white" alt="Vite" /></a>
  <a href="https://www.sqlite.org/"><img src="https://img.shields.io/badge/SQLite-Local-003B57?style=for-the-badge&logo=sqlite&logoColor=white" alt="SQLite" /></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D4?style=flat-square&logo=windows&logoColor=white" alt="Windows" />
  <img src="https://img.shields.io/badge/Mobile-Android%20Browser-3DDC84?style=flat-square&logo=android&logoColor=white" alt="Android Browser" />
  <img src="https://img.shields.io/badge/Connection-Wi--Fi%20Direct-8B5CF6?style=flat-square&logo=wifi&logoColor=white" alt="Wi-Fi Direct" />
  <img src="https://img.shields.io/badge/Privacy-No%20Cloud%20%7C%20No%20Accounts-10B981?style=flat-square" alt="Privacy" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-F59E0B?style=flat-square" alt="MIT License" /></a>
</p>

---

**RustDrop** is a fast, offline-first desktop application that transfers files directly between a **Windows PC** and an **Android phone** over **Wi-Fi Direct** — no router, no internet connection, no cloud storage, no accounts, and no USB cables required.

---

## ✨ Features

- **📡 Built-In Wi-Fi Direct Group Owner** — Windows hosts a temporary, password-protected wireless network using native WinRT `WiFiDirectAdvertisementPublisher` APIs.
- **📷 Dual QR Pairing** — Scan Step 1 with your **Android Camera** or **Google Lens** to join the Wi-Fi Direct network, then scan Step 2 to open RustDrop securely in Android Chrome. Zero manual IP typing.
- **⚡ Two-Way Streaming Transfers**
  - **Windows → Android**: Stream selected files directly from disk with live progress, speed, cancel, and automatic **SSE** file-list sync.
  - **Android → Windows**: Upload multiple photos, videos, PDFs, or any file directly to your chosen folder with `.part` temp files and atomic completion.
- **🖱️ Native PC Drag & Drop** — Drop files from Windows Explorer directly onto RustDrop to queue them immediately.
- **📂 Open & Locate Received Files** — Open completed received files or reveal them in Windows Explorer right from the **Receive Files** and **Transfers** pages.
- **🗂️ Persistent Transfer History** — Local SQLite database stores sent/received records with tabs, search, filters, pagination, and selective delete.
- **🛡️ Secure Device Management** — Disconnect or permanently revoke paired phones at any time (immediately invalidating sessions).
- **🔔 Rich In-App Notifications & System Tray** — Color-coded notification cards, Windows system tray menu, and persistent Light/Dark/System themes.
- **📱 Offline Mobile Web Client** — Self-hosted `/connect` page served straight from Axum with zero external assets or CDNs.

---

## 📸 Screenshots

### Overview (Connected & Live Transfer)
<p align="center">
  <img src="docs/screenshots/live-sending.png" alt="RustDrop Overview — Connected and Sending" width="100%" />
</p>

| Dual QR Pairing (Wi-Fi Direct) | Send Files (Drag & Drop) |
| :---: | :---: |
| <img src="docs/screenshots/connect-qr.png" alt="Connect Android Phone QR Modal" width="100%" /> | <img src="docs/screenshots/send-files.jpg" alt="Send Files Page" width="100%" /> |

| Receive Files | Transfer History |
| :---: | :---: |
| <img src="docs/screenshots/receive-files.png" alt="Receive Files Page" width="100%" /> | <img src="docs/screenshots/transfers.png" alt="Transfers Page" width="100%" /> |

| Connected Devices | Settings |
| :---: | :---: |
| <img src="docs/screenshots/devices.png" alt="Connected Devices Page" width="100%" /> | <img src="docs/screenshots/settings.png" alt="Settings Page" width="100%" /> |

| About RustDrop | Android Mobile Client |
| :---: | :---: |
| <img src="docs/screenshots/about.png" alt="About RustDrop Page" width="100%" /> | <img src="docs/screenshots/android-client.png" alt="Android Browser Client" width="260" /> |

---

## 🔄 How It Works

```mermaid
flowchart LR
    PC["Windows PC\n(RustDrop Desktop)"] -- "1. Start Wi-Fi Direct GO\n(WinRT API)" --> AP["DIRECT-RD-XXXXXX\n(WPA2, In-Memory)"]
    PHONE["Android Phone\n(Chrome Browser)"] -- "2. Scan Wi-Fi QR" --> AP
    PHONE -- "3. Scan Pairing QR\n(#token=...)" --> SERVER["Axum HTTP Server\n(0.0.0.0:38471)"]
    SERVER <-- "4. Stream Files + SSE Sync\n(Bearer Session)" --> PHONE
    PC --- DB["Local SQLite\n(History & Settings)"]
```

---

## 🏗️ Project Structure

```text
RustDrop/
├── docs/
│   ├── banner.svg                  # README header banner
│   └── screenshots/                # Desktop & Android screenshots
├── src/                            # React 19 + TypeScript frontend
│   ├── components/
│   │   ├── Sidebar.tsx             # Collapsible color-coded navigation
│   │   ├── ConnectModal.tsx        # Dual QR Wi-Fi Direct pairing modal
│   │   ├── OverviewPage.tsx        # Hero banner, status & quick actions
│   │   ├── SendFilesPage.tsx       # Drag & drop + outgoing file list
│   │   ├── ReceiveFilesPage.tsx    # Destination folder + received files
│   │   ├── TransfersPage.tsx       # Live transfers & searchable history
│   │   ├── DevicesPage.tsx         # Paired & revoked device management
│   │   ├── SettingsPage.tsx        # Grouped persistent settings
│   │   └── AboutPage.tsx           # Privacy, version & reconnect guide
│   ├── utils/
│   │   ├── format.ts               # Bytes, dates, paths & file categories
│   │   └── wifiQr.ts               # WPA/WPA2 Wi-Fi QR payload builder
│   ├── api.ts                      # Typed Tauri IPC client
│   ├── types.ts                    # Shared TypeScript interfaces
│   ├── styles.css                  # Multi-color gradient Light/Dark theme
│   └── App.tsx                     # App shell, drag-drop & notifications
├── src-tauri/                      # Rust + Tauri 2 backend
│   ├── assets/
│   │   └── connect.html            # Self-hosted mobile web client
│   └── src/
│       ├── commands.rs             # Tauri commands (server, files, open/reveal)
│       ├── history.rs              # SQLite transfer history & recovery
│       ├── settings.rs             # Persisted user preferences
│       ├── lib.rs                  # App setup, tray icon & lifecycle
│       └── server/
│           ├── mod.rs              # Server manager & lifecycle
│           ├── http.rs             # Axum routes, SSE & auth middleware
│           ├── pairing.rs          # CSPRNG tokens & device sessions
│           ├── transfer.rs         # Async streaming downloads (PC → Phone)
│           ├── upload.rs           # Atomic streaming uploads (Phone → PC)
│           ├── wifi_direct.rs      # WinRT Wi-Fi Direct Group Owner
│           ├── connectivity.rs     # Connection state snapshot
│           └── network.rs          # IPv4 helpers & URL builders
├── CONTRIBUTING.md
├── SECURITY.md
└── LICENSE
```

---

## 🔒 Security Highlights

- **In-memory credentials only**: Wi-Fi Direct WPA2 passphrases and pairing tokens are generated with a CSPRNG, never logged, never saved to disk, and wiped on stop or error.
- **URL fragment pairing**: Pairing tokens use `#token=...` instead of query strings and are checked with constant-time equality (`subtle::ConstantTimeEq`).
- **Strict containment**: Arbitrary filesystem paths are never exposed to mobile devices. Uploads write to `.part` temp files inside the chosen folder and clean up on failure or cancellation.
- **No cloud, no telemetry**: Everything stays on your local Windows PC and direct Wi-Fi link.

See [SECURITY.md](SECURITY.md) for the full security policy.

---

## 🚀 Getting Started

### Prerequisites

- **Windows 10/11** with a Wi-Fi Direct–capable adapter
- **Rust** (stable, with `rustfmt` and `clippy`)
- **Node.js** 18+ LTS and **npm**

### Run in Development

```powershell
npm install
npm run tauri dev
```

### Build Production Installer

```powershell
npm run tauri build
```

> **Firewall note:** When prompted by Windows Firewall, allow RustDrop on **Private networks**. Do not disable Windows Firewall.

---

## 🧪 Verification & Tests

```powershell
# Frontend type-check & production build
npm run build

# Rust formatting, strict linting & tests
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Latest verified suite: **`npm run build` passed**, **`cargo fmt --check` passed**, **`cargo clippy --all-targets -- -D warnings` passed**, and **`cargo test`: 43 passed, 0 failed, 1 ignored** (manual buffer benchmark).

---

## 🤝 Contributing

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for setup and code guidelines.

## 📄 License

Licensed under the [MIT License](LICENSE).

---

## 👨‍💻 Developer

**Designed & Built with ❤️ by Jalaluddin Khan**  
`Software Developer · BS Computer Science · @jalalakbar47 · GPGC Khar Bajaur`

<p>
  <a href="https://github.com/jalalakbar47"><img src="https://img.shields.io/badge/GitHub-jalalakbar47-181717?style=for-the-badge&logo=github&logoColor=white" alt="GitHub" /></a>
  <a href="https://www.linkedin.com/in/jalalakbar47"><img src="https://img.shields.io/badge/LinkedIn-jalalakbar47-0A66C2?style=for-the-badge&logo=linkedin&logoColor=white" alt="LinkedIn" /></a>
  <a href="mailto:jalalakbarbjr@gmail.com"><img src="https://img.shields.io/badge/Email-jalalakbarbjr%40gmail.com-EA4335?style=for-the-badge&logo=gmail&logoColor=white" alt="Email" /></a>
</p>

<p align="center"><strong>Dedicated To My ❤️ J/S — My Inspiration.</strong></p>
