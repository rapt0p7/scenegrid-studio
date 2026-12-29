# Changelog

All notable changes to **SceneGrid Studio** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-29

Initial public release of **SceneGrid Studio** (`scenegrid-studio` + `studio-mcp`), targeting **SceneGrid Console `0.4.0`** (`rapt0p7/scenegrid-console` commit `5792402dde290faf7961af23237f1aff69117c25`).

### Added

#### Authoring Core & Console `0.4.0` (`5792402d`) Compatibility (`studio-core`)

- **Complete direct-WAV authoring model** across all 9 domains:
  - **Buses:** explicit numeric `gain`, acyclic `sends`, 8-type biquad `filter` + `reverb`, `sidechain.enabled`, and inline `rtpc` bindings.
  - **All 6 Sound kinds:** `Leaf`, `Container` (`random`, `random_no_repeat`, `sequence`, weighted sources, volume/pitch ranges), `Layered` (required single bank, 4-field `ILayerConfig`, leaf-only `src`), `Switch` (`switchGroup`, `switches`, optional `busId`, `defaultSwitch`, `hysteresis`), `Scatterer` (bus-less, `spawnRate`, `scatterDistance`, `maxPolyphony`, typed `sync` targeting `SmartLoop`), and `SmartLoop` (1:1 WAV ownership, 4-element `[startSample, endSample, preEntry, tail]` region tuples, `bpm`, `beatsPerBar`, `crossfade`, `magnets`, and Studio-only `transition_regions` / `is_transition` role metadata).
  - **Banks & Snapshots:** single-bank membership rules for loadable sounds, snapshot bus `gain`, `filter` (`Inherit` / `Clear` / `Set`), `sends` (`Set` / `Remove`), and inline `rtpc` overrides.
  - **RTPC Parameters & Curves:** global `rtpcManifest` (`default_value`, `attack`, `release`, up to `1024` params, omitted when empty), inline `rtpc` bindings (`gameParam`, `curve`, `sendTargetBus`, `smoothing`), `Preset` (`linear`, `logarithmic`, `exponential`, `s-curve`) and `Point2D[]` curves, and pure-Rust `evaluate_rtpc_curve`.
  - **Sequencer & Music FSM:** Combined-only `sequencer.ppqn` (`96 | 192 | 480 | 960`), `musicFSM` (`initialState`, `globalEdges`, `states`, `edges[].syncRule`, `activeSnapshot`, `transitionRegionName`, `stingerId`), and all 5 `QuantizeType` variants.
  - **Events:** all **16** `EventAction` variants (`play`, `stop`, `pause`, `resume`, `set_mixer_state`, `add_mixer_modifier`, `remove_mixer_modifier`, `trigger_event`, `load_bank`, `unload_bank`, `cancel_pending`, `set_rtpc`, `start_loop`, `stop_loop`, `music_transition`, `play_stinger`) with `delay`, `probability`, `tags`, and action-level `condition` (`6` operators, `value`, optional `hysteresis`).
- **Preflight diagnostics & WAV inspection:** `116` typed `DiagnosticCode` variants across `10` `EntityType`s (including Console `0.4.0` quirk warnings and `MultiplicativeVetoesRule` parity), pure-Rust RIFF/WAVE integer PCM parser (8/16/24/32-bit PCM & `WAVE_FORMAT_EXTENSIBLE`), single-dot stem checks, and decoded 32-bit float PCM MiB calculation.
- **Deterministic packaging & atomic export:** dry-run planning plus transactional staging/commit across **Combined JSON**, **Split JSON**, **ES / TypeScript Barrel**, opt-in 5-key `SceneGridRegistry` module augmentation (`emit_registry_augmentation`), and optional `@scene-grid/cli` hand-off (`aliases.json`).
- **Atomic Safe Rename & bounded Undo/Redo:** reference-preserving rename across all domains (`rename_bus`, `rename_sound`, `rename_bank`, `rename_snapshot`, `rename_event`, `rename_rtpc`, `rename_smart_loop_region`, `rename_music_state`) and bounded Undo/Redo covering all `62/62` `StudioCore` mutating operations.
- **Metadata separation & backward compatibility:** Studio-only fields (`studio_format_version`, `target_console_version`, `target_console_commit`, local paths, `transition_regions`) remain strictly inside `.studio.json` and are never emitted into runtime payloads; legacy `0.3.0` `.studio.json` files load, validate, and export losslessly.

