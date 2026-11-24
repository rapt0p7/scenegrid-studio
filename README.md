# SceneGrid Studio

**SceneGrid Studio** is a desktop authoring and export workstation for **SceneGrid Console**, built with **Rust** and **Slint**.

SceneGrid Studio is designed as an original, ergonomic audio authoring tool—in the spirit of dedicated game audio middleware—without copying proprietary interfaces or branding. It is **not** an audio playback engine: **SceneGrid Console** remains responsible for audio playback and runtime behavior, while SceneGrid Studio focuses on authoring configurations, managing WAV asset collections, and exporting artifacts for SceneGrid Console.

The application is designed from day one so that desktop UI actions and future **Model Context Protocol (MCP)** tools invoke the exact same `studio-core` application operations rather than duplicating business logic.

---

## Current Scope (Foundation Only)

This repository currently contains only the **initial architectural foundation**:

- A minimal 3-crate Cargo workspace (`studio-core`, `studio-mcp`, and `scenegrid-studio`).
- A UI-independent application core (`crates/studio-core`) exposing shared operations and status DTOs.
- An explicit SceneGrid compatibility boundary (`crates/studio-core/src/scenegrid.rs`) marked `Unverified (not implemented)`.
- A transport-free MCP adapter boundary (`crates/studio-mcp`) demonstrating compile-time delegation to `studio-core`.
- A minimal Slint desktop shell (`crates/studio-desktop`) that launches a placeholder window wired to `StudioCore`.
- Headless unit smoke tests in `studio-core` and `studio-mcp`.

### Intentionally Not Implemented Yet

The following capabilities are **intentionally deferred** beyond this initial foundation:

- Authoring forms, node graphs, or project editors
- Project persistence, workspaces, or file formats
- WAV asset import, inspection, or processing pipelines
- Static validation rules or graph diagnostics
- SceneGrid Console configuration schemas or exporters
- Audio playback or DSP preview
- An active MCP server, protocol transport, or tool registry

> **Compatibility Notice:** SceneGrid Studio does **not** claim compatibility with SceneGrid Console yet. Real SceneGrid configuration schemas and fixtures must be verified and tested in a dedicated follow-up task before implementing schemas or export formats.

---

## Workspace Structure

```text
scenegrid-studio/
├── .cargo/config.toml            # Windows MSVC stack configuration for Slint debug builds
├── Cargo.toml                    # Workspace manifest
├── docs/ARCHITECTURE.md          # Architectural boundaries and shared UI/MCP core invariant
└── crates/
    ├── studio-core/              # Pure Rust core (no Slint, no MCP transport)
    ├── studio-mcp/               # Future MCP adapter crate (depends only on studio-core)
    └── studio-desktop/           # Slint desktop shell (binary: scenegrid-studio)
```

For detailed boundary rules and design rationale, see [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md).

---

## Prerequisites & Commands

### Prerequisites

- Rust toolchain (`rustc` and `cargo`, edition `2024` / Rust 1.85+)
- Platform dependencies required by Slint on your OS (standard Windows MSVC toolchain on Windows)

### Build, Test, and Run

Run all workspace unit tests (headless, no UI window required):

```sh
cargo test
```

Build the workspace:

```sh
cargo build
```

Launch the placeholder desktop application:

```sh
cargo run
```

(Or explicitly: `cargo run -p scenegrid-studio`.)

---

## Commit Convention

All commits in this repository should follow the [Conventional Commits](https://www.conventionalcommits.org/) specification (for example: `feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`).
