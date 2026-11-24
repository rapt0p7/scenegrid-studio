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
  │  (binary: scenegrid-     │        │   (future MCP adapter    │
  │   studio, Slint UI)      │        │    & tool bindings)      │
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
                 ┌───────────────────────────┐
                 │  studio-core::scenegrid   │
                 │  (compatibility & export  │
                 │   boundary — Unverified)  │
                 └───────────────────────────┘
```

### Layer Responsibilities

1. **`crates/studio-core`**
   - Pure Rust (`std` only) with zero UI or transport dependencies.
   - Owns application state, domain rules, and shared operations (`StudioCore`) plus shared DTOs (`operations`).
   - Can be compiled, tested, and exercised completely headlessly without launching Slint or any server.

2. **`crates/studio-core/src/scenegrid.rs`**
   - Explicit boundary isolating SceneGrid Console configuration concepts and export formats from internal authoring models.
   - Currently exposes only `CompatibilityStatus::Unverified` and a boundary description.
   - Reference material in `rapt0p7/scenegrid-console` (such as `packages/engine/src/Domain/Configuration`) provides high-level context only and is **not** assumed to be a stable export contract. Real schemas and fixtures must be verified before implementing compatibility.

3. **`crates/studio-mcp`**
   - Depends **only** on `studio-core`—never on `slint` or `studio-desktop`.
   - Provides `McpAdapter` as the compile-time seam for future MCP tool handlers.
   - Contains no networking, JSON-RPC server, or active MCP transport in this foundation phase.

4. **`crates/studio-desktop` (`scenegrid-studio` binary)**
   - Thin Slint 1.19 desktop shell (`ui/main.slint` + `src/main.rs`).
   - Reads state from `StudioCore` into Slint globals (`AppState`) and forwards user actions (`AppActions`) back to `StudioCore`.
   - Holds no domain logic of its own.

---

## Core Design Invariant: Shared Operations for UI and MCP

Every authoring action—whether triggered by a user clicking in the Slint UI or by an AI/automation client calling an MCP tool—must invoke the **same** `studio-core` operation.

- UI callbacks translate Slint events into `StudioCore` calls and project the returned data into Slint globals/models.
- Future MCP handlers will translate tool arguments into the exact same `StudioCore` calls and serialize the returned data as tool responses.
- Neither adapter may reimplement validation, state mutation, or export logic independently.

---

## Intentionally Deferred Scope

To keep the initial foundation clean and avoid premature abstractions, the following are deliberately omitted:

- Concrete SceneGrid configuration structs, parsers, or serializers
- Project file persistence, undo/redo stacks, or databases
- WAV decoding, resampling, or asset packagers
- Audio playback backends
- Active MCP server/transport crates
- Multi-panel authoring UI workflows
