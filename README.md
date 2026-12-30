<div align="center">

<img src="./crates/studio-desktop/ui/icons/app-icon.png" alt="SceneGrid Studio" width="72">

# SceneGrid Studio

Native desktop audio authoring workstation and stdio MCP server for **SceneGrid Console**, built with **Rust** and **Slint**.<br>
Shared pure-Rust `studio-core` powers both the GUI (`scenegrid-studio`) and AI/automation server (`studio-mcp`) for byte-identical projects and exports targeting **`0.4.0`** (`5792402d`).

[![CI](https://github.com/rapt0p7/scenegrid-studio/actions/workflows/ci.yml/badge.svg)](https://github.com/rapt0p7/scenegrid-studio/actions/workflows/ci.yml)
[![Release](https://github.com/rapt0p7/scenegrid-studio/actions/workflows/release.yml/badge.svg)](https://github.com/rapt0p7/scenegrid-studio/actions/workflows/release.yml)
[![GitHub Release](https://img.shields.io/github/v/release/rapt0p7/scenegrid-studio?style=flat-square)](https://github.com/rapt0p7/scenegrid-studio/releases)
![Rust 1.100.1+ | Edition 2024](https://img.shields.io/badge/Rust-1.100.1%2B%20%7C%20Edition%202024-orange?style=flat-square&logo=rust)
![Slint 1.19](https://img.shields.io/badge/Slint-1.19-blue?style=flat-square)
[![SceneGrid Console 0.4.0](https://img.shields.io/badge/SceneGrid_Console-0.4.0-purple?style=flat-square)](https://github.com/rapt0p7/scenegrid-console)

![MCP Tools 60](https://img.shields.io/badge/MCP_Tools-60-teal?style=flat-square)
![Preflight Codes 116](https://img.shields.io/badge/Preflight_Codes-116-informational?style=flat-square)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue?style=flat-square)](./LICENSE)

<br>

<img src="./docs/screenshots/mixer.png" alt="SceneGrid Studio — Visual Mixer Console" width="850">

</div>

---

## Why SceneGrid Studio?

SceneGrid Studio eliminates guesswork when authoring audio configs for SceneGrid Console by pairing visual DAW workflows and deterministic preflight validation with a shared pure-Rust engine exposed over both desktop UI and MCP.

| Capability | Hand-Editing JSON / TS Manifests | SceneGrid Studio |
| --- | --- | --- |
| **Static Validation** | Runtime errors discovered in-game or after builds | **116** typed preflight codes + Diagnostics Spotlight field jump before runtime |
| **Mixing & Modulation** | Raw gain floats, nested overrides, manual curve arrays | Visual Mixer Console, Live Snapshot Preview, and 1:1 HiDPI RTPC Curve Editor |
| **Interactive Music** | Editing 4-element sample tuples and state JSON by hand | SmartLoop Beat Grid & Region Timeline + Interactive Music FSM Node Graph |
| **Local Feedback** | Rebuild and launch the host app just to hear a loop | Stage 1 `cpal` WAV & equal-power quantized SmartLoop auditioning (`Space`) |
| **Refactoring Safety** | Error-prone search-and-replace across cross-references | Atomic Safe Rename across all domains + **62/62** Undo/Redo coverage |
| **AI & Automation** | Ad-hoc scripts mutating files with no schema guard | **60-tool** stdio MCP server sharing the exact same `studio-core` engine |
| **Export Determinism** | Manual staging, mismatched manifests, stray metadata | Combined JSON, Split JSON, ES/TS Barrel + `SceneGridRegistry` + `aliases.json` |

> **Ecosystem:** SceneGrid Studio authors, validates, and exports runtime packages for the browser audio engine in [`rapt0p7/scenegrid-console`](https://github.com/rapt0p7/scenegrid-console) (target contract: **`0.4.0`**, pinned commit `5792402dde290faf7961af23237f1aff69117c25`). Runtime audio mixing and playback in your game or app remain in SceneGrid Console.

---

## Visual Editors

<table width="100%">
  <tr>
    <td width="50%" align="center" valign="top">
      <img src="./docs/screenshots/adaptivemusic.png" alt="SceneGrid Studio — SmartLoop Beat Grid and Region Timeline" width="100%">
      <br>
      <sub><b>SmartLoop Region Timeline</b> — BPM/bar grid ruler, loop regions, <code>TRN</code> transition bridges, and quantized preview controls.</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <img src="./docs/screenshots/musicfsm.png" alt="SceneGrid Studio — Interactive Music FSM Node Graph" width="100%">
      <br>
      <sub><b>Interactive Music FSM Node Graph</b> — Layered state graph, quantized transition chips, global edges, pan/zoom/<code>Fit</code>, and <code>Graph | Cards</code> view.</sub>
    </td>
  </tr>
</table>

---

## Key Features (0.1.0)

- **All 9 Authoring Domains:** Buses (explicit `gain`, acyclic `sends`, 8-type biquad filters + reverb, sidechain), Sounds (all 6 kinds: `Leaf`, `Container`, `Layered`, `Switch`, `Scatterer` + `sync`, `SmartLoop` with 4-tuple regions & magnets), Banks, Snapshots (`gain`/`filter`/`sends`/RTPC overrides), Events (all **16** `EventAction` variants + conditions), `RTPC Params` (`rtpcManifest` + inline curves), `Music FSM`, Assets (WAV), and Project & Export.
- **Visual DAW Editors:** Visual **Mixer Console** (`Ctrl+M`) with **Live Snapshot Preview**, 1:1 HiDPI anti-aliased **RTPC Curve Editor** (`Preset` & `Point2D[]`), **SmartLoop** visual region timeline with beat grid & role-filtered pickers (`TRN`), and interactive **Music FSM Node Graph** with pan, zoom-to-cursor, and `Fit`.
- **Stage 1 Local Audio Auditioning:** `cpal`-backed local WAV & `SmartLoop` playback with equal-power quantized crossfading (`Space` shortcut), volume control, and clean stream teardown on exit.
- **Diagnostics Spotlight & Preflight:** Pure-Rust integer PCM WAV parser (8/16/24/32-bit PCM & `WAVE_FORMAT_EXTENSIBLE`), 32-bit float PCM MiB calculation, **116** typed `DiagnosticCode`s (including Console `0.4.0` quirk warnings & `MultiplicativeVetoesRule` parity), and clickable Spotlight field routing with auto-scroll.
- **Atomic Safe Rename & Undo/Redo:** Reference-preserving rename across all domains and bounded Undo/Redo covering all **62/62** `StudioCore` mutations, plus `Reload from Disk` (`Ctrl+R`) and unsaved-changes prompts.
- **Deterministic Multi-Mode Export:** Dry-run planning and atomic staging across **Combined JSON**, **Split JSON**, **ES / TypeScript Barrel**, opt-in 5-key `SceneGridRegistry` augmentation, and optional `@scene-grid/cli` hand-off (`aliases.json`). Studio metadata stays strictly inside `.studio.json`; legacy `0.3.0` projects load and export losslessly.
- **Active MCP Server (`studio-mcp`):** Pure-Rust stdio JSON-RPC 2.0 server (`MCP 2025-03-26` & `2024-11-05`) with **60** deterministic tools, `WorkspaceBoundary` path containment, and copyable **MCP Client Config** inside the desktop app with automatic sibling binary discovery.

---

## Quick Start

### Option A — Download a Prebuilt Release (`0.1.0`)

1. Download the archive for your platform and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/rapt0p7/scenegrid-studio/releases):
   - Windows (x64): `scenegrid-studio-v0.1.0-x86_64-pc-windows-msvc.zip`
   - Linux (x64): `scenegrid-studio-v0.1.0-x86_64-unknown-linux-gnu.tar.gz`
   - macOS (Apple Silicon): `scenegrid-studio-v0.1.0-aarch64-apple-darwin.tar.gz`
2. Verify the archive checksum against `SHA256SUMS.txt`:
   - **Windows (PowerShell):**
     ```powershell
     (Get-FileHash .\scenegrid-studio-v0.1.0-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash.ToLowerInvariant()
     Get-Content .\SHA256SUMS.txt
     ```
   - **Linux / macOS:**
     ```sh
     sha256sum -c --ignore-missing SHA256SUMS.txt
     # or on macOS: shasum -a 256 -c SHA256SUMS.txt
     ```
3. Extract the archive and **keep `scenegrid-studio` and `studio-mcp` side-by-side in the same folder**. The desktop app's **MCP Client Config** panel (`Ctrl+7`) automatically detects the sibling `studio-mcp` binary path.
4. Launch `scenegrid-studio` (or `scenegrid-studio.exe`). Each archive also includes `README.md`, `CHANGELOG.md`, `LICENSE`, and `THIRD-PARTY-LICENSES/Medeo-OFL.txt`.

### Option B — Build from Source

**Prerequisites:**
- **Rust >= `1.100.1`** (Edition `2024`, Cargo resolver `3`)
- **Linux system packages** (matching CI for Slint 1.19 + `cpal`):
  ```sh
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends \
    pkg-config libasound2-dev libfontconfig1-dev libx11-dev libx11-xcb-dev
  ```
- **Windows:** standard MSVC build tools (`.cargo/config.toml` configures stack size for Slint debug builds).
- **macOS:** standard Xcode Command Line Tools.
- **Optional (external compatibility checks):** Node.js 20+ and a read-only sibling checkout of `../scenegrid-console` pinned to `5792402dde290faf7961af23237f1aff69117c25`.

```sh
# Build optimized release binaries
cargo build --release --locked -p scenegrid-studio -p studio-mcp

# Or run directly during development
cargo run -p scenegrid-studio
cargo run -p studio-mcp --bin studio-mcp -- --workspace /path/to/audio-project

# Run checks
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
```

---

## Workspace Crates

| Crate / Tool | Path | Role |
| --- | --- | --- |
| **`studio-core`** | [`./crates/studio-core`](./crates/studio-core) | Pure-Rust domain model, WAV parser, **116**-code preflight validator, deterministic exporter, Safe Rename, and **62/62** Undo/Redo (zero UI, transport, or audio dependencies). |
| **`studio-mcp`** | [`./crates/studio-mcp`](./crates/studio-mcp) | Pure-Rust stdio JSON-RPC 2.0 MCP server (`studio-mcp` binary, **60** tools, `WorkspaceBoundary` path containment). |
| **`studio-desktop`** | [`./crates/studio-desktop`](./crates/studio-desktop) | Native Slint `1.19` dark DAW desktop app (`scenegrid-studio` binary), isolated Stage 1 `cpal` auditioning, and Windows native dialogs & branding. |
| **`compat-verify`** | [`./tools/compat-verify`](./tools/compat-verify) | External Draft-07 JSON Schema, `ConsistencyChecker`, and TypeScript verification harness targeting pinned `scenegrid-console 0.4.0`. |

---

## Keyboard Shortcuts

<details>
<summary>Keyboard Shortcuts (Windows / Linux / macOS)</summary>

On macOS, `Cmd` works interchangeably with `Ctrl`.

| Shortcut | Action |
| --- | --- |
| `Ctrl+1` | Mixer / Buses tab |
| `Ctrl+2` | Sounds tab (`Leaf`, `Container`, `Layered`, `Switch`, `Scatterer`, `SmartLoop`) |
| `Ctrl+3` | Banks tab |
| `Ctrl+4` | Snapshots tab |
| `Ctrl+5` | Events tab |
| `Ctrl+6` | Assets (WAV) tab |
| `Ctrl+7` | Project & Export tab (including MCP Client Config) |
| `Ctrl+8` | RTPC Params tab |
| `Ctrl+9` | Music FSM tab (`Graph` / `Cards`) |
| `Ctrl+M` | Toggle Visual Mixer Console / Bus Inspector |
| `Ctrl+R` | Reload active `.studio.json` from disk |
| `Ctrl+S` / `Ctrl+Shift+S` | Save / Save As |
| `Ctrl+Z` | Undo |
| `Ctrl+Y` / `Ctrl+Shift+Z` | Redo |
| `Space` | Toggle local WAV / `SmartLoop` auditioning |

</details>

---

## Scope & Known Limitations (0.1.0)

- **Post-`0.1.0` items:** Stage 2 Live Preview Bridge (`@scene-grid/engine`) and chunked `.ogg` streaming / FFmpeg codec ladders are intentionally out of scope for `0.1.0`.
- **Platform verification:** Interactive desktop GUI, native file/folder dialogs, and audible auditioning were verified manually on Windows. Linux and macOS automated builds and headless tests pass in CI, while interactive GUI, native-dialog, and audible verification on Linux and macOS remain manual/accepted limitations.

---

## Documentation

- [`CHANGELOG.md`](./CHANGELOG.md) — `0.1.0` release notes and known limitations
- [`docs/GETTING-STARTED.md`](./docs/GETTING-STARTED.md) — Installation, first project walkthrough, and export guide
- [`docs/MCP-SERVER.md`](./docs/MCP-SERVER.md) — `studio-mcp` setup, protocol framing, and 60-tool catalog
- [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md) — Crate boundaries, decomposed modules, and shared UI/MCP core invariant
- [`docs/SCENEGRID-COMPATIBILITY.md`](./docs/SCENEGRID-COMPATIBILITY.md) — Upstream SceneGrid Console `0.4.0` contract audit
- [`docs/COMPATIBILITY-VERIFICATION.md`](./docs/COMPATIBILITY-VERIFICATION.md) — External JSON Schema, `ConsistencyChecker`, and TypeScript verification
- [`docs/RELEASE-CHECKLIST-0.1.0.md`](./docs/RELEASE-CHECKLIST-0.1.0.md) — Release tagging and verification checklist
- [`ROADMAP.md`](./ROADMAP.md) — Project milestones and verification evidence
- [`CREDITS.md`](./CREDITS.md) — Bundled font, icon, and open-source crate attributions
- [`.github/CONTRIBUTING.md`](./.github/CONTRIBUTING.md) — Contributor guide, invariants, and commit conventions

---

## Support & Sponsorship

If SceneGrid Studio helps your game audio workflow, consider supporting development:

- [GitHub Sponsors](https://github.com/sponsors/rapt0p7)
- [Buy Me a Coffee](https://buymeacoffee.com/rapt0p7)
- [Patreon](https://patreon.com/rapt0p7)

---

## License

MIT © [Igor Zabrodin](https://github.com/rapt0p7) — see [`LICENSE`](./LICENSE).

Bundled **Medeo Sans** and **Medeo Mono** fonts are licensed under the **SIL Open Font License 1.1** ([`crates/studio-desktop/ui/fonts/OFL.txt`](./crates/studio-desktop/ui/fonts/OFL.txt); included as `THIRD-PARTY-LICENSES/Medeo-OFL.txt` in release archives). See [`CREDITS.md`](./CREDITS.md) for full third-party attributions.
