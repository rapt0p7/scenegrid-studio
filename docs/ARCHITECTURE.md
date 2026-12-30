# Architecture Overview

## System Role Split

SceneGrid Studio and SceneGrid Console have strictly separated responsibilities:

- **SceneGrid Studio (`0.1.0`, this repository):** Native desktop authoring, preflight validation, WAV asset inspection & staging, deterministic runtime-package export, stdio MCP automation, and **Stage 1 local WAV / `SmartLoop` auditioning** (strictly isolated inside `studio-desktop`).
- **SceneGrid Console (`rapt0p7/scenegrid-console` `0.4.0`, pinned commit `5792402dde290faf7961af23237f1aff69117c25`):** Runtime audio middleware engine responsible for in-game/browser audio playback, voice pooling/culling, bus mixing, DSP effects, snapshots, RTPC evaluation, and music state execution.

---

## Crate & Dependency Boundaries

Cargo enforces dependency direction at compile time across three workspace crates, with external schema/consistency verification kept out-of-tree under `tools/compat-verify`:

```mermaid
flowchart TB
    subgraph Desktop["studio-desktop (scenegrid-studio binary)"]
        UI["ui/ — Slint 1.19 dark DAW shell<br/>9 domain tabs, Mixer Console, Spotlight, FSM Graph"]
        Bridge["ui_bridge/ — callbacks, sync, spotlight, dialogs"]
        Ctrl["controller/ — 16 domain modules + tests/"]
        Audio["audio/ — Stage 1 cpal 0.16<br/>RT-safe audition engine"]
        Win["window_chrome.rs & dialogs.rs<br/>native dialogs, DWM dark chrome"]
        UI --> Bridge
        Bridge --> Ctrl
        Ctrl --> Audio
        Bridge --> Win
    end

    subgraph MCP["studio-mcp (studio-mcp binary)"]
        Server["server.rs & protocol.rs<br/>stdio JSON-RPC 2.0 (2025-03-26 / 2024-11-05)"]
        Boundary["boundary.rs<br/>WorkspaceBoundary containment"]
        Schema["schema/ — 60 Draft-07 tools"]
        Dispatch["dispatcher/ — 8 domain dispatchers"]
        Server --> Boundary
        Server --> Schema
        Server --> Dispatch
    end

    subgraph Core["studio-core (pure Rust — zero UI / transport / audio deps)"]
        Facade["lib.rs & operations.rs<br/>StudioCore DTOs & errors"]
        CoreMods["core/ — domain ops, history (62/62),<br/>rename_ops/, views, helpers"]
        SGModel["scenegrid/{model,pcm,wav}.rs<br/>domain model & PCM WAV parser"]
        SGVal["scenegrid/validation/<br/>116 DiagnosticCodes, 10 EntityTypes"]
        SGExp["scenegrid/export/<br/>Combined, Split, TS Barrel, aliases.json"]
        Facade --> CoreMods
        CoreMods --> SGModel
        CoreMods --> SGVal
        CoreMods --> SGExp
    end

    subgraph Compat["External Verification (tools/compat-verify)"]
        Verify["verify.mjs — Ajv Draft-07,<br/>ConsistencyChecker & tsc --noEmit"]
        Console["Pinned scenegrid-console 0.4.0<br/>(5792402d, read-only)"]
        Verify --> Console
    end

    Ctrl --> Facade
    Dispatch --> Facade
    SGExp -. "exported runtime packages" .-> Verify
```

---

## Layer Responsibilities

### 1. `crates/studio-core` (`studio-core`)

- **Dependencies:** Pure Rust (`serde`, `serde_json`, Edition `2024`, MSRV `1.100.1`; dev-only `proptest`). Zero UI, transport, or audio dependencies.
- **Top-level facade:**
  - `src/lib.rs` — crate entry point and `pub use` re-exports.
  - `src/operations.rs` — UI/MCP-neutral DTOs, input structs, and `OperationError` types.
- **Application core (`src/core/`):**
  - `mod.rs`, `history.rs`, `project_ops.rs`, `mixer_ops.rs`, `sound_ops.rs`, `banks_snapshots.rs`, `rtpc_ops.rs`, `music_ops.rs`, `event_ops.rs`, `views.rs`, `helpers.rs`.
  - `rename_ops/` (`mod.rs`, `bus_sound.rs`, `bank_snapshot_event.rs`, `rtpc.rs`, `music.rs`) — atomic reference-preserving Safe Rename across all entity domains inside a single Undo/Redo transaction.
  - Bounded Undo/Redo history covering **62/62** `mutate_project` operations plus dirty-revision tracking.
