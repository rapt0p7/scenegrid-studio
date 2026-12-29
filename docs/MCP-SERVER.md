# SceneGrid Studio MCP Server (`studio-mcp`)

`studio-mcp` is SceneGrid Studio's pure-Rust **Model Context Protocol (MCP)** stdio JSON-RPC 2.0 server. It exposes all Milestone 1–3, Milestone 5.1, Milestone 6.1a (`Container` & `Layered`), Milestone 6.2a (`Switch` & `Scatterer`), Milestone 7.1a (global `rtpcManifest`, `set_rtpc`, action `condition`, and `rename_rtpc`), Milestone 7.2 (inline `rtpc` bindings & curves on Buses, Snapshots, and Sounds), Milestone 8.1a (`SmartLoop`, `QuantizeType`, `Scatterer.sync`, `sequencer.ppqn`, and `rename_smart_loop_region`), and Milestone 8.2a (`musicFSM`, all 4 music event actions `start_loop` / `stop_loop` / `music_transition` / `play_stinger`, Studio-only `SmartLoop` `is_transition` role metadata, and `rename_music_state`) `StudioCore` authoring, safe rename / reference refactoring, undo/redo history, preflight validation, and transactional WAV package export operations to AI agents and automation clients without launching Slint or linking `studio-desktop`.

---

## Building and Running

### Prebuilt Release Archives (`0.1.0`)

Every `0.1.0` GitHub Release archive ships `scenegrid-studio` and `studio-mcp` **side-by-side** in the same directory. Keep them together after extracting so SceneGrid Studio's **MCP Client Config** panel (`Ctrl+7`) automatically detects the sibling `studio-mcp` (`studio-mcp.exe` on Windows) binary path out of the box with no extra setup.

### Building from Source

Build only the `studio-mcp` binary (pure Rust; no Slint or GUI system libraries required):

```sh
cargo build -p studio-mcp --bin studio-mcp
# or optimized release build:
cargo build -p studio-mcp --bin studio-mcp --release
```

Run the server scoped to a project workspace directory:

```sh
studio-mcp --workspace /path/to/audio-project
# or via Cargo during development:
cargo run -p studio-mcp --bin studio-mcp -- --workspace /path/to/audio-project
```

### CLI Options & Exit Codes

```text
USAGE:
    studio-mcp [OPTIONS]

OPTIONS:
    --workspace <DIR>    Workspace root directory for project/WAV/export paths
                         (defaults to current working directory)
    -h, --help           Print help information
    -V, --version        Print version information
```

- `--workspace=<DIR>` is also accepted.
- Exit code `0`: clean shutdown when `stdin` reaches EOF, or after `--help` / `--version`.
- Non-zero exit code: unknown CLI flags, missing/empty `--workspace` value, non-existent or non-directory `--workspace` root, or unrecoverable stdio I/O errors. Errors are printed to `stderr` (`error: ...`) while `stdout` stays empty.

---

## Example MCP Client Configuration

Configure any stdio-capable MCP client (Claude Desktop, Cursor, VS Code, etc.) by pointing `command` to the compiled `studio-mcp` binary and passing `--workspace`:

```json
{
  "mcpServers": {
    "scenegrid-studio": {
      "command": "/absolute/path/to/scenegrid-studio/target/release/studio-mcp",
      "args": ["--workspace", "/absolute/path/to/your-audio-workspace"]
    }
  }
}
```

On Windows, point `command` to `studio-mcp.exe` (e.g., `C:\\path\\to\\scenegrid-studio\\target\\release\\studio-mcp.exe`).

---

## Protocol & Framing

- **Transport:** Newline-delimited compact JSON-RPC 2.0 frames (`\n`-terminated) over `stdin` and `stdout`. Blank or whitespace-only lines are ignored; notifications emit zero `stdout` output.
- **Supported MCP protocol versions:**
  - `2025-03-26` (`PROTOCOL_VERSION_LATEST`, also used as fallback when client requests an unknown or omitted version)
  - `2024-11-05` (`PROTOCOL_VERSION_2024_11_05`)
- **Lifecycle:**
  1. `initialize` — negotiates `protocolVersion`, returns `capabilities: { "tools": { "listChanged": false } }` and `serverInfo: { "name": "scenegrid-studio-mcp", "version": "<crate-version>" }`, and marks the session initialized.
  2. `notifications/initialized` — client readiness notification (no response frame). `notifications/cancelled` is also accepted silently.
  3. `ping` — health check returning `{}` (accepted both before and after `initialize`).
  4. `tools/list` — returns all 60 tools with Draft-07 JSON Schemas under camelCase `"inputSchema"` (requires prior `initialize`).
  5. `tools/call` — validates tool name and JSON arguments, enforces `WorkspaceBoundary`, delegates to `StudioCore`, and returns MCP `content` + `isError` (requires prior `initialize`).

### Error Semantics (JSON-RPC vs. `isError: true`)

`studio-mcp` distinguishes transport/protocol failures from recoverable tool execution failures:

