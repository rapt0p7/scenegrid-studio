# Architecture Overview

## System Role Split

SceneGrid Studio and SceneGrid Console have strictly separated responsibilities:

- **SceneGrid Studio (this repository):** Desktop authoring, project validation, WAV asset preparation, and export tooling. It is **not** an audio engine or runtime mixer.
- **SceneGrid Console (`rapt0p7/scenegrid-console`):** Runtime audio middleware engine responsible for audio playback, voice pooling/culling, bus mixing, snapshots, RTPC evaluation, and music state execution.

---

## Crate & Dependency Boundaries

Cargo enforces dependency direction at compile time across three workspace crates:

```text
  ┌──────────────────────────┐        ┌──────────────────────────┐
  │     studio-desktop       │        │        studio-mcp        │
  │  (binary: scenegrid-     │        │  (binary: studio-mcp,    │
  │   studio, Slint UI)      │        │   stdio JSON-RPC 2.0)    │
  └────────────┬─────────────┘        └────────────┬─────────────┘
               │                                   │
               └───────────────┬───────────────────┘
                               ▼
                 ┌───────────────────────────┐
                 │        studio-core        │
                 │  (pure Rust domain &      │
                 │   application operations) │
                 └─────────────┬─────────────┘
                               │
                               ▼
                 ┌───────────────────────────────────┐
                 │  studio-core::scenegrid           │
                 │  (Milestone 1 model, WAV          │
                 │   parser, preflight &             │
                 │   exporters — LocalPreflightOnly) │
                 └───────────────────────────────────┘
```

### Layer Responsibilities

1. **`crates/studio-core` (`studio-core`)**
   - Pure Rust (`serde`, `serde_json`, Edition `2024`, MSRV `1.100.1`) with zero UI or transport dependencies.
   - Owns `StudioCore` (`src/lib.rs`), shared DTOs/errors (`src/operations.rs`), `.studio.json` persistence with strict Studio-metadata separation, snapshot bus-override removal (`remove_snapshot_bus_gain`), and multi-action event data-loss protection (`UnsupportedMultiActionEventEdit`).
   - Can be compiled, tested, and exercised completely headlessly without launching Slint or any server.

2. **`crates/studio-core/src/scenegrid/` (`mod.rs`, `model.rs`, `pcm.rs`, `wav.rs`, `validation.rs`, `export.rs`)**
   - Explicit boundary isolating SceneGrid Console configuration concepts and export formats from internal authoring models.
   - Exposes `CompatibilityStatus::LocalPreflightOnly` targeting pinned `rapt0p7/scenegrid-console` commit `5792402dde290faf7961af23237f1aff69117c25` (`@scene-grid/engine@0.4.0`).
   - Implements the Milestone 1 preflight validator (41 typed `DiagnosticCode` variants across 8 `EntityType`s), pure-Rust 8/16/24/32-bit integer PCM & `WAVE_FORMAT_EXTENSIBLE` integer PCM WAV parser, decoded 32-bit float PCM MiB calculator, dry-run planner, and atomic package exporter (Combined JSON, Split JSON, and ES/TypeScript Barrel + optional `aliases.json`).
   - External Draft-07 JSON Schema and `ConsistencyChecker` verification remain decoupled in `tools/compat-verify/verify.mjs`.

3. **`crates/studio-mcp` (`studio-mcp` library & binary)**
   - Depends **only** on `studio-core`, `serde`, and `serde_json`—never on `slint` or `scenegrid-studio`.
   - Provides full M1–M3, M5.1, M6.1a (`Container` & `Layered`), M6.2a (`Switch` & `Scatterer`), M7.1a (global `rtpcManifest`, `set_rtpc`, action `condition`, and `rename_rtpc`), M7.2 (inline `rtpc` bindings & curves on Buses, Snapshots, and Sounds), M8.1a (`SmartLoop`, `QuantizeType`, `Scatterer.sync`, `sequencer.ppqn`, and `rename_smart_loop_region`), and M8.2a (`musicFSM`, 4 music event actions `start_loop` / `stop_loop` / `music_transition` / `play_stinger`, Studio-only `SmartLoop` `is_transition` role metadata, and `rename_music_state`) `StudioCore` parity through `McpAdapter` (`src/lib.rs`), a strict `WorkspaceBoundary` (`src/boundary.rs`), a deterministic Draft-07 tool schema catalog (`list_tools()` in `src/schema.rs` covering 60 tools), `McpToolDispatcher::call_tool()` (`src/dispatcher.rs`), JSON-RPC 2.0 protocol framing (`src/protocol.rs`), and the active stdio server loop (`McpStdioServer` in `src/server.rs`, `studio-mcp` binary in `src/main.rs`).
   - `McpAdapter::transport_status()` and `McpToolDispatcher::transport_status()` report `"Active (stdio JSON-RPC 2.0 MCP server)"`. See [`docs/MCP-SERVER.md`](./MCP-SERVER.md) for usage, protocol framing, and client configuration.

4. **`crates/studio-desktop` (`scenegrid-studio` binary)**
   - Thin Slint `1.19` desktop shell (`build.rs`, `slint-project.json`, `ui/main.slint`, `ui/types.slint`, `src/main.rs`, `src/controller.rs`, `src/dialogs.rs`).
   - Reads state from `StudioCore` via `DesktopController` into Slint globals (`AppState`) and forwards user actions (`AppActions`) back to `StudioCore`.
   - Provides 7 authoring/export tabs (Buses, Sounds, Banks, Snapshots, Events, Assets, Export), unsaved-changes Save/Discard/Cancel prompts, snapshot bus-override removal, ordered multi-action event authoring, live diagnostics/export previews, Windows native Open file dialogs (`windows-sys`), Windows Save As file dialog (`IFileSaveDialog`), and cross-platform `export_output_dir` and `source_wav_dir` folder choosers (Windows `IFileOpenDialog`, macOS `osascript`, Linux `zenity`/`kdialog`); non-Windows file Open/Save dialogs remain deferred.
   - Holds no domain rules, WAV parsing, or export filesystem logic of its own.

---

## Core Design Invariant: Shared Operations for UI and MCP

Every authoring action—whether triggered by a user clicking in the Slint UI or by an AI/automation client calling an MCP tool—must invoke the **same** `studio-core` operation.

- UI callbacks translate Slint events into `StudioCore` calls and project the returned data into Slint globals/models.
- MCP handlers (`McpToolDispatcher` / `McpStdioServer`) translate tool arguments into the exact same `StudioCore` calls and serialize the returned data as MCP tool responses.
- Neither adapter may reimplement validation, state mutation, or export logic independently.

---

## Intentionally Deferred Scope

The following capabilities remain outside the current Milestone 1 implementation (with targeted hardening tracked in [`ROADMAP.md`](../ROADMAP.md)):

- Full multi-action event authoring (appending, editing individual items, or reordering; current UI protects multi-action events by rejecting single-action overwrites)
- Bus filters/reverb/sidechain, composite sounds (Container, Layered, SmartLoop, Switch, Scatterer), leaf ducking/tail/spatial, RTPC parameters/curves, Music FSM, and expanded event action types
- Chunked `.ogg` streaming (`IStreamManifest`) and FFmpeg codec ladders
- Audio playback backends / live DSP preview (owned by SceneGrid Console)
- Non-Windows (Linux/macOS) file Open/Save dialogs
