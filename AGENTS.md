# SceneGrid Studio Agent Instructions

`AGENTS.md` is the **canonical, agent-neutral source of instructions** for coding agents working in `rapt0p7/scenegrid-studio`. Agent-specific entry points (including `CLAUDE.md`, `.claude/CLAUDE.md`, and `.github/copilot-instructions.md`) must defer to `AGENTS.md` and must not weaken or contradict it. Keep those files synchronized cleanly rather than duplicating general rules across them.

---

## 1. Required Documentation Review

Before editing behavior, schemas, UI flows, or export pipelines:

1. **List `docs/` at task start:** Current files are:
   - `docs/SCENEGRID-COMPATIBILITY.md` — authoritative upstream SceneGrid Console contract, entity mappings, and Studio metadata separation decisions.
   - `docs/COMPATIBILITY-VERIFICATION.md` — external JSON Schema, `ConsistencyChecker`, and TypeScript barrel verification guide.
   - `docs/GETTING-STARTED.md` — build/run walkthrough, project workflow, WAV format & single-dot stem rules, packaging modes, and Milestone 1 boundaries.
   - `docs/ARCHITECTURE.md` — crate dependency boundaries and shared UI/MCP core invariant.
   - Inspect `tools/compat-verify/README.md`, `tools/compat-verify/verify.mjs`, and `tools/compat-verify/package.json` before running or modifying compatibility checks.
2. **Read relevant docs + implementation:** Read the docs governing the affected domain along with the actual Rust source, `.slint` UI, tests, fixtures under `crates/studio-core/tests/fixtures/`, and upstream schemas before proposing changes. Docs do not override verified code or schemas.
3. **Keep docs synchronized:** When a change alters a documented behavior, CLI command, or contract, update the affected documentation in the same task.
4. **Report discrepancies explicitly:** If documentation and code disagree (for example, `docs/ARCHITECTURE.md` still retains earlier Foundation wording where `studio-core::scenegrid` was marked unverified), report the discrepancy and resolve it from source, tests, upstream schemas, and the user's stated requirements rather than silently picking one.

---

## 2. Repository Architecture & Boundaries

SceneGrid Studio is a local Rust + Slint authoring tool targeting SceneGrid Console (audio playback/runtime remains in `rapt0p7/scenegrid-console`). Cargo enforces crate boundaries across the workspace in `Cargo.toml`:

- **`crates/studio-core` (`studio-core`)** — Pure Rust (`serde`, `serde_json`), UI- and transport-independent:
  - Owns `StudioCore` (`src/lib.rs`), UI/MCP-neutral DTOs & operations (`src/operations.rs`), and the SceneGrid boundary modules (`src/scenegrid/{mod,model,pcm,wav,validation,export}.rs`).
  - Owns `.studio.json` persistence, domain validation, PCM WAV inspection, float32 PCM MiB calculation, CLI alias generation, dry-run planning, and atomic package export.
- **`crates/studio-desktop` (`scenegrid-studio` binary)** — Thin Slint `1.19` desktop shell (`build.rs`, `slint-project.json`, `ui/main.slint`, `ui/types.slint`, `src/main.rs`, `src/controller.rs`, `src/dialogs.rs`):
  - Routes user interactions through `DesktopController` to `StudioCore` / `studio_core::operations::*`.
  - Keep domain rules, WAV parsing, PCM math, JSON assembly, and direct export/filesystem logic out of `.slint` callbacks and out of the Slint layer.
- **`crates/studio-mcp` (`studio-mcp`)** — Future MCP adapter boundary (`src/lib.rs` `McpAdapter<'a>`):
  - Depends only on `studio-core` (never on `slint` or `scenegrid-studio`). Do not add domain logic, parallel models/validators, or direct WAV/file processing here.
- **Shared service boundary:** All authoring mutations, preflight checks, and exports must go through `StudioCore` and `studio_core::operations` rather than parallel models or validators.
- **Strict metadata separation:** Persist Studio metadata (`studio_format_version`, `target_console_version`, `target_console_commit`, local paths) exclusively in `.studio.json`. Never emit Studio fields into SceneGrid runtime payloads (`scenegrid.config.json`, split JSON files, `.ts` exports, manifests, `audio-sizes.json`, or `aliases.json`).
- **Milestone 1 scope boundary:** Supported entities are buses (explicit numeric `gain`, acyclic sends), leaf sounds (`asset_stem`, single-bank membership, no `src` indirection), banks, snapshots, events (`play` / `stop`), PCM `.wav` assets (8/16/24/32-bit integer PCM & `WAVE_FORMAT_EXTENSIBLE` integer PCM, single-dot stems), optional `aliases.json`, and Combined JSON / Split JSON / ES TypeScript Barrel exports. Keep deferred domains (containers, layered/smart-loop/switch/scatterer sounds, RTPC, Music FSM, chunked `.ogg` streaming, FFmpeg codec ladders, live audio playback, active MCP server transport) out of implementation unless explicitly requested.

---

## 3. Rust & Slint Implementation Practices