- **SceneGrid boundary (`src/scenegrid/`):**
  - `mod.rs`, `model.rs` — canonical domain model targeting Console `0.4.0` (`5792402dde290faf7961af23237f1aff69117c25`) while loading, validating, and exporting legacy `0.3.0` `.studio.json` files losslessly.
  - `pcm.rs`, `wav.rs` — pure-Rust RIFF/WAVE integer PCM parser (8/16/24/32-bit PCM & `WAVE_FORMAT_EXTENSIBLE` integer PCM), single-dot stem rules, and decoded 32-bit float PCM MiB calculation.
  - `validation/` (14 files: `mod.rs`, `diagnostics.rs`, `project_assets.rs`, `buses.rs`, `sounds.rs`, `composites.rs`, `smart_loop.rs`, `cycles.rs`, `banks.rs`, `snapshots.rs`, `rtpc.rs`, `events.rs`, `music_fsm.rs`, `helpers.rs`) — **116** typed `DiagnosticCode` variants across **10** `EntityType`s (`Project`, `Bus`, `Sound`, `Bank`, `Snapshot`, `Event`, `Asset`, `Alias`, `RtpcParam`, `MusicState`), including Console `0.4.0` quirk warnings, `MultiplicativeVetoesRule` parity, and cross-kind composite cycle detection.
  - `export/` (9 files: `mod.rs`, `dtos.rs`, `planner.rs`, `wav_inspect.rs`, `package.rs`, `combined.rs`, `split.rs`, `ts_barrel.rs`, `normalize.rs`) — dry-run planning and transactional temp-dir staging across **Combined JSON**, **Split JSON**, **ES / TypeScript Barrel**, opt-in 5-key `SceneGridRegistry` module augmentation, and optional `aliases.json`.
- Can be compiled, tested, and exercised completely headlessly without launching Slint, audio backends, or any server.

### 2. `crates/studio-mcp` (`studio-mcp` library & binary)

- **Dependencies:** **Only** `studio-core`, `serde`, and `serde_json` (dev-only `proptest`). Never depends on `slint`, `cpal`, or `studio-desktop`.
- **Layout:**
  - `src/lib.rs`, `src/main.rs`, `src/error.rs` — `McpAdapter`, CLI `--workspace <DIR>` entry point, and structured error mapping.
  - `src/boundary.rs` — strict `WorkspaceBoundary` path containment guarding every project, WAV, and export operation against path escape.
  - `src/protocol.rs`, `src/server.rs` — newline-delimited stdio JSON-RPC 2.0 framing (`MCP 2025-03-26` & `2024-11-05`), `initialize`, notifications, `ping`, `tools/list`, `tools/call`, and clean EOF shutdown.
  - `src/schema/` (`mod.rs`, `common.rs`, `project_export.rs`, `mixer.rs`, `sounds.rs`, `events.rs`, `rtpc.rs`, `music.rs`) — deterministic Draft-07 JSON Schema catalog covering all **60** tools.
  - `src/dispatcher/` (`mod.rs`, `args.rs`, `project.rs`, `mixer.rs`, `sounds.rs`, `events.rs`, `rtpc.rs`, `music.rs`, `export.rs`) — argument validation and direct delegation to `StudioCore`.
- Produces byte-identical `.studio.json` files and exports relative to direct `StudioCore` / desktop invocations. See [`MCP-SERVER.md`](./MCP-SERVER.md) for usage and client setup.

### 3. `crates/studio-desktop` (`scenegrid-studio` binary)

- **Dependencies:** Slint `1.19` (`slint`, build-time `slint-build` + `lucide-slint`), `cpal 0.16`, and `studio-core`; Windows-only `raw-window-handle`, `windows`, `windows-sys`, and build-time `winresource`.
- **Rust modules (`src/`):**
  - `main.rs`, `build.rs` — thin entry point and Slint/icon/resource build wiring.
  - `controller/` (16 domain modules: `mod.rs`, `audition.rs`, `banks_snapshots.rs`, `buses.rs`, `diagnostics.rs`, `events.rs`, `forms.rs`, `helpers.rs`, `history_rename.rs`, `mixer.rs`, `music_fsm.rs`, `project.rs`, `rtpc.rs`, `smart_loop.rs`, `sounds.rs`, `views.rs`, plus `tests/`) — application facade translating UI requests into `StudioCore` operations and projecting view state.
  - `ui_bridge/` (`mod.rs`, `dialog_flows.rs`, `callbacks/` [`mod`, `events_audition`, `mixer_sounds`, `project`, `rtpc_music`], `sync/` [`mod`, `lists`, `mixer_sounds`, `music_events`, `pull_forms`, `rtpc_audition`, `spotlight`]) — Slint callback wiring, state synchronization, focus recovery, and **Diagnostics Spotlight** routing (`42` `SpotlightZone` sections across 9 tabs).
  - `audio/` (`mod.rs`, `backend.rs`, `cursor.rs`, `decoder.rs`, `grid.rs`, `tests.rs`) — isolated Stage 1 `cpal 0.16` WAV & equal-power quantized `SmartLoop` auditioning engine. Real-time callback invariants enforce `!core::mem::needs_drop` and `Copy` RT snapshot types, lock-free telemetry, and explicit WASAPI stream pause/drop teardown before TLS destruction on window close.
  - `canvas.rs`, `fsm_graph.rs` — 1:1 HiDPI linear-light anti-aliased SDF renderer (shared by the RTPC Curve Editor and Music FSM Node Graph) and deterministic layered DAG layout engine.
  - `dialogs.rs`, `window_chrome.rs` — Windows native Open/Save/Folder dialogs (`windows` / `windows-sys`), cross-platform folder choosers (macOS `osascript`, Linux `zenity`/`kdialog`), and Win32 DWM dark title bar chrome.