- **JSON-RPC `error` responses** (protocol/framing issues):
  - `-32700` (`Parse error`): malformed JSON line (server keeps running and processes subsequent lines).
  - `-32600` (`Invalid Request`): non-object message, invalid `id`, `jsonrpc != "2.0"`, or missing/empty `method`.
  - `-32601` (`Method not found`): unsupported JSON-RPC method.
  - `-32602` (`Invalid params`): invalid `initialize`/`ping`/`tools/list`/`tools/call` parameter shapes, non-object tool `arguments`, or unknown tool name.
  - `-32002` (`Server not initialized`): `tools/list` or `tools/call` sent before `initialize`.
- **MCP tool results with `"isError": true`** (recoverable tool/domain/path errors):
  - Returned as a JSON-RPC `result` with `"isError": true` and a single text content block containing JSON `{"error_kind": "<kind>", "message": "<details>"}`, where `error_kind` is one of:
    - `"invalid_arguments"` — argument JSON failed schema/type deserialization for the tool.
    - `"path_outside_workspace"` — requested path escaped `--workspace` or targeted `.` for export.
    - `"invalid_path"` — empty path, control characters, drive/root-relative path, missing file, or broken symlink.
    - `"operation_error"` — `StudioCore` domain, validation, history, or export error (e.g., `NoActiveProject`, `NothingToUndo`, `PreflightFailed`).

---

## Tool Catalog (60 Tools)

All tool names and schemas are defined deterministically in [`crates/studio-mcp/src/schema/mod.rs`](../crates/studio-mcp/src/schema/mod.rs) and dispatched through [`crates/studio-mcp/src/dispatcher/mod.rs`](../crates/studio-mcp/src/dispatcher/mod.rs).

| Group | Count | Tools |
| --- | ---: | --- |
| **Lifecycle & Status** | 8 | `get_application_status`, `create_project`, `open_project_file`, `save_project_file`, `save_active_project`, `close_project`, `get_project_snapshot`, `update_project_metadata` |
| **History (Undo / Redo)** | 3 | `get_history_state`, `undo`, `redo` |
| **Buses** | 4 | `upsert_bus`, `rename_bus`, `remove_bus`, `remove_bus_send` |
| **Sounds & WAV Assets** | 11 | `upsert_leaf_sound`, `upsert_container_sound`, `upsert_layered_sound`, `upsert_switch_sound`, `upsert_scatterer_sound`, `upsert_smart_loop_sound`, `rename_sound`, `rename_smart_loop_region`, `remove_sound`, `upsert_wav_asset`, `remove_wav_asset` |
| **Banks** | 4 | `upsert_bank`, `rename_bank`, `remove_bank`, `assign_sound_to_bank` |
| **Snapshots** | 6 | `upsert_snapshot_bus_override`, `upsert_snapshot_bus_gain`, `remove_snapshot_bus_send`, `remove_snapshot_bus_gain`, `rename_snapshot`, `remove_snapshot` |
| **Events** | 6 | `append_event_action`, `update_event_action_at`, `remove_event_action_at`, `move_event_action`, `rename_event`, `remove_event` |
| **RTPC Parameters & Inline Bindings** | 9 | `upsert_rtpc_param`, `rename_rtpc`, `remove_rtpc_param`, `upsert_bus_rtpc_binding`, `remove_bus_rtpc_binding`, `upsert_snapshot_bus_rtpc_binding`, `remove_snapshot_bus_rtpc_binding`, `upsert_sound_rtpc_binding`, `remove_sound_rtpc_binding` |
| **Sequencer** | 2 | `set_sequencer_config`, `clear_sequencer_config` |
| **Music FSM** | 3 | `set_music_fsm`, `clear_music_fsm`, `rename_music_state` |
| **Validation & Export** | 4 | `preflight_diagnostics`, `update_export_config`, `plan_wav_package_export`, `export_wav_package` |

All authoring mutations and exports call `StudioCore` directly (`crates/studio-core`), guaranteeing byte-for-byte parity between `.studio.json` / exported packages created via `studio-mcp` and those created via the desktop application or `StudioCore` API.

---

## Workspace Boundary & Stream Guarantees

- **`WorkspaceBoundary` containment:** At startup, `studio-mcp` canonicalizes `--workspace` and confirms it is an existing directory. Every file-touching tool (`open_project_file`, `save_project_file`, `save_active_project`, `update_project_metadata`, `upsert_leaf_sound`, `upsert_smart_loop_sound`, `upsert_wav_asset`, `update_export_config`, `plan_wav_package_export`, `export_wav_package`) resolves paths through `WorkspaceBoundary`:
  - Rejects `..` traversal escaping the root, sibling-prefix paths (e.g. `../workspace-sibling/...`), and out-of-workspace absolute paths.
  - Rejects empty/whitespace paths, control characters, and drive-relative/root-relative paths.
  - Canonicalizes existing path ancestors to block symlink escapes and dangling symlinks pointing outside the root.
  - Rejects `.` (the workspace root itself) as an export directory so transactional staging never writes outside `--workspace`.
- **Clean stdio separation:** `stdout` is strictly reserved for newline-delimited JSON-RPC 2.0 response frames (never banners, progress logs, or human prose). Diagnostic/startup errors go to `stderr` only, and happy-path MCP sessions emit zero bytes to `stderr`.
