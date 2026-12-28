# Milestone 12.0 — Read-Only Rust Codebase Audit & Refactoring Plan

> **Audit date:** 2026-12-28
> **Audited revision:** `66e0b4b16267` (post-M11.1, pinned to `@scene-grid/engine@0.4.0` / `5792402dde290faf7961af23237f1aff69117c25`)
> **Workspace toolchain:** Rust Edition `2024`, MSRV `1.100.1`, resolver `3` ([`Cargo.toml`](../Cargo.toml))
> **Recorded baseline suite:** `321` tests (`135` `studio-core`, `46` `studio-mcp`, `140` `studio-desktop`)
> **Mode:** Strict read-only audit — **zero** production, test, UI, config, or fixture files modified.

This report consolidates findings from the four `repowise` skills (`code-health`, `codebase-exploration`, `dead-code-cleanup`, `pre-modification-check`), `rust-skills`, `cargo-modernize`, and direct source/metric inspection across `crates/studio-core`, `crates/studio-mcp`, and `crates/studio-desktop` (Rust + `.slint`). It defines a lean, zero-behavior-change decomposition sequence (`M12.1`–`M12.4`) ahead of `M13` (`M13.1` Diagnostics Spotlight & `M13.2` Visual Music FSM Node Graph) and `M14` (`v0.1.0` release packaging).

---

## 1. Executive Summary & Baseline Metrics

### Top-Line `repowise` `code-health` KPIs

| Metric | Value | Classification | Notes |
|---|---:|---|---|
| **Overall repository health** | **`3.9 / 10`** | At risk | `6.05` pts off: `4.36` code shape, `1.69` history; `497` open findings (`+234` advisory, `72` history context) |
| **Production code health (`--scope production`)** | **`2.4 / 10`** (`2.47` avg) | At risk | `7.53` pts off: `5.26` code shape, `2.27` history; `329` open findings (`+228` advisory, `61` history context) |
| **Hotspot health** | **`2.3 / 10`** (`2.32`) | At risk | Worst files: `1.00 / 10` (`studio-core/src/lib.rs`, `controller.rs`, `validation.rs`, `main.rs`) |
| **Production volume distribution** | **75.2% at risk** | 5 files | Needs work: `7.9%` (2), Fair: `8.2%` (2), Good: `3.9%` (2), Excellent: `4.8%` (9) |
| **Static performance score** | **`10.0 / 10`** (`9.98` avg) | Healthy | `0` causes worth fixing now; `10` open `io_in_loop` / `hot_path_sync_io` findings in production are expected synchronous project-save, WAV inspection, and atomic export I/O |

### Key Verified Strengths

