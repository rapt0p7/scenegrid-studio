# SceneGrid Studio

**SceneGrid Studio** (`0.1.0`) is a native desktop audio authoring workstation and MCP server for **SceneGrid Console**, built with **Rust** and **Slint**.

SceneGrid Studio authors configurations, inspects and stages PCM WAV assets, runs local WAV/`SmartLoop` auditioning, validates compatibility, and exports deterministic runtime packages for **SceneGrid Console** (target contract: **`rapt0p7/scenegrid-console` `0.4.0`**, pinned commit `5792402dde290faf7961af23237f1aff69117c25`). Runtime audio mixing and playback in your game or app remain in SceneGrid Console.

Both the desktop app (`scenegrid-studio`) and the stdio **Model Context Protocol** server (`studio-mcp`) share the exact same pure-Rust `studio-core` operations, guaranteeing byte-identical `.studio.json` projects and exports.

---

## Key Features (`0.1.0`)

- **All 9 Authoring Domains:** Buses (explicit `gain`, acyclic `sends`, 8-type biquad filters + reverb, sidechain), Sounds (all 6 kinds: `Leaf`, `Container`, `Layered`, `Switch`, `Scatterer` + `sync`, `SmartLoop` with 4-tuple regions & magnets), Banks, Snapshots (`gain`/`filter`/`sends`/RTPC overrides), Events (all **16** `EventAction` variants + conditions), `RTPC Params` (`rtpcManifest` + inline curves), `Music FSM`, Assets (WAV), and Project & Export.
- **Visual DAW Editors:** Visual **Mixer Console** (`Ctrl+M`) with **Live Snapshot Preview**, 1:1 HiDPI anti-aliased **RTPC Curve Editor** (`Preset` & `Point2D[]`), **SmartLoop** visual region timeline with beat grid & role-filtered pickers (`TRN`), and interactive **Music FSM Node Graph** with pan, zoom-to-cursor, and `Fit`.
- **Stage 1 Local Audio Auditioning:** `cpal`-backed local WAV & `SmartLoop` playback with equal-power quantized crossfading (`Space` shortcut), volume control, and clean exit teardown.
- **Diagnostics Spotlight & Preflight:** Pure-Rust integer PCM WAV parser (8/16/24/32-bit PCM & `WAVE_FORMAT_EXTENSIBLE`), 32-bit float PCM MiB calculation, **116** typed `DiagnosticCode`s (including Console `0.4.0` quirk warnings & `MultiplicativeVetoesRule` parity), and clickable Spotlight field routing with auto-scroll.
- **Atomic Safe Rename & Undo/Redo:** Reference-preserving rename across all domains and bounded Undo/Redo covering all `62/62` `StudioCore` mutations, plus `Reload from Disk` (`Ctrl+R`) and unsaved-changes prompts.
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

## Keyboard Shortcuts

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
| `Ctrl+9` | Music FSM tab (Graph / Cards) |
| `Ctrl+M` | Toggle Visual Mixer Console / Bus Inspector |
| `Ctrl+R` | Reload active `.studio.json` from disk |
| `Ctrl+S` / `Ctrl+Shift+S` | Save / Save As |
| `Ctrl+Z` | Undo |
| `Ctrl+Y` / `Ctrl+Shift+Z` | Redo |
| `Space` | Toggle local WAV / `SmartLoop` auditioning |

---

## Scope & Known Limitations (`0.1.0`)

- **Post-`0.1.0` items:** Stage 2 Live Preview Bridge (`@scene-grid/engine`) and chunked `.ogg` streaming / FFmpeg codec ladders are intentionally out of scope for `0.1.0`.
- **Platform verification:** Interactive desktop GUI, native file/folder dialogs, and audible auditioning were verified manually on Windows. Linux and macOS automated builds and headless tests pass in CI, while interactive GUI, native-dialog, and audible verification on Linux and macOS remain manual/accepted limitations.

---

## Workspace Structure

```text
scenegrid-studio/
├── .cargo/config.toml                    # Windows MSVC stack flag for Slint debug builds
├── .github/workflows/                    # CI and 3-platform release workflows (mutation testing disabled)
├── Cargo.toml                            # Workspace manifest (v0.1.0, edition 2024, MSRV 1.100.1)
├── CHANGELOG.md                          # Release history (Keep a Changelog)
├── LICENSE                               # MIT License
├── crates/
│   ├── studio-core/                      # Pure Rust domain model, WAV parser, validator & exporter
│   ├── studio-mcp/                       # Pure Rust stdio JSON-RPC 2.0 MCP server (60 tools)
│   └── studio-desktop/                   # Slint 1.19 desktop shell + local cpal auditioning
├── docs/                                 # Guides, architecture, compatibility & release docs
└── tools/compat-verify/                  # External SceneGrid Console compatibility harness
```

## Documentation

- [CHANGELOG.md](./CHANGELOG.md) — `0.1.0` release notes and known limitations
- [docs/GETTING-STARTED.md](./docs/GETTING-STARTED.md) — Installation, first project walkthrough, and export guide
- [docs/MCP-SERVER.md](./docs/MCP-SERVER.md) — `studio-mcp` setup, protocol framing, and 60-tool catalog
- [docs/SCENEGRID-COMPATIBILITY.md](./docs/SCENEGRID-COMPATIBILITY.md) — Upstream SceneGrid Console `0.4.0` contract audit
- [docs/COMPATIBILITY-VERIFICATION.md](./docs/COMPATIBILITY-VERIFICATION.md) — External JSON Schema, `ConsistencyChecker`, and TypeScript verification
- [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) — Crate boundaries and shared UI/MCP core invariant
- [docs/RELEASE-CHECKLIST-0.1.0.md](./docs/RELEASE-CHECKLIST-0.1.0.md) — Release tagging and verification checklist
- [ROADMAP.md](./ROADMAP.md) — Project milestones and verification evidence

---

## License

SceneGrid Studio is licensed under the [MIT License](./LICENSE).
Bundled **Medeo Sans** and **Medeo Mono** fonts are licensed under the **SIL Open Font License 1.1** ([`crates/studio-desktop/ui/fonts/OFL.txt`](./crates/studio-desktop/ui/fonts/OFL.txt); included as `THIRD-PARTY-LICENSES/Medeo-OFL.txt` in release archives).

## Commit Convention

Commits follow the [Conventional Commits](https://www.conventionalcommits.org/) specification (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`).
