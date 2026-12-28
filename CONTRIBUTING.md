# Contributing to RustDrop

Thank you for helping improve RustDrop!

## Prerequisites

- **Windows 10/11** with a Wi-Fi Direct–capable wireless adapter
- **Rust** (stable toolchain with `rustfmt` and `clippy`)
- **Node.js** (18+ LTS) and **npm**
- **WebView2 Runtime** (preinstalled on Windows 11)

## Local Development

```powershell
# Install frontend dependencies
npm install

# Run the desktop app in development mode
npm run tauri dev
```

## Quality Checks

Before submitting a pull request, make sure all checks pass:

```powershell
# Frontend type-check + production build
npm run build

# Rust formatting, linting, and tests
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Code Guidelines

- Keep Rust modules small, focused, and well-tested.
- Keep Wi-Fi passwords, pairing tokens, and arbitrary Windows paths out of logs, persistence, and API responses.
- Prefer established Tauri 2 APIs and avoid unnecessary dependencies.
- Keep UI changes consistent with both Light and Dark themes and honor `prefers-reduced-motion`.