- **Slint UI (`ui/`):**
  - Core shell & styling: `main.slint`, `types.slint`, `theme.slint`, `icons.slint`, `components.slint`, `explorer.slint`, `diagnostics_dock.slint`, `transport_bar.slint`.
  - Modular domain editors: `mixer_view.slint`, `bus_editor.slint`, `sound_editor.slint`, `bank_editor.slint`, `snapshot_editor.slint`, `event_editor.slint`, `asset_editor.slint`, `project_editor.slint`, `rtpc_editor.slint`, `rtpc_tab_editor.slint`, `smart_loop_editor.slint`, `music_fsm_editor.slint`, `fsm_graph_view.slint`.
  - Bundled assets: `fonts/` (Medeo Sans & Medeo Mono, SIL OFL 1.1) and `icons/` (`app-icon.svg`, `app-icon.png`, `app-icon.ico`).
- Holds no domain validation rules, WAV-package staging logic, or export serializers of its own.

---

## Core Design Invariant: Shared Operations for UI and MCP

Every authoring action—whether triggered by a user clicking in the Slint UI or by an AI/automation client calling an MCP tool—invokes the **exact same** `studio-core` operation:

- UI callbacks (`ui_bridge/` → `controller/`) translate Slint events into `StudioCore` calls and project returned state into Slint globals/models.
- MCP handlers (`studio-mcp/src/dispatcher/` → `McpStdioServer`) translate JSON-RPC arguments into the same `StudioCore` calls and serialize results as MCP tool responses.
- Neither adapter may reimplement validation, state mutation, Safe Rename, Undo/Redo, or export logic independently.

## Strict Boundary Rules

1. **Zero UI, audio, or Windows-chrome dependencies in `studio-core` and `studio-mcp`:** Both crates remain strictly pure Rust and compile headlessly on all targets.
2. **Strict Studio-metadata separation:** Authoring-only fields (`studio_format_version`, `target_console_version`, `target_console_commit`, local paths, `smart_loop.transition_regions` / `is_transition`) persist exclusively in `.studio.json` and are never emitted into SceneGrid runtime payloads (`scenegrid.config.json`, split JSON files, `.ts` exports, manifests, `audio-sizes.json`, or `aliases.json`).
3. **Lockstep MCP parity:** Changes to `studio-core` operations, schemas, or diagnostics stay synchronized with `studio-mcp` (`schema/` + `dispatcher/`) so the 60-tool catalog never drifts from the desktop core.
4. **Decoupled upstream verification:** External Draft-07 JSON Schema, `ConsistencyChecker`, and `tsc --noEmit` validation stay in [`tools/compat-verify/verify.mjs`](../tools/compat-verify/verify.mjs) against pinned `scenegrid-console 0.4.0` (`5792402dde290faf7961af23237f1aff69117c25`). See [`SCENEGRID-COMPATIBILITY.md`](./SCENEGRID-COMPATIBILITY.md) and [`COMPATIBILITY-VERIFICATION.md`](./COMPATIBILITY-VERIFICATION.md).

---

## Post-`0.1.0` Scope & Accepted Platform Limitations

Tracked in [`ROADMAP.md`](../ROADMAP.md):

- **Stage 2 Live Preview Bridge:** Live connection to `@scene-grid/engine` for full runtime DSP/graph auditioning.
- **Chunked `.ogg` streaming & FFmpeg codec ladders:** `IStreamManifest` generation and transcoding remain owned by `@scene-grid/cli` / future post-`0.1.0` work.
- **Non-Windows native file Open/Save dialogs:** Folder pickers work cross-platform; Open/Save file dialogs are currently native on Windows only.
- **Manual Linux/macOS interactive verification:** Automated builds and headless tests pass in CI, while interactive GUI, native-dialog, and audible auditioning verification on Linux and macOS remain manual/accepted limitations.