#### Desktop Authoring App (`scenegrid-studio`)

- **Native dark DAW Slint 1.19 workspace:** 3-pane layout with collapsible `ProjectExplorer`, contextual workspace tabs across all 9 domains (`Ctrl+1`–`Ctrl+9`), collapsible `DiagnosticsDock`, bundled `Medeo` fonts (SIL OFL 1.1), and native Lucide vector icons.
- **Visual Mixer Console (`Ctrl+M`):** horizontally scrollable vertical bus channel strips with interactive faders, dB/linear readouts, unity reset, `FX` / `SC` / `OVR` / `RTPC` badges, and **Live Snapshot Preview**.
- **Visual RTPC Curve Editor:** reusable inline RTPC bindings across Buses, Snapshots, and Sounds with `Preset` and `Point2D[]` editing, hover probe powered by `evaluate_rtpc_curve`, and 1:1 HiDPI linear-light anti-aliased rendering.
- **SmartLoop Visual Region Timeline & Music FSM Node Graph:** region timeline strip with beat-grid ruler, `TRN` transition-region markers, role-filtered region pickers, and an interactive layered **Music FSM** node graph (`Graph` | `Cards` toggle) with pan, zoom controls, `Fit`, and scroll-wheel zoom-to-cursor.
- **Stage 1 Local Audio Auditioning:** `cpal`-backed local WAV and `SmartLoop` playback with equal-power quantized crossfading, transport bar (`Space` shortcut), volume slider, and clean stream teardown on exit.
- **Workflow & Diagnostics UX:** **Diagnostics Spotlight** with exhaustive `116`-code field routing, auto-scroll, and dismissible callout pill; Multi-WAV Batch Import via cross-platform native dialogs; `Reload from Disk` (`Ctrl+R`) with unsaved-changes guard; and copyable **MCP Client Config** JSON snippet with automatic sibling `studio-mcp` binary resolution.

#### Active MCP Server (`studio-mcp`)

- **Zero-extra-crate stdio JSON-RPC 2.0 server:** pure Rust (`serde` / `serde_json` only; zero Slint or audio dependencies) supporting MCP protocol versions `2025-03-26` and `2024-11-05`.
- **60 deterministic tools:** full authoring, safe rename, undo/redo, preflight, and export parity with `studio-core`, enforced through `WorkspaceBoundary` path containment with byte-identical export parity.

#### Release Packaging & Distribution

- Automated 3-platform GitHub Actions release workflow (`.github/workflows/release.yml`) producing:
  - `scenegrid-studio-v0.1.0-x86_64-pc-windows-msvc.zip`
  - `scenegrid-studio-v0.1.0-x86_64-unknown-linux-gnu.tar.gz`
  - `scenegrid-studio-v0.1.0-aarch64-apple-darwin.tar.gz`
  - `SHA256SUMS.txt`
- Each archive places `scenegrid-studio` and `studio-mcp` side-by-side for out-of-the-box sibling MCP binary discovery, and includes `README.md`, `CHANGELOG.md`, `LICENSE` (MIT), and `THIRD-PARTY-LICENSES/Medeo-OFL.txt` (SIL OFL 1.1).

### Known Limitations (`0.1.0`)

- **Post-`0.1.0` features:** Stage 2 Live Preview Bridge to `@scene-grid/engine` and chunked `.ogg` streaming / FFmpeg codec ladders are not included in `0.1.0`.
- **Platform verification status:** Interactive desktop GUI, native file/folder dialogs, and audible auditioning were verified manually on Windows. Linux and macOS automated builds and headless test suites are verified in CI, while interactive GUI, native-dialog, and audible verification on Linux and macOS remain manual/accepted limitations.