- **Zero panic macros or `.unwrap()` in production:** `0` `.unwrap()`, `0` `panic!()`, `0` `todo!()`, and `0` `unimplemented!()` across `42,768` production Rust lines.
- **Clean borrow-by-slice discipline:** `0` immutable `&Vec<T>`, `&String`, or `&PathBuf` parameter violations (`own-slice-over-vec`).
- **Clean default `cargo modernize` baseline:** `0` findings under default rules (`1` justified inline keep: `bool-ok-or` at [`crates/studio-core/src/scenegrid/export.rs:1642`](../crates/studio-core/src/scenegrid/export.rs#L1642)).
- **Strict compile-time crate boundaries:** `studio-core` is pure Rust (`serde`, `serde_json`), `studio-mcp` depends only on `studio-core` (zero Slint or audio hardware deps), and `cpal` is isolated strictly to `studio-desktop`.
- **No unreachable Rust files or zombie crates:** `repowise dead-code` reports `0` findings across both `--min-confidence 0.4` and `--min-confidence 0.0` (with Rust scope limitations documented in Section 3.3).

### Critical Findings Requiring Attention

1. **P0 — Real-time audio callback allocations/drops & `.expect()` in [`crates/studio-desktop/src/audio.rs`](../crates/studio-desktop/src/audio.rs):**
   - `build_typed_stream` can call `scratch.resize(...)` inside the `cpal` output callback (heap allocation on RT thread).
   - `set_active_region_telemetry` clones/drops `Option<String>` and `clear_pending_lock_free` drops `Option<String>` under `try_lock` inside `render_f32`.
   - `PlaybackRegion`, `QueuedTransitionCommand`, and `BridgeFollowup` carry `Option<String>` values dropped on the RT thread.
   - `render_f32` line `1267` calls `.expect("checked Some above")`.
2. **P0 — Missing `// SAFETY:` comments on all 38 `unsafe` calls in [`crates/studio-desktop/src/dialogs.rs`](../crates/studio-desktop/src/dialogs.rs):**
   - `38 / 38` Win32/COM `unsafe` sites lack `// SAFETY:` justification (`unsafe-safety-comment`), including 3 `std::mem::zeroed::<OPENFILENAMEW>()` sites (`L515`, `L542`, `L576`).
3. **P1 — Severe monolith concentration:**
   - 4 production files sit at the `1.00 / 10` health floor: [`controller.rs`](../crates/studio-desktop/src/controller.rs) (`28,471` lines incl. `14,920` inline test lines; `77` struct fields), [`validation.rs`](../crates/studio-core/src/scenegrid/validation.rs) (`5,150` lines; CCN `82`), [`main.rs`](../crates/studio-desktop/src/main.rs) (`4,662` lines; `fn main()` is `2,299` lines), and [`studio-core/src/lib.rs`](../crates/studio-core/src/lib.rs) (`4,319` lines; CCN `63`), alongside [`ui/main.slint`](../crates/studio-desktop/ui/main.slint) (`4,836` lines).

---

## 2. Quantitative Codebase Inventory

### 2.1 Rust Source Inventory (Production vs. Inline `#[cfg(test)]`)

| Crate | File | Total | Prod | `#[cfg(test)]` | Prod fns | Test fns | Structs | Enums |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| `studio-core` | [`crates/studio-core/src/lib.rs`](../crates/studio-core/src/lib.rs) | 4,319 | 4,277 | 42 | 124 | 2 | 2 | 0 |
| `studio-core` | [`crates/studio-core/src/operations.rs`](../crates/studio-core/src/operations.rs) | 1,006 | 1,006 | 0 | 18 | 0 | 41 | 2 |
| `studio-core` | [`crates/studio-core/src/scenegrid/export.rs`](../crates/studio-core/src/scenegrid/export.rs) | 2,520 | 2,520 | 0 | 29 | 0 | 39 | 5 |
| `studio-core` | [`crates/studio-core/src/scenegrid/mod.rs`](../crates/studio-core/src/scenegrid/mod.rs) | 53 | 53 | 0 | 2 | 0 | 1 | 1 |
| `studio-core` | [`crates/studio-core/src/scenegrid/model.rs`](../crates/studio-core/src/scenegrid/model.rs) | 2,409 | 2,409 | 0 | 107 | 0 | 44 | 24 |
| `studio-core` | [`crates/studio-core/src/scenegrid/pcm.rs`](../crates/studio-core/src/scenegrid/pcm.rs) | 105 | 59 | 46 | 4 | 3 | 0 | 0 |
| `studio-core` | [`crates/studio-core/src/scenegrid/validation.rs`](../crates/studio-core/src/scenegrid/validation.rs) | 5,150 | 5,150 | 0 | 53 | 0 | 2 | 3 |
| `studio-core` | [`crates/studio-core/src/scenegrid/wav.rs`](../crates/studio-core/src/scenegrid/wav.rs) | 535 | 333 | 202 | 7 | 7 | 2 | 1 |
| **`studio-core`** | **Subtotal (8 files)** | **16,097** | **15,807** | **290** | **344** | **12** | **131** | **36** |
| `studio-mcp` | [`crates/studio-mcp/src/boundary.rs`](../crates/studio-mcp/src/boundary.rs) | 472 | 282 | 190 | 12 | 7 | 1 | 0 |
| `studio-mcp` | [`crates/studio-mcp/src/dispatcher.rs`](../crates/studio-mcp/src/dispatcher.rs) | 1,564 | 1,564 | 0 | 19 | 0 | 43 | 0 |
| `studio-mcp` | [`crates/studio-mcp/src/error.rs`](../crates/studio-mcp/src/error.rs) | 64 | 64 | 0 | 3 | 0 | 0 | 1 |
| `studio-mcp` | [`crates/studio-mcp/src/lib.rs`](../crates/studio-mcp/src/lib.rs) | 726 | 614 | 112 | 80 | 3 | 1 | 0 |
| `studio-mcp` | [`crates/studio-mcp/src/main.rs`](../crates/studio-mcp/src/main.rs) | 186 | 110 | 76 | 4 | 3 | 0 | 1 |
| `studio-mcp` | [`crates/studio-mcp/src/protocol.rs`](../crates/studio-mcp/src/protocol.rs) | 290 | 264 | 26 | 6 | 2 | 6 | 2 |
| `studio-mcp` | [`crates/studio-mcp/src/schema.rs`](../crates/studio-mcp/src/schema.rs) | 1,722 | 1,722 | 0 | 31 | 0 | 1 | 0 |
| `studio-mcp` | [`crates/studio-mcp/src/server.rs`](../crates/studio-mcp/src/server.rs) | 297 | 297 | 0 | 16 | 0 | 1 | 0 |
| **`studio-mcp`** | **Subtotal (8 files)** | **5,321** | **4,917** | **404** | **171** | **15** | **53** | **4** |
| `studio-desktop` | [`crates/studio-desktop/src/audio.rs`](../crates/studio-desktop/src/audio.rs) | 3,255 | 1,988 | 1,267 | 64 | 24 | 17 | 4 |
| `studio-desktop` | [`crates/studio-desktop/src/controller.rs`](../crates/studio-desktop/src/controller.rs) | 28,471 | 13,551 | 14,920 | 598 | 142 | 27 | 5 |
| `studio-desktop` | [`crates/studio-desktop/src/dialogs.rs`](../crates/studio-desktop/src/dialogs.rs) | 2,744 | 1,945 | 799 | 95 | 20 | 1 | 6 |
| `studio-desktop` | [`crates/studio-desktop/src/main.rs`](../crates/studio-desktop/src/main.rs) | 4,662 | 4,560 | 102 | 23 | 4 | 1 | 0 |
| **`studio-desktop`** | **Subtotal (4 files)** | **39,132** | **22,044** | **17,088** | **780** | **190** | **46** | **15** |
| **Workspace** | **Total (20 files)** | **60,550** | **42,768** | **17,782** | **1,295** | **217** | **230** | **55** |

Notable structural metrics:
- `studio-desktop` contains **`43.7%` inline `#[cfg(test)]` code** (`52.4%` inside `controller.rs` alone: `14,920 / 28,471` lines).
- `DesktopController` holds **`77` struct fields** vs. `StudioCore`'s **`10` fields**.
- `main.rs` registers **`92` Slint action callbacks** (`44` via `bind_action!`, `48` direct `actions.on_*` closures).

### 2.2 Slint UI Inventory (`crates/studio-desktop/ui/*.slint`)

| File | Lines | Components | Structs | Globals | Callbacks | Properties |
|---|---:|---:|---:|---:|---:|---:|
| [`crates/studio-desktop/ui/main.slint`](../crates/studio-desktop/ui/main.slint) | 4,836 | 1 | 0 | 0 | 0 | 0 |
| [`crates/studio-desktop/ui/types.slint`](../crates/studio-desktop/ui/types.slint) | 1,053 | 0 | 29 | 2 | 223 | 461 |
| [`crates/studio-desktop/ui/smart_loop_editor.slint`](../crates/studio-desktop/ui/smart_loop_editor.slint) | 1,017 | 1 | 0 | 0 | 0 | 5 |
| [`crates/studio-desktop/ui/music_fsm_editor.slint`](../crates/studio-desktop/ui/music_fsm_editor.slint) | 790 | 1 | 0 | 0 | 0 | 0 |
| [`crates/studio-desktop/ui/rtpc_editor.slint`](../crates/studio-desktop/ui/rtpc_editor.slint) | 759 | 2 | 0 | 0 | 17 | 22 |
| [`crates/studio-desktop/ui/components.slint`](../crates/studio-desktop/ui/components.slint) | 707 | 13 | 0 | 0 | 11 | 58 |
| [`crates/studio-desktop/ui/mixer_view.slint`](../crates/studio-desktop/ui/mixer_view.slint) | 681 | 3 | 0 | 0 | 4 | 8 |
| [`crates/studio-desktop/ui/explorer.slint`](../crates/studio-desktop/ui/explorer.slint) | 513 | 3 | 0 | 0 | 5 | 10 |
| [`crates/studio-desktop/ui/diagnostics_dock.slint`](../crates/studio-desktop/ui/diagnostics_dock.slint) | 249 | 1 | 0 | 0 | 0 | 0 |
| [`crates/studio-desktop/ui/theme.slint`](../crates/studio-desktop/ui/theme.slint) | 121 | 0 | 0 | 1 | 0 | 85 |
| [`crates/studio-desktop/ui/icons.slint`](../crates/studio-desktop/ui/icons.slint) | 12 | 1 | 0 | 0 | 0 | 0 |
| **Total (11 files)** | **10,738** | **26** | **29** | **3** | **260** | **649** |

Inline section map of [`crates/studio-desktop/ui/main.slint`](../crates/studio-desktop/ui/main.slint) (`4,836` lines):
- Shell / transport / modals: `L1–623` (`623L`)
- Tab 0 — Buses: `L624–905` (`282L`)
- Tab 1 — Sounds (Leaf / Container / Layered / Switch / Scatterer / SmartLoop): `L906–2579` (`1,674L`)
- Tab 2 — Banks: `L2580–2716` (`137L`)
- Tab 3 — Snapshots: `L2717–3114` (`398L`)
- Tab 4 — Events: `L3115–3912` (`798L`)
- Tab 7 — RTPC Parameters: `L3913–4070` (`158L`)
- Tab 8 — Music FSM (already delegated): `L4071–4073` (`3L`)
- Tab 5 — Assets & CLI Preview: `L4074–4270` (`197L`)
- Tab 6 — Project Metadata & Export: `L4271–4836` (`566L`)

### 2.3 Top 20 Largest Production Functions

| # | Lines | File & Range | Function | Visibility | Non-self params |
|---:|---:|---|---|---|---:|
| 1 | 2,299 | [`crates/studio-desktop/src/main.rs:2261-4559`](../crates/studio-desktop/src/main.rs#L2261) | `main` | private | 1 |
| 2 | 1,032 | [`crates/studio-mcp/src/schema.rs:16-1047`](../crates/studio-mcp/src/schema.rs#L16) | `list_tools` | `pub` | 0 |
| 3 | 881 | [`crates/studio-desktop/src/main.rs:204-1084`](../crates/studio-desktop/src/main.rs#L204) | `sync_state_to_ui` | private | 2 |
| 4 | 748 | [`crates/studio-mcp/src/dispatcher.rs:84-831`](../crates/studio-mcp/src/dispatcher.rs#L84) | `call_tool` | `pub` | 2 |
| 5 | 607 | [`crates/studio-core/src/scenegrid/validation.rs:3886-4492`](../crates/studio-core/src/scenegrid/validation.rs#L3886) | `validate_events` | private | 2 |
| 6 | 523 | [`crates/studio-core/src/scenegrid/validation.rs:2063-2585`](../crates/studio-core/src/scenegrid/validation.rs#L2063) | `validate_smart_loop_sound` | private | 4 |
| 7 | 456 | [`crates/studio-core/src/scenegrid/export.rs:1928-2383`](../crates/studio-core/src/scenegrid/export.rs#L1928) | `normalize_project_config` | private | 2 |
| 8 | 442 | [`crates/studio-core/src/scenegrid/export.rs:757-1198`](../crates/studio-core/src/scenegrid/export.rs#L757) | `plan_wav_package_export` | `pub` | 4 |
| 9 | 422 | [`crates/studio-core/src/lib.rs:3599-4020`](../crates/studio-core/src/lib.rs#L3599) | `build_event_action` | private | 3 |
| 10 | 398 | [`crates/studio-desktop/src/audio.rs:1172-1569`](../crates/studio-desktop/src/audio.rs#L1172) | `render_f32` | `pub` | 1 |
| 11 | 381 | [`crates/studio-desktop/src/controller.rs:8487-8867`](../crates/studio-desktop/src/controller.rs#L8487) | `navigate_to_diagnostic` | `pub` | 1 |
| 12 | 329 | [`crates/studio-desktop/src/main.rs:1300-1628`](../crates/studio-desktop/src/main.rs#L1300) | `sync_filtered_lists_to_ui` | private | 2 |
| 13 | 276 | [`crates/studio-desktop/src/controller.rs:12331-12606`](../crates/studio-desktop/src/controller.rs#L12331) | `compute_rtpc_curve_preview_with_dpr` | `pub` | 2 |
| 14 | 273 | [`crates/studio-core/src/scenegrid/validation.rs:906-1178`](../crates/studio-core/src/scenegrid/validation.rs#L906) | `validate_container_sound` | private | 4 |
| 15 | 252 | [`crates/studio-core/src/scenegrid/validation.rs:1180-1431`](../crates/studio-core/src/scenegrid/validation.rs#L1180) | `validate_layered_sound` | private | 4 |
| 16 | 235 | [`crates/studio-core/src/lib.rs:2865-3099`](../crates/studio-core/src/lib.rs#L2865) | `project_snapshot_view` | `pub` | 0 |
| 17 | 218 | [`crates/studio-core/src/scenegrid/validation.rs:1554-1771`](../crates/studio-core/src/scenegrid/validation.rs#L1554) | `validate_switch_sound` | private | 4 |
| 18 | 218 | [`crates/studio-core/src/scenegrid/validation.rs:1773-1990`](../crates/studio-core/src/scenegrid/validation.rs#L1773) | `validate_scatterer_sound` | private | 4 |
| 19 | 218 | [`crates/studio-core/src/scenegrid/validation.rs:4757-4974`](../crates/studio-core/src/scenegrid/validation.rs#L4757) | `validate_music_fsm_edge` | private | 7 |
| 20 | 213 | [`crates/studio-desktop/src/main.rs:1086-1298`](../crates/studio-desktop/src/main.rs#L1086) | `pull_forms_from_ui` | private | 2 |

---

## 3. `repowise` Multi-Skill Audit Findings

### 3.1 `code-health`

All 20 production Rust files scored by `repowise health --scope production`:

| File | Score | Max CCN | Max Nest | NLOC | Test? | History note |
|---|---:|---:|---:|---:|:---:|---|
| [`crates/studio-core/src/lib.rs`](../crates/studio-core/src/lib.rs) | **1.00** | 63 | 5 | 3,920 | Yes | |
| [`crates/studio-desktop/src/controller.rs`](../crates/studio-desktop/src/controller.rs) | **1.00** | 73 | 4 | 25,533 | Yes | |
| [`crates/studio-core/src/scenegrid/validation.rs`](../crates/studio-core/src/scenegrid/validation.rs) | **1.00** | 82 | 6 | 4,860 | Yes | |
| [`crates/studio-desktop/src/main.rs`](../crates/studio-desktop/src/main.rs) | **1.00** | 75 | 4 | 4,462 | Yes | |
| [`crates/studio-core/src/scenegrid/export.rs`](../crates/studio-core/src/scenegrid/export.rs) | **2.93** | 51 | 3 | 2,307 | Yes | |
| [`crates/studio-mcp/src/dispatcher.rs`](../crates/studio-mcp/src/dispatcher.rs) | **4.54** | 70 | 2 | 1,463 | Yes | |
| [`crates/studio-desktop/src/audio.rs`](../crates/studio-desktop/src/audio.rs) | **4.63*** | 72 | 6 | 2,862 | Yes | `< 5` commits |
| [`crates/studio-desktop/src/dialogs.rs`](../crates/studio-desktop/src/dialogs.rs) | **6.24** | 15 | 3 | 2,473 | Yes | |
| [`crates/studio-core/src/scenegrid/model.rs`](../crates/studio-core/src/scenegrid/model.rs) | **6.84** | 21 | 3 | 1,999 | Yes | |
| [`crates/studio-mcp/src/schema.rs`](../crates/studio-mcp/src/schema.rs) | **7.57** | 3 | 1 | 1,673 | Yes | |
| [`crates/studio-core/src/scenegrid/wav.rs`](../crates/studio-core/src/scenegrid/wav.rs) | **8.36*** | 14 | 2 | 452 | Yes | `< 5` commits |
| [`crates/studio-mcp/src/boundary.rs`](../crates/studio-mcp/src/boundary.rs) | **8.69*** | 19 | 3 | 405 | Yes | `< 5` commits |
| [`crates/studio-mcp/src/lib.rs`](../crates/studio-mcp/src/lib.rs) | **9.00** | 1 | 0 | 538 | Yes | |
| [`crates/studio-core/src/operations.rs`](../crates/studio-core/src/operations.rs) | **9.00** | 13 | 3 | 874 | Yes | |
| [`crates/studio-mcp/src/protocol.rs`](../crates/studio-mcp/src/protocol.rs) | **9.64*** | 5 | 1 | 223 | Yes | `< 5` commits |
| [`crates/studio-mcp/src/server.rs`](../crates/studio-mcp/src/server.rs) | **9.64*** | 11 | 3 | 256 | Yes | `< 5` commits |
| [`crates/studio-core/src/scenegrid/mod.rs`](../crates/studio-core/src/scenegrid/mod.rs) | **10.00*** | 2 | 1 | 33 | Yes | `< 5` commits |
| [`crates/studio-core/src/scenegrid/pcm.rs`](../crates/studio-core/src/scenegrid/pcm.rs) | **10.00*** | 5 | 1 | 65 | Yes | `< 5` commits |
| [`crates/studio-mcp/src/error.rs`](../crates/studio-mcp/src/error.rs) | **10.00*** | 2 | 1 | 51 | Yes | `< 5` commits |
| [`crates/studio-mcp/src/main.rs`](../crates/studio-mcp/src/main.rs) | **10.00*** | 7 | 4 | 165 | Yes | `< 5` commits |

**Fix-First queue (`repowise health`):**
1. Break up `validate_smart_loop_sound` (CCN 70, `validation.rs:2063`; 25 dependents, 15 changes in 90d).
2. Break up `plan_wav_package_export` (CCN 51, `export.rs:757`; 3 dependents, 16 changes in 90d).
3. Break up `render_f32` (CCN 72, `audio.rs:1172`; 2 dependents, 3 changes in 90d).

**Ranked production refactoring targets (`repowise health --refactoring-targets`, ordered by `weighted_deficit`):**

| File | Score | Impact (deficit) | Effort | Ratio | Primary marker |
|---|---:|---:|:---:|---:|---|
| [`crates/studio-core/src/lib.rs`](../crates/studio-core/src/lib.rs) | 1.0 | `-12.85` | XL | 2.57 | `complex_method` (`build_event_action`, `rename_sound`, `rename_rtpc`) |
| [`crates/studio-desktop/src/controller.rs`](../crates/studio-desktop/src/controller.rs) | 1.0 | `-11.16` | XL | 2.23 | `large_method` / `god_class` (`DesktopController`) |
| [`crates/studio-core/src/scenegrid/validation.rs`](../crates/studio-core/src/scenegrid/validation.rs) | 1.0 | `-10.66` | XL | 2.13 | `nested_complexity` (`validate_snapshots`, `validate_rtpc_bindings`) |
| [`crates/studio-desktop/src/main.rs`](../crates/studio-desktop/src/main.rs) | 1.0 | `-9.02` | XL | 1.80 | `large_method` (`main`, `sync_state_to_ui`, `sync_filtered_lists_to_ui`) |
| [`crates/studio-core/src/scenegrid/export.rs`](../crates/studio-core/src/scenegrid/export.rs) | 2.9 | `-7.07` | XL | 1.41 | `complex_method` (`plan_wav_package_export`, `normalize_project_config`) |
| [`crates/studio-mcp/src/dispatcher.rs`](../crates/studio-mcp/src/dispatcher.rs) | 4.5 | `-5.46` | XL | 1.09 | `large_method` (`call_tool`, impact `-3.98`) |
| [`crates/studio-desktop/src/audio.rs`](../crates/studio-desktop/src/audio.rs) | 4.6 | `-5.37` | XL | 1.07 | `complex_method` (`render_f32`, impact `-1.44`) |
| [`crates/studio-desktop/src/dialogs.rs`](../crates/studio-desktop/src/dialogs.rs) | 6.2 | `-3.76` | XL | 0.75 | `complex_method` |
| [`crates/studio-core/src/scenegrid/model.rs`](../crates/studio-core/src/scenegrid/model.rs) | 6.8 | `-3.16` | XL | 0.63 | `complex_method` (`visit_map`, `evaluate_rtpc_curve`) |
| [`crates/studio-mcp/src/schema.rs`](../crates/studio-mcp/src/schema.rs) | 7.6 | `-2.43` | XL | 0.49 | `large_method` (`event_action_schema`) |

**Advisory `repowise doc-drift` result:** 2 high-confidence findings in [`docs/SCENEGRID-COMPATIBILITY.md`](../docs/SCENEGRID-COMPATIBILITY.md) (`L107`, `L1419`) flagging `npm run generate-schema` — **false positive** in this repo because that npm script lives in the sibling `../scenegrid-console` repository, not `scenegrid-studio`. No action needed.

### 3.2 `codebase-exploration`

**Crate & module dependency graph:**

```text
studio-desktop (scenegrid-studio bin, Slint 1.19, cpal 0.16, windows-sys)
  ├── main.rs         ──► controller.rs, dialogs.rs, audio.rs, ui/*.slint
  ├── controller.rs   ──► studio-core (StudioCore + operations + export::resolve_asset_source_path), audio.rs, dialogs.rs
  ├── audio.rs        ──► cpal, studio-core::operations::{GridDivision, SmartLoopOffsetMode}
  └── dialogs.rs      ──► windows-sys (Windows) / osascript (macOS) / zenity|kdialog (Linux)

studio-mcp (studio-mcp lib + bin, zero Slint/audio deps)
  ├── main.rs         ──► server.rs
  ├── server.rs       ──► dispatcher.rs, protocol.rs
  ├── dispatcher.rs   ──► lib.rs (McpAdapter), schema.rs, boundary.rs, error.rs, studio-core
  └── lib.rs          ──► studio-core (StudioCore + operations)

studio-core (pure Rust: serde, serde_json)
  ├── lib.rs          ──► operations.rs, scenegrid::{model, pcm, wav, validation, export}
  ├── operations.rs   ──► scenegrid::{model, validation, export}
  └── scenegrid/      ──► mod.rs, model.rs, pcm.rs, wav.rs, validation.rs, export.rs
```

**`repowise context` cards:** All 9 inspected monoliths (`studio-core/src/lib.rs`, `validation.rs`, `export.rs`, `model.rs`, `dispatcher.rs`, `schema.rs`, `controller.rs`, `main.rs`, `audio.rs`) returned `hotspot: true`. `controller.rs` (`3` fixes) and `main.rs` (`1` fix) carry active `fix_history` / `episodes`.

**Observed tool limitations:**
- `parser.symbol_bloat` warnings during `repowise dead-code --min-confidence 0.0`: `model.rs` (`528` symbols > `500` threshold) and `controller.rs` (`1,364` symbols > `500` threshold).
- `.slint` files are indexed at `signal_tier: "history"` only (no AST/hotspot/co-change graph), so Slint structure was audited directly via Python/source inspection.

**Natural split seams across monoliths:**
- [`crates/studio-core/src/lib.rs`](../crates/studio-core/src/lib.rs) (`4,277` prod L, `124` fns): lifecycle/undo-redo (`L70–325`), buses (`L328–485`), sounds & composites (`L489–730`, `L1856–2385`), banks/snapshots (`L734–1025`, `L2535–2690`), events & `build_event_action` (`L1026–1145`, `L2693–2864`, `L3599–4020`), RTPC (`L1149–1545`), music FSM & sequencer (`L2390–2530`), asset preview & views (`L2865–3365`), atomic rename helpers (`L373–1280`, `L2208–2510`, `L4040–4277`).
- [`crates/studio-core/src/scenegrid/validation.rs`](../crates/studio-core/src/scenegrid/validation.rs) (`5,150` prod L, `53` fns): `ValidationReport`/diagnostics (`L1–282`), export/buses/assets (`L283–777`), leaf & composite sounds (`L778–1990`), `SmartLoop` (`L2019–2586`), cycles (`L2661–2801`, `L3615–3752`, `L4994–5115`), banks/snapshots (`L2962–3315`), RTPC (`L3316–3614`), events (`L3886–4540`), `musicFSM` (`L4541–4993`).
- [`crates/studio-core/src/scenegrid/export.rs`](../crates/studio-core/src/scenegrid/export.rs) (`2,520` prod L, `29` fns): DTOs & config note (`L1–657`), planner & WAV checks (`L658–1204`, `L1385–1567`), atomic writer & staging guard (`L1205–1384`, `L1568–1783`), split/TS barrel emitters (`L1822–1905`, `L2406–2520`), `normalize_project_config` (`L1906–2405`).
- [`crates/studio-mcp/src/dispatcher.rs`](../crates/studio-mcp/src/dispatcher.rs) (`1,564` prod L): `call_tool` match dispatch (`L84–831`), boundary/path helpers (`L833–945`), JSON view & input converters (`L946–1564`).
- [`crates/studio-mcp/src/schema.rs`](../crates/studio-mcp/src/schema.rs) (`1,722` prod L): `list_tools` (`L16–1047`), reusable schema builders (`L1049–1722`).
- [`crates/studio-desktop/src/controller.rs`](../crates/studio-desktop/src/controller.rs) (`13,551` prod L + `14,920` test L): index constants/enums (`L1–350`), buses/mixer (`L3089–3400`, `L11162–11400`), sounds/composites (`L3400–4690`), `SmartLoop` (`L4693–5570`), snapshots/banks (`L5575–5825`), events (`L5829–6475`), `musicFSM` (`L6475–7650`), filters/explorer (`L7850–8485`), `navigate_to_diagnostic` (`L8487–8867`), rename/pickers (`L8870–10166`), RTPC (`L10167–11160`), HiDPI SDF canvas & curve preview (`L11857–12650`), audition (`L12900–13725`), tests (`L13726–28471`).
- [`crates/studio-desktop/src/main.rs`](../crates/studio-desktop/src/main.rs) (`4,560` prod L): `UiStructuralFocusState` (`L40–203`), `sync_state_to_ui` (`L204–1084`), `pull_forms_from_ui` (`L1086–1298`), `sync_filtered_lists_to_ui` (`L1300–1628`), audition/RTPC sync (`L1630–1980`), native dialog thread flows (`L1980–2260`), `fn main()` callback wiring (`L2261–4559`).

### 3.3 `dead-code-cleanup` (Audit-Only — Zero Deletions in M12.0)

**`repowise dead-code` results:**
- `--min-confidence 0.4`: **`0` findings** (`0` cleanup-candidate lines).
- `--min-confidence 0.0`: **`0` findings** (`0` cleanup-candidate lines; `39` dynamic hint edges added).
- **Documented Rust limitation in `repowise`:** *“Judged for Rust: unreachable files, unused exports, zombie packages. Not judged: methods, fields, constants, type aliases, items in files declared with `mod` and exports of entry-point files; other private symbols unless `--include-internals` (never Rust).”*

**Programmatic cross-workspace supplement (investigate-only candidates, NOT safe for blind deletion):**

1. **Zero-reference public library API symbols (`5` items — retain in zero-API-change M12):**
   - [`operations::SmartLoopSoundUpsertInput`](../crates/studio-core/src/operations.rs#L516) (`pub type` compatibility alias)
   - [`SequencerPpqn::ALLOWED_VALUES`](../crates/studio-core/src/scenegrid/model.rs#L840) (`pub const`)
   - [`McpToolDispatcher::with_core`](../crates/studio-mcp/src/dispatcher.rs#L49) (`pub const fn`)
   - [`McpToolDispatcher::core_mut`](../crates/studio-mcp/src/dispatcher.rs#L64) (`pub const fn`)
   - [`McpStdioServer::dispatcher_mut`](../crates/studio-mcp/src/server.rs#L46) (`pub const fn`)
2. **Test-only public API symbols compiled in production (`19` items — retain for external/test compatibility):**
   - 12 legacy M1 `StudioCore` methods (`488` combined test refs; UI/MCP now use `upsert_*_from_input`): `add_bus` (`L328`, 101 refs), `update_bus` (`L345`, 6), `add_sound` (`L489`, 119), `update_sound` (`L510`, 23), `add_bank` (`L734`, 50), `update_bank` (`L755`, 6), `add_snapshot` (`L889`, 29), `update_snapshot` (`L910`, 3), `add_event` (`L1026`, 33), `update_event` (`L1047`, 2), `add_wav_asset` (`L1548`, 61), `update_wav_asset` (`L1564`, 5).
   - 5 `model.rs` builders: `from_samples` (`L986`, 25 refs), `with_delay` (`L2280`, 12), `with_probability` (`L2286`, 10), `with_condition` (`L2292`, 3), `with_tags` (`L2298`, 7).
   - `ValidationReport::has_code_for_entity` ([`validation.rs:219`](../crates/studio-core/src/scenegrid/validation.rs#L219), 34 refs).
   - `McpStdioServer::is_initialized` ([`server.rs:51`](../crates/studio-mcp/src/server.rs#L51), 1 ref).
3. **Private dead items in `controller.rs`:** **`0`** (already enforced by `rustc`).
4. **Over-exposed `pub` visibility inside binary-only `studio-desktop` (`584` items — verified P2 tightening candidate):**
   - `controller.rs`: `517` `pub` items
   - `dialogs.rs`: `38` `pub` items
   - `audio.rs`: `29` `pub` items
   - **`74` of these `584` items have `0` references outside their own file** in both production and tests (safe candidates for `pub` → `pub(crate)` or private per `proj-pub-crate-internal`).
5. **Cross-file duplicated helpers:**
   - `strip_windows_verbatim_prefix`: duplicated between [`crates/studio-mcp/src/boundary.rs:257`](../crates/studio-mcp/src/boundary.rs#L257) and [`crates/studio-desktop/src/controller.rs:12710`](../crates/studio-desktop/src/controller.rs#L12710) (could share a small helper in `studio-core` or keep documented).
   - `parse_fmt_chunk` & `format_chunk_id`: parallel implementations in [`crates/studio-core/src/scenegrid/wav.rs`](../crates/studio-core/src/scenegrid/wav.rs#L220) and [`crates/studio-desktop/src/audio.rs`](../crates/studio-desktop/src/audio.rs#L219) — **intentional format divergence** (export validation rejects IEEE float WAVs; local audition supports PCM + 32-bit IEEE float), so keep separate unless extracting only low-level header framing.

### 3.4 `pre-modification-check`

Batch `repowise risk --format json` across the 12 primary files (plus `global_hotspots`):

| File | Hotspot | Dependents | Risk type | Trend | Co-change (total / top partners) | Fixes (6m) | `test_gap` | Bus factor |
|---|---:|---:|---|---|---|---:|:---:|---:|
| [`controller.rs`](../crates/studio-desktop/src/controller.rs) | **1.000** | 1 | `bug-prone` | increasing | 25 (`main.rs` 0.674, `main.slint` 0.651, `types.slint` 0.605) | **3** (13d ago) | `true`* | 1 |
| [`main.rs`](../crates/studio-desktop/src/main.rs) | **0.989** | 0 | `churn-heavy` | increasing | 23 (`controller.rs` 0.967, `main.slint` 0.867, `types.slint` 0.833) | **1** (13d ago) | `true`* | 1 |
| [`studio-core/src/lib.rs`](../crates/studio-core/src/lib.rs) | **0.979** | **28** | `churn-heavy` | increasing | 25 (`controller.rs` 0.731, `operations.rs` 0.692, `export.rs` 0.577) | 0 | `false` | 1 |
| [`validation.rs`](../crates/studio-core/src/scenegrid/validation.rs) | **0.968** | **25** | `churn-heavy` | increasing | 25 (`lib.rs` 0.867, `model.rs` 0.867, `controller.rs` 0.800) | 0 | `false` | 1 |
| [`model.rs`](../crates/studio-core/src/scenegrid/model.rs) | **0.958** | **33** | `churn-heavy` | increasing | 25 (`export.rs` 0.933, `lib.rs` 0.867, `validation.rs` 0.867) | 0 | `false` | 1 |
| [`export.rs`](../crates/studio-core/src/scenegrid/export.rs) | **0.926** | 3 | `churn-heavy` | increasing | 25 (`lib.rs` 0.938, `model.rs` 0.875, `controller.rs` 0.812) | 0 | `false` | 1 |
| [`dialogs.rs`](../crates/studio-desktop/src/dialogs.rs) | **0.916** | — | global hotspot | — | — | **2** (16d ago) | — | 1 |
| [`schema.rs`](../crates/studio-mcp/src/schema.rs) | **0.905** | 4 | `churn-heavy` | increasing | 23 (`mcp/lib.rs` 0.900, `dispatcher.rs` 0.800, `core/lib.rs` 0.700) | 0 | `false` | 1 |
| [`operations.rs`](../crates/studio-core/src/operations.rs) | 0.884 | **29** | `churn-heavy` | increasing | 25 (`lib.rs` 1.000, `controller.rs` 0.778, `export.rs` 0.722) | 0 | `false` | 1 |
| [`dispatcher.rs`](../crates/studio-mcp/src/dispatcher.rs) | 0.874 | 4 | `churn-heavy` | increasing | 21 (`schema.rs` 1.000, `mcp/lib.rs` 1.000, `core/lib.rs` 0.875) | 0 | `false` | 1 |
| [`studio-mcp/src/lib.rs`](../crates/studio-mcp/src/lib.rs) | 0.863 | 2 | `churn-heavy` | increasing | 25 (`core/lib.rs` 0.833, `schema.rs` 0.750, `dispatcher.rs` 0.667) | 0 | `false` | 1 |
| [`audio.rs`](../crates/studio-desktop/src/audio.rs) | 0.853 | 2 | `churn-heavy` | increasing | 6 (`controller.rs` 1.000, `main.rs` 0.667, `main.slint` 0.667) | 0 | `true`* | 1 |
| [`ui/main.slint`](../crates/studio-desktop/ui/main.slint) | history-only | — | history tier | increasing | 31 commits (last 2026-12-28) | — | — | 1 |

*\*`test_gap: true` reflects that `controller.rs`, `main.rs`, and `audio.rs` keep their tests in inline `#[cfg(test)] mod tests` rather than external `tests/` files — `controller.rs` alone has `142` unit tests.*

**Mandatory pre-modification warnings:**
- **Bus factor `1` across the entire repository** (sole maintainer: `Igor Zabrodin`).
- **`> 10` direct dependents (highest API blast radius):** `model.rs` (`33`), `operations.rs` (`29`), `studio-core/src/lib.rs` (`28`), and `validation.rs` (`25`). Any decomposition **must** preserve exact `pub use` re-exports at their existing module paths.
- **`> 90th percentile` & bug-fix pressure:** `controller.rs` (`1.000`, `bug-prone`, 3 recent fixes in `existing_snapshot_bus_override`, `save_snapshot_bus_override`, `smart_loop_timeline_view`), `main.rs` (`0.989`, fix in `from_app_state`), and `dialogs.rs` (`0.916`, 2 fixes).
- **Tight UI co-change cluster:** `controller.rs` ↔ `main.rs` (`conf=0.967`) ↔ `ui/main.slint` (`conf=0.867`) ↔ `ui/types.slint` (`conf=0.833`). Keep `M12.4` strictly zero-renaming across `ui/types.slint`.

---

## 4. `rust-skills` & `cargo-modernize` Idiomatic Rust and Safety Audit

### 4.1 Panic, Real-Time Audio & `unsafe` Hygiene

#### Real-Time Audio Thread Audit — [`crates/studio-desktop/src/audio.rs`](../crates/studio-desktop/src/audio.rs)

**Positive invariants already holding:** zero blocking `.lock()` calls inside `render_f32` (uses `try_lock()`), fixed-size `[Option<ActiveVoice>; 16]` voice pool (`MAX_ACTIVE_VOICES = 16`), atomic `master_volume_bits` and `current_frame`, and explicit `stream.pause()` + `drop(stream)` WASAPI teardown before TLS destruction.

**Verified P0 RT violations to eliminate in `M12.1`:**
- **RT-1 — Heap allocation on audio callback (`build_typed_stream`, [`audio.rs:1924-1929`](../crates/studio-desktop/src/audio.rs#L1924)):** `if scratch.len() < data.len() { scratch.resize(data.len(), 0.0); }` allocates if the host requests a buffer larger than `4096` samples. **Fix:** pre-size scratch to `max(4096, max_expected_buffer)` and process in fixed chunks `data.chunks_mut(scratch.len())`.
- **RT-2 — `String` clone/drop under `try_lock` (`set_active_region_telemetry`, [`audio.rs:809-814`](../crates/studio-desktop/src/audio.rs#L809); `clear_pending_lock_free`, [`audio.rs:800-806`](../crates/studio-desktop/src/audio.rs#L800)):** Clones and drops heap-allocated `String` region IDs on the RT thread. **Fix:** replace string telemetry on the hot path with compact `Copy` `RegionToken(u32)` / generation IDs mapped back to strings on the UI thread.
- **RT-3 — `Option<String>` drops on RT thread:** `PlaybackRegion`, `QueuedTransitionCommand`, and `BridgeFollowup` hold owned `Option<String>` fields dropped when voices retire or transitions finish inside `render_f32`. **Fix:** store `region_token: Option<u32>` inside RT structs and drop string-bearing commands only on the UI thread (or a pre-allocated ring/trash slot).
- **RT-4 — `.expect()` in `render_f32` ([`audio.rs:1267`](../crates/studio-desktop/src/audio.rs#L1267)):** `self.scheduled_transition.take().expect("checked Some above")`. **Fix:** restructure as `if let Some(cmd) = self.scheduled_transition.take() { ... }` or `take_if` (MSRV-safe pattern).

#### `unsafe` FFI Hygiene — [`crates/studio-desktop/src/dialogs.rs`](../crates/studio-desktop/src/dialogs.rs)

- **`38 / 38` production `unsafe` sites lack `// SAFETY:` comments** (`unsafe-safety-comment`).
- Includes 3 `std::mem::zeroed::<OPENFILENAMEW>()` sites (`L515`, `L542`, `L576`) plus Win32/COM calls (`GetOpenFileNameW`, `CommDlgExtendedError`, `IsWindow`, `IsWindowVisible`, `GetActiveWindow`, `GetForegroundWindow`, `GetWindowThreadProcessId`, `CoInitializeEx`, `CoUninitialize`, `CoCreateInstance`, `IFileSaveDialog::*`, `IFileOpenDialog::*`, `GetDisplayName`, `CoTaskMemFree`).
- **Fix in `M12.1`:** add concise `// SAFETY:` comments above every `unsafe` block documenting pointer validity, null-termination, COM apartment lifetime, and `DropGuard` cleanup.

#### Complete Production Panic-Family Inventory (`30` sites total)

- **`.unwrap()`:** `0`
- **`panic!()`:** `0`
- **`todo!()` / `unimplemented!()`:** `0`
- **`.expect()`:** `27`
  - [`crates/studio-core/src/lib.rs`](../crates/studio-core/src/lib.rs) (`17` sites): `L133, L161, L201, L215, L242, L401, L567, L811, L971, L1104, L1215, L2269, L2273, L2474, L2478, L2777, L3399` — all check-then-unwrap patterns (`err-expect-bugs-only`; convert to `let ... else` / `get_mut(...).ok_or(...)` when touching each module in `M12.2`).
  - [`crates/studio-core/src/scenegrid/export.rs`](../crates/studio-core/src/scenegrid/export.rs) (`8` sites): `L750, L2056, L2074, L2095, L2113, L2134` (validated invariants) and `L2442, L2449` (`serde_json::to_string_pretty`).
  - [`crates/studio-desktop/src/audio.rs:1267`](../crates/studio-desktop/src/audio.rs#L1267) (RT-4 — fix in `M12.1`).
  - [`crates/studio-desktop/src/controller.rs:2162`](../crates/studio-desktop/src/controller.rs#L2162) (`new project always produces a valid snapshot view`).
- **`unreachable!()`:** `3`
  - [`crates/studio-desktop/src/controller.rs:6106`](../crates/studio-desktop/src/controller.rs#L6106) (exhaustive match on typed enum eliminates it).
  - [`crates/studio-desktop/src/dialogs.rs:1222, 1696`](../crates/studio-desktop/src/dialogs.rs#L1222) (`parse_osascript_multi_file_output` / Linux equivalent — replace with explicit error return or typed non-selected enum).

#### Unchecked Indexing (`106` prod sites) & `as` Casts (`249` prod sites)

- **Unchecked indexing counts:** `controller.rs` (`47`), `audio.rs` (`33` — notably `decode_wav_to_pcm` header slices, `voices[slot]` accesses, `scratch[..data.len()]`, `output[offset..offset + dev_ch]`), `dialogs.rs` (`7`), `wav.rs` (`5`), `validation.rs` (`4`), `studio-core/src/lib.rs` (`3`), `boundary.rs` (`3`), `model.rs` (`2`), `export.rs` (`1`), `studio-mcp/src/main.rs` (`1`). Apply `perf-iter-over-index` / `slice::get` / `as_chunks` during `M12.1` (`audio.rs`) and `M12.2`–`M12.4`.
- **`as` cast counts (`249` total):** `f64` (`74`), `u32` (`41`), `i32` (`40`), `f32` (`37`), `usize` (`31`), `u64` (`23`), `u16` (`1`), `u8` (`1`), `isize` (`1`). Concentrated in `controller.rs` (`105`), `audio.rs` (`90`), `main.rs` (`33`), `dialogs.rs` (`7`), `wav.rs` (`5`), `model.rs` (`4`), `export.rs` (`2`), `validation.rs` (`2`), `pcm.rs` (`1`). Apply `num-cast-try-from` on narrowing casts (especially `f64 → u64` / `usize → i32` / `u64 → u32`).

### 4.2 Ownership, Allocations & API Ergonomics

- **`own-slice-over-vec`:** **`0` violations** across all 3 crates.
- **Clone / formatting density (production):**

| File | `.clone()` | `format!()` | `.to_string()` |
|---|---:|---:|---:|
| `crates/studio-desktop/src/controller.rs` | 232 | 412 | 364 |
| `crates/studio-core/src/scenegrid/validation.rs` | 1 | 577 | 0 |
| `crates/studio-core/src/lib.rs` | 96 | 164 | 223 |
| `crates/studio-desktop/src/main.rs` | 196 | 14 | 19 |
| `crates/studio-core/src/scenegrid/export.rs` | 95 | 60 | 31 |
| `crates/studio-desktop/src/dialogs.rs` | 1 | 49 | 20 |
| `crates/studio-desktop/src/audio.rs` | 5 | 24 | 22 |

- **Identified hot-path allocations:**
  1. **30 FPS audition tick** (`main.rs:1637` `sync_audition_only_to_ui` → `controller.rs` `audition_status` → `audio.rs` `PlaybackSharedState::snapshot`): acquires 2 `Mutex<Option<String>>` locks and allocates 4–6 `String`s every `33 ms`. Fixed by the `RegionToken(u32)` change in `M12.1`.
  2. **RTPC curve rasterization** (`controller.rs:12165` `render_rtpc_curve_rgba` + `main.rs:1730` `SharedPixelBuffer::clone_from_slice`): allocates a new `LinearCanvas`, `min_dist: Vec<f32>`, and RGBA buffer on every hover/scrub probe move (`mem-reuse-collections`). Fixed in `M12.4` via reusable scratch buffers inside `canvas.rs`.
- **Wide parameter lists (`> 6` non-self params — `10` functions):**
  - [`studio-core/src/lib.rs:3300`](../crates/studio-core/src/lib.rs#L3300) `preview_row_for` (`7` params, `2` bools — also carries the repo's only `#[allow(clippy::too_many_arguments)]` at `L3299`, violating `lint-expect-over-allow`)
  - [`validation.rs:544`](../crates/studio-core/src/scenegrid/validation.rs#L544) `validate_bus_filter` (`7`)
  - [`validation.rs:1495`](../crates/studio-core/src/scenegrid/validation.rs#L1495) `validate_composite_source_list` (`7`)
  - [`validation.rs:3124`](../crates/studio-core/src/scenegrid/validation.rs#L3124) `check_cross_bank_sources` (`7`)
  - [`validation.rs:3316`](../crates/studio-core/src/scenegrid/validation.rs#L3316) `validate_rtpc_bindings` (`7`)
  - [`validation.rs:3675`](../crates/studio-core/src/scenegrid/validation.rs#L3675) `dfs` (`8`, already uses `#[expect(..., reason = "...")]`)
  - [`validation.rs:4494`](../crates/studio-core/src/scenegrid/validation.rs#L4494) `validate_music_action_smart_loop_target` (`7`)
  - [`validation.rs:4757`](../crates/studio-core/src/scenegrid/validation.rs#L4757) `validate_music_fsm_edge` (`7`)
  - [`audio.rs:682`](../crates/studio-desktop/src/audio.rs#L682) `PlaybackRegion::from_smart_loop` (`7`)
  - [`controller.rs:12165`](../crates/studio-desktop/src/controller.rs#L12165) `render_rtpc_curve_rgba` (`10`, already uses `#[expect(..., reason = "...")]`)
- **Boolean-parameter traps (`>= 2` bool params — `2` functions):**
  - [`studio-core/src/lib.rs:3300`](../crates/studio-core/src/lib.rs#L3300) `preview_row_for` (`is_loop: bool, chunk_is_looping: bool`)
  - [`crates/studio-core/src/scenegrid/export.rs:2453`](../crates/studio-core/src/scenegrid/export.rs#L2453) `ts_barrel_index` (`emit_registry_augmentation: bool, has_rtpc_manifest: bool, has_music_fsm: bool`) → replace with `TsBarrelIndexOptions` struct.
- **Lint suppression audit:** `1` `#[allow(...)]` (`studio-core/src/lib.rs:3299` `#[allow(clippy::too_many_arguments)]`) vs. `2` `#[expect(..., reason = "...")]` (`validation.rs:3671`, `controller.rs:12161`).

### 4.3 Corroborating `cargo-modernize` Signals

- **Default scan (`cargo modernize --format compact`):** `0` sites in `0` rules; `1` justified inline keep (`export.rs:1642`: `// cargo-modernize: keep bool-ok-or`).
- **Opt-in rules (`--enable bool-toggle --enable size-of-prelude`):** `12` sites across `2` rules:
  - `bool-toggle` (since 1.100, `9` sites): `crates/studio-desktop/src/controller.rs:8060, 8070–8077` (`.toggle()` on `diagnostics_dock_expanded` & `explorer_*_expanded` booleans).
  - `size-of-prelude` (since 1.80, `3` sites): `crates/studio-desktop/src/dialogs.rs:516, 543, 577` (`std::mem::size_of::<OPENFILENAMEW>()` → `size_of::<OPENFILENAMEW>()`).

---

## 5. Per-Crate Prioritized Findings

### 5.1 `crates/studio-core`
- **P1:** Decompose `lib.rs` (`4,277` prod L, `1.00/10`, `28` dependents), `validation.rs` (`5,150` prod L, `1.00/10`, `25` dependents; `validate_events` 607L, `validate_smart_loop_sound` 523L), and `export.rs` (`2,520` prod L, `2.93/10`; `normalize_project_config` 456L, `plan_wav_package_export` 442L) while keeping `pub use` re-exports intact.
- **P1 (optional/defer):** Keep `model.rs` (`6.84/10`, `33` dependents) flat during `M12.2` unless a sub-module split adds clear readability without churning callers.
- **P2:** Replace `#[allow(clippy::too_many_arguments)]` on `preview_row_for` (`lib.rs:3299`) with a parameter struct; convert `ts_barrel_index` (`export.rs:2453`) 3-bool signature into `TsBarrelIndexOptions`; replace the `17` check-then-`.expect()` sites in `lib.rs` with `let ... else` / `ok_or`; introduce a `SnapshotCycleCtx` struct for `validation.rs:3675` `dfs` and context structs for the 6 other 7-param validation helpers.

### 5.2 `crates/studio-mcp`
- **P1:** Split `dispatcher.rs` `call_tool` (`748L`, CCN `70`, `4.54/10`) by domain (`project`, `mixer`, `sounds`, `events`, `rtpc`, `music`, `export`, `args`).
- **P1:** Split `schema.rs` `list_tools` (`1,032L`, `7.57/10`) into domain builders while guaranteeing byte-identical `tools/list` output across all `60` tools.
- **P2:** Document the `3` zero-reference public API methods (`with_core`, `core_mut`, `dispatcher_mut`) or keep intentionally for embedding; note `strip_windows_verbatim_prefix` duplication with `studio-desktop`.

### 5.3 `crates/studio-desktop` (Rust + `.slint`)
- **P0:** Fix `audio.rs` RT-1..RT-4 (pre-sized fixed chunking in `build_typed_stream`, `RegionToken(u32)` telemetry/RT structs, remove `render_f32:1267` `.expect()`).
- **P0:** Add `// SAFETY:` comments to all `38` `unsafe` blocks/lines in `dialogs.rs`.
- **P1:** Split `audio.rs` (`render_f32` `398L`, CCN `72`, `4.63/10`) into focused sub-modules (`decode`, `grid`, `cursor`, `backend`).
- **P1:** Extract `14,920` inline test lines out of `controller.rs` into `controller/tests/`; extract shared 1:1 HiDPI linear-light SDF canvas into `canvas.rs`; decompose `controller.rs` (`13,551` prod L, `77` fields, `1.00/10`) into domain sub-modules.
- **P1:** Decompose `main.rs` (`4,560` prod L, `2,299L` `fn main()`, `1.00/10`) into `ui_bridge/`.
- **P1:** Extract inline tab editors out of `ui/main.slint` (`4,836L`) with zero changes to `ui/types.slint` callback/property names.
- **P2:** Tighten `pub` → `pub(crate)` / private across binary-only `studio-desktop` (`584` `pub` items, `74` with zero cross-file refs); remove `unreachable!()` at `controller.rs:6106`, `dialogs.rs:1222`, and `dialogs.rs:1696`; add reusable scratch buffers in `canvas.rs` for RTPC curve hover updates; apply `bool-toggle` (`9` sites in `controller.rs`) and `size-of-prelude` (`3` sites in `dialogs.rs`).

---

## 6. Preparation & Extension Seams for Milestone 13

- **`M13.1` — Diagnostics Spotlight (all `116` `DiagnosticCode` routes):**
  - Extracting `controller/diagnostics.rs` (moving the `381L` `navigate_to_diagnostic` out of the `28K`-line monolith) creates a clean location for an exhaustive typed `DiagnosticTargetSection` / `SpotlightTarget` route table covering all `116` codes across all `10` `EntityType`s.
  - Splitting `ui/main.slint` into per-tab `.slint` editors provides clean component-level section anchors and fading spotlight highlight frames without editing a `4,836L` file.
- **`M13.2` — Visual Music FSM Node Graph (`Graph | Cards`):**
  - Extracting `crates/studio-desktop/src/canvas.rs` (1:1 HiDPI linear-light `LinearCanvas`, `srgb_rgb_to_linear`, `smoothstep_aa`, and distance-to-segment SDF helpers currently buried in `controller.rs:11900–12325`) lets `M13.2` render crisp AA bezier edges/arrows with the exact same renderer used by the RTPC curve editor.
  - Isolating `controller/music_fsm.rs` provides a clean seam for a dedicated pure-Rust `music_fsm_layout.rs` layered DAG layout engine (cyclic & disconnected graphs) feeding [`ui/music_fsm_editor.slint`](../crates/studio-desktop/ui/music_fsm_editor.slint).

---

## 7. Explicit Non-Goals & Refactoring Invariants

Every `M12.1`–`M12.4` step **must** satisfy all invariants below:

1. **Zero behavioral changes** across domain mutations (`62/62` undo/redo), all `116` diagnostics, Safe Rename, audition DSP semantics, and desktop UX.
2. **Zero byte-level export changes** across all `6` golden fixtures (`minimal-valid`, `multi-bus-basic`, `m3-mixing-and-events`, `m6-composite-sounds`, `m7-rtpc-and-curves`, `m8-music-and-smartloop`) in Combined JSON, Split JSON, TS Barrel, and opt-in `SceneGridRegistry` modes.
3. **Zero MCP contract changes** — `tools/list` output across all `60` tools remains byte-identical.
4. **Zero `Cargo.toml` / `Cargo.lock` dependency, MSRV (`1.100.1`), or Edition (`2024`) changes.**
5. **Zero edits** to `.claude/CLAUDE.md` or sibling `../scenegrid-console`.
6. **Zero test regressions** — all `321` tests, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo build --workspace`, `cargo modernize --diff --format compact`, `slint-viewer --check`, and `compat-verify` remain green at every step.

---

## 8. Recommended `M12.1`–`M12.4` Micro-Step Sequence

Four lean, crate-isolated steps ordered by safety risk first, then blast radius:

| Step | Crate | Scope & Target Module Tree | Blast Radius (`pre-modification-check`) | Verification Gate |
|---|---|---|---|---|
| **`M12.1`** | `studio-desktop` (P0) | **`audio/`:** `audio/{mod,decode,grid,cursor,backend}.rs` — fix RT-1..RT-4 (`scratch` fixed chunking, `RegionToken(u32)`, remove `render_f32:1267` `.expect()`), split `render_f32` (CCN `72`). **`dialogs.rs`:** add `38` `// SAFETY:` comments, remove `unreachable!()` (`L1222, L1696`), apply `size-of-prelude` (`L516, L543, L577`), tighten `pub` → `pub(crate)`. | Low direct dependents (`audio.rs`: 2; `dialogs.rs`: internal); `dialogs.rs` had 2 recent fixes, so keep behavioral changes strictly zero. | `cargo test -p scenegrid-studio`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo build --workspace`, `cargo modernize --diff --format compact`, Windows manual audio & clean-exit smoke check. |
| **`M12.2`** | `studio-core` (P1) | **`core/`:** `core/{mod,lifecycle,buses,sounds,banks_snapshots,events,rtpc,music,rename,views}.rs` (re-exported via `lib.rs`). **`scenegrid/validation/`:** `validation/{mod,diagnostics,buses_snapshots,sounds,smart_loop,rtpc,events,music_fsm,cycles}.rs`. **`scenegrid/export/`:** `export/{mod,dto,normalize,planner,writer,ts_barrel}.rs`. Fix `preview_row_for` `#[allow]` & `ts_barrel_index` 3-bool struct; convert `lib.rs` check-then-`.expect()` sites. Keep `model.rs` flat (33 dependents) unless justified. | **High** (`lib.rs`: 28, `validation.rs`: 25, `export.rs`: 3, `operations.rs`: 29). Preserve **exact** `pub use` paths so `studio-mcp`, `studio-desktop`, and all 23 integration test suites compile untouched. | `cargo test -p studio-core`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo modernize --diff --format compact`, `verify.mjs --console-dir ../scenegrid-console --fail-on-warnings` + fresh Combined/Split `--package-dir` + `tsc --noEmit --strict` (zero byte drift across all 6 golden fixtures). |
| **`M12.3`** | `studio-mcp` (P1) | **`dispatcher/`:** `dispatcher/{mod,project,mixer,sounds,events,rtpc,music,export,args}.rs`. **`schema/`:** `schema/{mod,common,mixer,sounds,events,rtpc,music,project_export}.rs`. Keep all `60` tools and Draft-07 schema ordering byte-identical. | Low (`dispatcher.rs`: 4, `schema.rs`: 4). On Windows, if `target\debug\studio-mcp.exe` is locked by a live host, verify with a temporary `--target-dir` under `%TEMP%` and delete it afterward. | `cargo test -p studio-mcp` (all `46` tests incl. `mcp_stdio_e2e` & proptests), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo modernize --diff --format compact`, byte-identical `tools/list` snapshot check. |
| **`M12.4`** | `studio-desktop` (P1 + M13 seams) | **(a)** Extract `14,920L` inline `controller.rs` tests into `controller/tests/` + extract shared **`canvas.rs`** (with reusable scratch buffers; **M13.2 seam**). **(b)** Split `controller.rs` into `controller/{mod,state,project_io,buses_mixer,sounds,smart_loop,banks_snapshots,events,rtpc,music_fsm,diagnostics,audition,pickers,rename}.rs` (**M13.1 seam** in `diagnostics.rs`; **M13.2 seam** in `music_fsm.rs`), tighten `pub` → `pub(crate)`/private, apply `9` `bool-toggle` sites, remove `controller.rs:6106` `unreachable!()`. **(c)** Split `main.rs` into `ui_bridge/{mod,sync,forms,lists,audition,rtpc,dialogs_flow,callbacks/}.rs`. **(d)** Extract `ui/main.slint` inline tabs into `buses_editor.slint`, `sounds_editor.slint`, `banks_editor.slint`, `snapshots_editor.slint`, `events_editor.slint`, `rtpc_params_editor.slint`, `assets_editor.slint`, `export_editor.slint` (zero `ui/types.slint` callback/property renames). | **Highest churn cluster** (`controller.rs` 1.000 / 3 fixes, `main.rs` 0.989 / 1 fix, `main.slint` 31 commits). Land sub-phases `(a)` → `(b)` → `(c)` → `(d)` as separate green commits/PRs. | Full `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (`321+`), `cargo build --workspace`, `cargo modernize --diff --format compact`, `slint-viewer --check` (with `-L lucide=...`), Windows GUI smoke pass. |