- **Workspace & toolchain constraints:** Respect `Cargo.toml` (`edition = "2024"`, `resolver = "3"`, `rust-version = "1.100.1"`), `.cargo/config.toml` (Windows MSVC stack flag `/STACK:8000000` for Slint debug builds), and any `rust-toolchain.toml` if added. Do not adopt standard-library APIs or language features newer than the workspace's target MSRV/edition.
- **Minimal dependencies:** Avoid adding dependencies unless clearly necessary; justify any addition and verify MSRV/license compatibility across workspace targets.
- **Consistent APIs & diagnostics:** Preserve `OperationError`, `ValidationReport`, `Diagnostic`, `DiagnosticCode`, and `EntityType` conventions when adding validation or operations.
- **Focused tests:** Add targeted unit and integration tests for new logic, including negative tests for validation rules, malformed/unsupported WAVs, filesystem collisions, and path-handling edge cases (see `crates/studio-core/tests/` and `crates/studio-desktop/src/controller.rs`). `proptest` is configured in `[dev-dependencies]` for `studio-core` and `studio-mcp` (see `crates/studio-core/tests/proptest_*.rs` and `crates/studio-mcp/tests/proptest_*.rs`); add or extend property tests when changing parsers (`wav.rs`, `protocol.rs`), PCM/stem helpers (`pcm.rs`), graph/rename/undo-redo/export invariants, or `WorkspaceBoundary`, keep case counts fast for CI, and commit `proptest-regressions/` files only when guarding a real regression.
- **Slint UI workflow (`slint = "1.19"`):**
  - Keep `ui/main.slint` and `ui/types.slint` declarative and thin (`AppState` / `AppActions` bound cleanly in `src/main.rs`).
  - When authoring or reviewing `.slint` files, consult the installed Slint skill/plugin (and Slint documentation MCP server if available), keeping syntax aligned with pinned `slint = "1.19"`.
  - Compile the desktop crate as part of workspace verification (`cargo build --workspace`). Because `crates/studio-desktop/build.rs` injects `@lucide` from `lucide-slint`, running `slint-viewer --check` locally requires passing `-L lucide=<lucide-slint-dir>/lucide.slint` against `crates/studio-desktop` (which picks up `edition: "1.19"` from `slint-project.json`); `cargo build --workspace` / `cargo build -p scenegrid-studio` remains the authoritative Slint compile check.
- **No lint/test shortcuts:** Never add blanket `#[allow(...)]` suppressions or relax/skip assertions to force a green check. Prefer `#[expect(lint, reason = "...")]` when a narrow suppression is genuinely justified.

---

## 4. SceneGrid Console Compatibility Requirements

1. Read `docs/SCENEGRID-COMPATIBILITY.md`, `docs/COMPATIBILITY-VERIFICATION.md`, `tools/compat-verify/README.md`, and `tools/compat-verify/verify.mjs` before changing schemas, serializers, manifests, aliases, or package layouts.
2. **Authoritative pin & sibling checkout:** Read the pinned upstream SceneGrid Console commit SHA from `docs/SCENEGRID-COMPATIBILITY.md` / `docs/COMPATIBILITY-VERIFICATION.md` / `tools/compat-verify/verify.mjs` rather than assuming an old SHA. When verifying against the sibling `../scenegrid-console` checkout, inspect its `HEAD` SHA and `git status --short` first; **never** switch branches, reset, commit, or modify files inside `../scenegrid-console`.
3. **Verify real packages, not just golden fixtures:** Whenever package serialization, WAV staging, or exporter layout changes, export a fresh temporary package (outside tracked directories and without overwriting user exports such as `target/debug/export_out`) and validate it with `verify.mjs --package-dir <temp-dir>`. Golden fixtures alone do not validate newly generated packages.
4. **Type-check ES/TypeScript barrel outputs:** When TypeScript exports are affected, run `tsc --noEmit` against both golden fixtures and any newly generated `ts-barrel/index.ts`.
5. **Honest reporting:** Report JSON Schema result, `ConsistencyChecker` result, error count, and warning count separately. Never claim upstream compatibility unless the external harness and required checks actually ran and passed.

---

## 5. `cargo-modernize`: Skill & CLI Workflow

Follow the upstream specification at `https://github.com/Dankosik/cargo-modernize`:

1. **Project-level skill (`rust-modern-guidelines`):**
   - Already checked into this repository at `.agents/skills/rust-modern-guidelines/SKILL.md` (with `skills-lock.json`). Do **not** overwrite existing user skills or install globally unless explicitly asked.
   - On a clean checkout lacking the skill, install locally after inspecting existing skill directories:
     ```sh
     npx skills add Dankosik/cargo-modernize --skill rust-modern-guidelines
     ```
2. **Developer CLI tool (`cargo-modernize`):**
   - Install as a developer CLI binary, **never** as a dependency in any `Cargo.toml`:
     ```sh
     cargo binstall cargo-modernize
     ```
   - Supported alternatives from upstream README if `cargo-binstall` is unavailable: prebuilt archive from GitHub Releases, `curl -fsSL https://raw.githubusercontent.com/Dankosik/cargo-modernize/main/install.sh | sh` (macOS/Linux), or `cargo install cargo-modernize --locked` (building from source requires **Rust `1.98+`**).
