# Credits & Third-Party Attributions

SceneGrid Studio is built with open-source software, fonts, and icon libraries. Thank you to their maintainers and contributors.

## Project License

SceneGrid Studio itself is licensed under the [MIT License](./LICENSE) — Copyright (c) 2026 Igor Zabrodin.

---

## Bundled Fonts

- **Medeo Sans & Medeo Mono** — Copyright 2026 The Medeo Project Authors (`https://github.com/DNFDEVS/medeo-font`), incorporating Geist, Inter, PT Sans/PT Serif, and Noto Serif Display lineage as credited in the bundled license notice.
  - **License:** SIL Open Font License 1.1
  - **License text:** [`crates/studio-desktop/ui/fonts/OFL.txt`](./crates/studio-desktop/ui/fonts/OFL.txt) (packaged as `THIRD-PARTY-LICENSES/Medeo-OFL.txt` in release archives)

---

## UI Icons

- **Lucide Icons** (`https://lucide.dev`) — **ISC License**, embedded at build time as native Slint vector paths via [`lucide-slint`](https://github.com/cnlancehu/lucide-slint) (`1.91.0`, `(MIT OR Apache-2.0) AND ISC`).

---

## Key Open-Source Rust Crates

Versions and SPDX license expressions below are verified directly against `Cargo.lock` / `cargo metadata --offline --locked`.

| Crate | Version | License | Repository | Role |
| --- | --- | --- | --- | --- |
| `slint` | `1.19.1` | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` | https://github.com/slint-ui/slint | Native desktop UI framework (`studio-desktop`) |
| `slint-build` | `1.19.1` | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` | https://github.com/slint-ui/slint | Compile-time `.slint` code generator (`studio-desktop` build) |
| `lucide-slint` | `1.91.0` | `(MIT OR Apache-2.0) AND ISC` | https://github.com/cnlancehu/lucide-slint | Build-time Lucide vector icon injection (`studio-desktop` build) |
| `cpal` | `0.16.0` | `Apache-2.0` | https://github.com/rustaudio/cpal | Cross-platform Stage 1 local WAV / `SmartLoop` audio output (`studio-desktop`) |
| `serde` | `1.0.229` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde | Serialization framework (`studio-core`, `studio-mcp`) |
| `serde_json` | `1.0.154` | `MIT OR Apache-2.0` | https://github.com/serde-rs/json | JSON serialization & JSON-RPC 2.0 framing (`studio-core`, `studio-mcp`) |
| `proptest` | `1.12.0` | `MIT OR Apache-2.0` | https://github.com/proptest-rs/proptest | Property-based testing (`dev-dependencies` in `studio-core`, `studio-mcp`) |
| `winresource` | `0.1.34` | `MIT` | https://github.com/BenjaminRi/winresource | Windows executable icon & version resource embedding (`studio-desktop` build) |
| `windows` | `0.62.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | Windows native COM file/folder dialogs (`studio-desktop`, Windows only) |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | Win32 Open dialog & DWM dark title bar APIs (`studio-desktop`, Windows only) |
| `raw-window-handle` | `0.6.2` | `MIT OR Apache-2.0 OR Zlib` | https://github.com/rust-windowing/raw-window-handle | Native window handle access for Win32 DWM chrome (`studio-desktop`, Windows only) |
