# SceneGrid Studio

**SceneGrid Studio** is a desktop authoring and export workstation for **SceneGrid Console**, built with **Rust** and **Slint**.

SceneGrid Studio is designed as an original, ergonomic audio authoring tool—in the spirit of dedicated game audio middleware—without copying proprietary interfaces or branding. It is **not** an audio playback engine: **SceneGrid Console** remains responsible for audio playback and runtime behavior, while SceneGrid Studio focuses on authoring configurations, managing WAV asset collections, and exporting artifacts for SceneGrid Console.

The application is designed from day one so that desktop UI actions and **Model Context Protocol (MCP)** tools (`studio-mcp`) invoke the exact same `studio-core` application operations rather than duplicating business logic.

---

## Current Status — Milestone 1 MVP

SceneGrid Studio implements the **Milestone 1 SceneGrid Compatibility Core**, **Transactional WAV Package Exporter**, and **Slint Desktop Authoring Shell**:

- **Project lifecycle & protection:** Create, Open, Save, and Save As `.studio.json` files, with unsaved-changes prompts (**Save / Discard / Cancel**) before **New**, **Open**, or closing the window.
- **Milestone 1 authoring:** **Buses** (explicit numeric `gain`, acyclic sends, `Remove Send`), **Leaf Sounds** (`asset_stem` without `src`, single-bank assignment), **Banks**, **Snapshots**, **Events** (`play` / `stop`), and **WAV Asset References** (portable paths relative to `.studio.json`).
- **On-disk WAV pipeline & preflight:** 8/16/24/32-bit uncompressed integer PCM (plus `WAVE_FORMAT_EXTENSIBLE` integer PCM), SceneGrid 32-bit float PCM MiB calculation, single-dot stem validation, and structured diagnostics (`asset_source_missing`, `unsupported_wav_format`, etc.).
- **Dry-run & atomic export:** **Plan Export** preview (writes zero files) and transactional **Export Package** across **Combined JSON**, **Split JSON**, and **ES / TypeScript Barrel** modes plus optional `@scene-grid/cli` hand-off (`aliases.json`).
- **Clean runtime contract separation:** Studio metadata (`studio_format_version`, `target_console_version`, `target_console_commit`, local paths) is persisted strictly in `.studio.json` and excluded from SceneGrid runtime payloads.
- Verified externally against pinned `rapt0p7/scenegrid-console` commit `5792402dde290faf7961af23237f1aff69117c25` (`@scene-grid/engine@0.4.0`).

### Intentionally Deferred Beyond Milestone 1

- Container sounds (layered, smart-loop, switch, scatterer)
- RTPC parameters and curves
- Music FSM and quantization transitions
- Chunked `.ogg` streaming and FFmpeg codec ladders
- Audio playback / DSP preview

---

## Workspace Structure

```text
scenegrid-studio/
├── .cargo/config.toml                    # Windows MSVC stack configuration for Slint debug builds
├── Cargo.toml                            # Workspace manifest
├── docs/
│   ├── ARCHITECTURE.md                   # Architectural boundaries and shared UI/MCP core invariant
│   ├── GETTING-STARTED.md                # Step-by-step authoring, export, and verification walkthrough
│   ├── MCP-SERVER.md                     # studio-mcp stdio JSON-RPC 2.0 server usage & client setup
│   ├── SCENEGRID-COMPATIBILITY.md        # Verified SceneGrid Console compatibility contract
│   └── COMPATIBILITY-VERIFICATION.md     # External JSON schema, ConsistencyChecker, and TypeScript checks
├── tools/
│   └── compat-verify/                    # External Node.js compatibility harness (verify.mjs)
└── crates/
    ├── studio-core/                      # Pure Rust core (no Slint, no MCP transport)
    ├── studio-mcp/                       # Stdio JSON-RPC 2.0 MCP server (binary: studio-mcp, depends only on studio-core)
    └── studio-desktop/                   # Slint desktop shell (binary: scenegrid-studio)
```

For quick setup and authoring instructions, start with [docs/GETTING-STARTED.md](./docs/GETTING-STARTED.md). See [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) for crate boundary rules.

---

## Prerequisites & Commands

### Prerequisites

- Rust toolchain (`rustc` and `cargo`, Rust 1.100.1+, edition `2024`)
- Platform dependencies required by Slint 1.19 on your OS (standard Windows MSVC toolchain on Windows)
- Optional (for external compatibility verification): Node.js 20+ and sibling `../scenegrid-console` pinned to `5792402dde290faf7961af23237f1aff69117c25`

### Build, Test, and Run

Run all workspace unit and integration tests (headless, no UI window required):

```sh
cargo test --workspace
```

Lint and build the workspace:

```sh
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
```

Launch the desktop application:

```sh
cargo run -p scenegrid-studio
```

Run the stdio JSON-RPC 2.0 MCP server (pure Rust, no Slint dependency):

```sh
cargo run -p studio-mcp --bin studio-mcp -- --workspace /path/to/audio-project
```

See [docs/MCP-SERVER.md](./docs/MCP-SERVER.md) for MCP client configuration, protocol details, and the 35-tool catalog.

---

## Commit Convention

All commits in this repository should follow the [Conventional Commits](https://www.conventionalcommits.org/) specification (for example: `feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`).