3. **Mandatory progressive-disclosure loop for Rust changes:**
   - **Before writing/refactoring Rust code:**
     ```sh
     cargo modernize guidelines list --impact high --format compact
     cargo modernize explain <relevant-guideline-ids>
     ```
     Respect the workspace's detected MSRV/edition, as well as every rule's `Behavioral differences` and `When to keep old form` guidance.
   - **After Rust edits:**
     ```sh
     cargo modernize --diff --format compact
     ```
     Inspect findings carefully rather than applying suggestions blindly.
   - **Intentional older forms:** Record a reasoned inline keep (`// cargo-modernize: keep <rule-id> — <reason>`) or configure `.cargo-modernize.toml`.
   - **Read-only by default & `--fix` policy:** `cargo modernize` never mutates files or `.git/index` by default. `--fix` is strictly opt-in and **must not** be run unless the user explicitly authorizes automated edits.
   - **Unavailable tool/skill:** If `cargo modernize` or the skill is missing/blocked, state so clearly and cite the supported installation command rather than claiming the scan passed.

---

## 6. Verification Commands & Reporting Expectations

Run checks proportional to the change (e.g., docs-only tasks need path/command verification rather than full Rust/Node test runs; Rust or `.slint` edits require the Rust + Slint workspace checks; export/schema changes additionally require the external compatibility checks).

### Workspace Rust & Slint Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
cargo modernize --diff --format compact
```

CI (`.github/workflows/ci.yml`) runs strict locked/all-features variants on stable and MSRV (`1.100.1`):

```sh
CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --all-features --locked
cargo test --workspace --all-features --locked
cargo build --workspace --locked
```

Optional targeted mutation testing (configured in `.cargo/mutants.toml` for pure-Rust crates `studio-core` and `studio-mcp` only — never run on `scenegrid-studio` / Slint, never add `cargo-mutants`, `cargo-gc`, or `slint-viewer` to any `Cargo.toml`, and never stage `mutants.out*/`):

```sh
cargo mutants -p studio-core -p studio-mcp --in-diff <diff-file>
cargo mutants -p studio-core -p studio-mcp -f <source-file>
```

### External Compatibility & TypeScript Checks

```sh
# Syntax check on the harness script (does NOT validate SceneGrid compatibility by itself)
node --check tools/compat-verify/verify.mjs

# Install harness Ajv dependency without creating or altering lockfiles/manifests if missing
cd tools/compat-verify && npm install --no-package-lock && cd ../..

# Validate golden fixtures (and optionally a real exported Combined or Split JSON package)
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir <temp-package-dir>

# Type-check generated ES / TypeScript Barrel exports using Console's TypeScript compiler
..\scenegrid-console\node_modules\.bin\tsc.cmd --noEmit --strict --target ES2022 --module ESNext --moduleResolution bundler --resolveJsonModule --skipLibCheck crates/studio-core/tests/fixtures/minimal-valid/expected/ts-barrel/index.ts crates/studio-core/tests/fixtures/multi-bus-basic/expected/ts-barrel/index.ts
```

### Verification Reporting Rules

- Never report a check as passing unless you executed it after your final relevant edit and observed zero failures.
- Do not let `node --check tools/compat-verify/verify.mjs` stand in for running `verify.mjs` against `../scenegrid-console`.
- Distinguish clearly between:
  1. Pure-Rust unit & integration tests (including `DesktopController` and `StudioCore` service tests);
  2. Slint `.slint` + binary compilation (`cargo build --workspace` / `slint-viewer --check`);
  3. Golden fixture compatibility verification;
  4. Real exported package `--package-dir` verification & `tsc --noEmit`;
  5. Interactive manual desktop GUI testing (mouse/window/native dialogs).
- If external checks cannot run (missing `../scenegrid-console`, unbuilt engine `dist/`, missing Node/dependencies, sandbox/network limits), report the exact blocker rather than guessing results. Never create `package-lock.json` or modify manifests just to run a one-off check.
- On Windows, if a live `studio-mcp.exe` MCP server process is running from `target/debug/studio-mcp.exe`, do **not** terminate it; verify `studio-mcp` tests and builds with a temporary `--target-dir` outside tracked folders and remove that temporary directory afterward.

---

## 7. Working-Tree Safety & Commit Boundaries

- Run `git status --short` before starting work and again before reporting completion.
- Preserve unrelated user changes in the working tree at all times; **never overwrite, revert, or stage `.claude/CLAUDE.md`** unless explicitly asked.
- Avoid destructive commands (`git reset --hard`, `git checkout --`, forced pushes), branch switches, or unrequested repo-wide cleanups.
- Do **not** stage, commit, or push unless explicitly requested by the user (when asked to commit, follow Conventional Commits, e.g., `feat:`, `fix:`, `docs:`, `test:`, `chore:`).
- Keep temporary verification packages out of tracked folders, and never commit build output (`target/`), local `node_modules/`, generated scratch files, or `.claude/CLAUDE.md` unintentionally.
- Conclude every task by reporting exact files created/modified, commands run and observed results, and any remaining manual or external verification steps.
