# Contributing to SceneGrid Studio

Thank you for contributing to **SceneGrid Studio**! Please read [`AGENTS.md`](../AGENTS.md) and [`docs/ARCHITECTURE.md`](../docs/ARCHITECTURE.md) before making substantial changes, and follow our [Code of Conduct](./CODE_OF_CONDUCT.md).

---

## Development Setup

- **Rust:** `>= 1.100.1` (Edition `2024`, Cargo resolver `3`)
- **Slint:** `1.19` (authoritative compile check is `cargo build --workspace`)
- **Linux system packages** (for Slint 1.19 + `cpal`):
  ```sh
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends \
    pkg-config libasound2-dev libfontconfig1-dev libx11-dev libx11-xcb-dev
  ```
- **Windows:** MSVC build tools (`.cargo/config.toml` sets stack size for Slint debug builds).
- **macOS:** Xcode Command Line Tools.

---

## 3-Crate Architecture & Dependency Rules

Cargo enforces crate boundaries across the workspace:

- **`crates/studio-core` (`studio-core`)** — Pure Rust domain model, WAV parser, preflight validator (`116` codes), deterministic exporter, Safe Rename, and Undo/Redo (`62/62`). Depends only on `serde` and `serde_json` (dev: `proptest`).
- **`crates/studio-mcp` (`studio-mcp`)** — Pure Rust stdio JSON-RPC 2.0 MCP server (`60` tools, `WorkspaceBoundary`). Depends **only** on `studio-core`, `serde`, and `serde_json` (dev: `proptest`).
- **`crates/studio-desktop` (`scenegrid-studio`)** — Thin Slint `1.19` desktop shell + isolated Stage 1 `cpal` auditioning + native dialogs & Windows chrome. Depends on `studio-core`, `slint`, and `cpal` (plus Windows-only crates on Windows).

Dependency direction: `studio-desktop` and `studio-mcp` depend on `studio-core`. Never reverse this direction or link `slint`/`cpal` into `studio-core` or `studio-mcp`.

---

## System Invariants

All pull requests must preserve these core invariants:

1. **Shared UI/MCP operations:** Every authoring mutation, validation, rename, undo/redo, and export goes through `studio-core` (`StudioCore` / `studio_core::operations`). Neither `studio-desktop` nor `studio-mcp` may reimplement domain logic.
2. **Lockstep MCP parity:** Changes to `studio-core` operations, schemas, or diagnostics must update `studio-mcp` (`schema/` and `dispatcher/`) in lockstep so the 60-tool catalog stays synchronized. See [`docs/MCP-SERVER.md`](../docs/MCP-SERVER.md).
3. **Zero UI/audio dependencies in `studio-core` and `studio-mcp`:** Both crates must build and test cleanly headlessly on all targets.
4. **No `unwrap()` / `expect()` / `panic!()` in production code:** Return typed errors (`OperationError`, etc.) and handle edge cases explicitly.
5. **Document every `unsafe` block:** Every `unsafe` block must carry an accurate `// SAFETY:` comment explaining the invariants upheld.
6. **Theme token discipline:** Zero hardcoded hex colors outside [`crates/studio-desktop/ui/theme.slint`](../crates/studio-desktop/ui/theme.slint).
7. **Strict Studio-metadata separation:** Authoring-only fields (`studio_format_version`, `target_console_version`, `target_console_commit`, local paths, `transition_regions`) belong exclusively in `.studio.json` and must never leak into SceneGrid Console runtime exports.
8. **Real-time audio callback discipline:** Keep `cpal` callback paths allocation-free and panic-free using `Copy` / `!core::mem::needs_drop` RT snapshot types, and preserve clean WASAPI stream teardown on exit.

---

## Commit Convention

Follow [Conventional Commits](https://www.conventionalcommits.org/):

```text
<type>(<scope>): <short imperative summary>
```

- **Types:** `feat`, `fix`, `docs`, `refactor`, `test`, `chore`
- **Scopes:** `core`, `mcp`, `desktop`, `ui`, `audio`, `compat`, `docs`, `ci`, `release`, `test`, `refactor`

Examples:
- `fix(core): reject negative smartloop crossfade`
- `feat(mcp): expose filter metadata in snapshot tool`
- `docs(architecture): document decomposed validation modules`

---

## Local Verification Workflow

Run checks proportional to your change before opening a pull request:

```sh
# Formatting
cargo fmt --all -- --check

# Strict Clippy (matches CI)
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

# Tests & build
cargo test --workspace --locked
cargo build --workspace --locked
```

Optional checks when relevant:

- **Slint static check (UI edits):** `slint-viewer --check` against `crates/studio-desktop` (passing `-L lucide=<lucide-slint-dir>/lucide.slint` because `build.rs` injects `@lucide`).
- **External SceneGrid Console compatibility (export/schema edits):** See [`docs/COMPATIBILITY-VERIFICATION.md`](../docs/COMPATIBILITY-VERIFICATION.md) to run `node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings` (including `--package-dir <temp-dir>`) and `tsc --noEmit` on generated TypeScript barrels.
- **Keep docs synchronized:** Update affected docs (e.g. `README.md`, `docs/ARCHITECTURE.md`, `docs/MCP-SERVER.md`) in the same PR when behavior or contracts change.

---

## Support Development

If you'd like to support SceneGrid Studio financially:

- [GitHub Sponsors](https://github.com/sponsors/rapt0p7)
- [Buy Me a Coffee](https://buymeacoffee.com/rapt0p7)
- [Patreon](https://patreon.com/rapt0p7)
