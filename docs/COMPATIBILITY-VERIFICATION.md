# External SceneGrid Compatibility Verification

SceneGrid Studio keeps pure-Rust builds and `cargo test` free of JavaScript/Node.js dependencies. Upstream compatibility against [`rapt0p7/scenegrid-console`](https://github.com/rapt0p7/scenegrid-console) is verified via the separate external harness in [`tools/compat-verify/`](../tools/compat-verify/verify.mjs), pinned to commit:

- **Pinned commit SHA:** `5792402dde290faf7961af23237f1aff69117c25`
- **Target `@scene-grid/engine` version:** `0.4.0`

## What the External Harness Checks

For each positive fixture (`minimal-valid`, `multi-bus-basic`, `m3-mixing-and-events`, `m6-composite-sounds`, `m7-rtpc-and-curves`, and `m8-music-and-smartloop`, in both **Combined JSON** and **reassembled Split JSON** forms):

1. Verifies the `--console-dir` checkout is at commit `5792402dde290faf7961af23237f1aff69117c25` (unless `--allow-unpinned` is passed).
2. Validates the payload against the upstream Draft-07 JSON Schema at `<console-dir>/packages/mcp-server/generated/schema.json` via `ajv` (loaded from `tools/compat-verify/node_modules` or resolved automatically from `--console-dir/node_modules`).
3. Executes `@scene-grid/engine`'s `ConsistencyChecker.validate(payload, { isReturnWithReport: true })`.
4. Reports schema pass/fail, error count, and warning count, exiting non-zero on schema failures, engine validation errors, or (with `--fail-on-warnings`) any warnings.
5. When `--package-dir <path>` is provided, additionally validates a real exported **Combined JSON** (`scenegrid.config.json`) or **Split JSON** package on disk and checks that every asset file referenced in `manifest[*].url` exists under that directory. *(Note: `--package-dir` reassembles Split JSON from the exported JSON files—including `rtpc-manifest.json` and `music-fsm.json` when present—with `{}`, so optional top-level runtime scalars `sequencer`, `ramQuotaMb`, `globalVoiceLimit`, and `seed`—which Split JSON omits by contract—are only verified in Combined JSON packages.)*

### Milestone 7 Golden, Negative & Warning Fixtures

- **Golden fixture:** `crates/studio-core/tests/fixtures/m7-rtpc-and-curves/` validates with 0 errors and 0 warnings across Combined JSON, Split JSON (8 files including `rtpc-manifest.json`), and TS Barrel (9 files including `RTPCManifest.ts` and opt-in `SceneGridRegistry['GameParamIds']`).
- **Negative error fixtures (`crates/studio-core/tests/fixtures/invalid-cases/`):**
  - `invalid-rtpc-manifest.studio.json` — `RTPCManifestRule` / identifier errors (empty parameter key, negative `attack` and `release`).
  - `invalid-rtpc-curves.studio.json` — `RTPCRule` & Studio guard errors (`< 2` points, duplicate `x`, preset `minX >= maxX`, negative `smoothing`, missing/forbidden `sendTargetBus`, unknown `gameParam`, `UnsupportedRtpcTarget` on `SoundKind::Layered`).
  - `invalid-rtpc-events.studio.json` — unknown `set_rtpc.param`, unknown `condition.param`, negative `condition.hysteresis`, and undeclared `Switch.switchGroup` with non-empty `rtpc_manifest`.
- **Warning-only fixtures (`crates/studio-core/tests/fixtures/invalid-cases/`, 0 errors):**
  - `rtpc-multiplicative-veto-warnings.studio.json` — triggers both `MultiplicativeVetoesRule` warnings (`RtpcBusBaseGainBelowUnity` `[Orchestration Rule]` and `RtpcMultiplicativeVeto` `[Multiplicative Veto]`).
  - `rtpc-runtime-quirk-warnings.studio.json` — triggers all 5 Console `0.4.0` (`5792402d`) RTPC quirk warnings (`BusRtpcNoopTargetQuirk`, `BusRtpcSendLevelWithoutStaticSendQuirk`, `ScattererUnusedRtpcQuirk`, `SoundRtpcUnsupportedTargetQuirk`, `SoundRtpcPanWithoutPannerQuirk`).

### Milestone 8 Golden, Negative & Warning Fixtures

- **Golden fixture:** `crates/studio-core/tests/fixtures/m8-music-and-smartloop/` validates with 0 errors and 0 warnings across Combined JSON (including Combined-only `sequencer.ppqn: 480` and `musicFSM`), Split JSON (9 files including `rtpc-manifest.json` and `music-fsm.json`, with no `sequencer.json`), and TS Barrel (10 files including `RTPCManifest.ts`, `MusicFSM.ts`, and exact 5-key `SceneGridRegistry` augmentation without `MusicStateIds`, with no `Sequencer.ts`). The `music_theme` `SmartLoop` uses a 44,100 Hz PCM16 WAV (avoiding `SmartLoopSampleRateQuirk`), declares a 2-element bridge region in `.studio.json` to verify 4-element `[startSample, endSample, preEntry, tail]` tuple export, marks Studio-only `transition_regions: ["bridge"]` with zero export leak, and pairs `Scatterer.sync` with all 4 typed music event actions (`start_loop`, `stop_loop`, `music_transition`, `play_stinger`).
- **Negative error fixtures (`crates/studio-core/tests/fixtures/invalid-cases/`):**
  - `invalid-smart-loop.studio.json` — `SmartLoopRule`, `QuantizeRule`, `transition_regions`, and inline `rtpc` guard errors (14 errors, 0 warnings).
  - `invalid-scatterer-sync.studio.json` — `Scatterer.sync` `referenceTrackId` (non-`SmartLoop` / unknown) and `ExactPulse` errors (3 errors, 0 warnings).
  - `invalid-music-fsm.studio.json` — `MusicFSMRule` errors including unknown `initialState`, `MusicStateIdMismatch`, non-`SmartLoop` `soundId`, unknown regions/snapshot/target/stinger, invalid `syncRule`/`crossfadeDuration`, and unconditional RTPC condition errors with empty `rtpc_manifest: {}` (12 errors, 0 warnings).
  - `invalid-music-events.studio.json` — music event action errors across `start_loop`, `stop_loop`, `music_transition`, and `play_stinger` (11 errors, 0 warnings).
- **Warning-only fixture (`crates/studio-core/tests/fixtures/invalid-cases/`, 0 errors):**
  - `m8-music-quirks-and-role-warnings.studio.json` — triggers Studio `SmartLoopRegionRoleMismatch` and all Console `0.4.0` (`5792402d`) M8 quirk warnings (`SmartLoopSampleRateQuirk`, `SmartLoopMissingBpmQuirk`, `MusicFsmMultiSmartLoopQuirk`, `MusicFsmEmptyConditionsQuirk`, `MusicFsmHysteresisIgnoredQuirk`, `MusicFsmGlobalEdgeSelfRetriggerQuirk`, `StartLoopTaggedCancelPendingQuirk`, `MusicTransitionDeadBlendModeQuirk`, `MusicTransitionOptionsDefaultInterruptableQuirk`, `PlayStingerQuantizedTimingQuirk` — 0 errors, 11 warnings).

## Running Locally (Manual)

Prerequisites:
- Node.js 20+ (CI uses Node 22 matching Console `engines.node`) and npm
- A read-only clone of `rapt0p7/scenegrid-console` checked out at `5792402dde290faf7961af23237f1aff69117c25`

Steps:

```sh
# 1. Prepare upstream SceneGrid Console at the pinned SHA (read-only)
git clone https://github.com/rapt0p7/scenegrid-console.git ../scenegrid-console
git -C ../scenegrid-console checkout 5792402dde290faf7961af23237f1aff69117c25
npm --prefix ../scenegrid-console ci
npm --prefix ../scenegrid-console run build --workspace=@scene-grid/shared
npm --prefix ../scenegrid-console run build --workspace=@scene-grid/engine

# 2. Validate golden fixtures (verify.mjs resolves Ajv from ../scenegrid-console/node_modules automatically)
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings

# 3. Generate temporary real packages via studio-core exporter and validate them
cargo run --manifest-path tools/compat-verify/export-helper/Cargo.toml --locked -- /tmp/compat-exports
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/multi-bus-basic/combined
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/multi-bus-basic/split
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m3-mixing-and-events/combined
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m3-mixing-and-events/split
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m6-composite-sounds/combined
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m6-composite-sounds/split
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m7-rtpc-and-curves/combined
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m7-rtpc-and-curves/split
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m8-music-and-smartloop/combined
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m8-music-and-smartloop/split
```

*(If validating without `../scenegrid-console/node_modules` populated via `npm ci`, install harness `ajv` with `npm --prefix tools/compat-verify install --no-package-lock`.)*
*(Or set `SCENEGRID_CONSOLE_DIR=../scenegrid-console` instead of passing `--console-dir`.)*

### Type-Checking Generated ES / TypeScript Barrel Exports

Use SceneGrid Console's TypeScript compiler to type-check both standalone golden/exported barrels and opt-in `SceneGridRegistry`-augmented barrels (`ts-barrel-registry`):

```powershell
# Standalone golden fixture barrels + real exported standalone ES / TypeScript Barrel packages
# (m7-rtpc-and-curves and m8-music-and-smartloop expected/ts-barrel/index.ts enable emit_registry_augmentation, so check them via their per-fixture registry tsconfigs below)
& "..\scenegrid-console\node_modules\.bin\tsc.cmd" --noEmit --strict --target ES2022 --module ESNext --moduleResolution bundler --resolveJsonModule --skipLibCheck crates/studio-core/tests/fixtures/minimal-valid/expected/ts-barrel/index.ts crates/studio-core/tests/fixtures/multi-bus-basic/expected/ts-barrel/index.ts crates/studio-core/tests/fixtures/m3-mixing-and-events/expected/ts-barrel/index.ts crates/studio-core/tests/fixtures/m6-composite-sounds/expected/ts-barrel/index.ts path/to/ts-barrel/index.ts

# Opt-in SceneGridRegistry-augmented barrel (`emit_registry_augmentation: true`):
# Create a separate temporary tsconfig per fixture mapping "@scene-grid/engine" and "@scene-grid/shared"
# to ../scenegrid-console/packages/{engine,shared}/dist/src/index.d.ts (combining multiple augmented
# fixtures in one compilation triggers TS2717 on differing SoundIds/GameParamIds unions), then run:
& "..\scenegrid-console\node_modules\.bin\tsc.cmd" -p path/to/tsconfig.registry.m6-composite-sounds.json
& "..\scenegrid-console\node_modules\.bin\tsc.cmd" -p path/to/tsconfig.registry.m7-rtpc-and-curves.json
& "..\scenegrid-console\node_modules\.bin\tsc.cmd" -p path/to/tsconfig.registry.m8-music-and-smartloop.json
```

## Running in CI

[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) keeps Rust `fmt`, `check`, and `msrv` jobs pure-Rust and runs a separate `compat-verify` job (`ubuntu-latest`) that:

1. Checks out `rapt0p7/scenegrid-console` at the exact pinned commit SHA `5792402dde290faf7961af23237f1aff69117c25` into `.compat-upstream` and asserts `git -C .compat-upstream rev-parse HEAD` matches before running checks.
2. Runs `npm ci`, builds `@scene-grid/shared` and `@scene-grid/engine`, and verifies `packages/mcp-server/generated/schema.json` and `packages/engine/dist/engine.es.js`.
3. Runs `node tools/compat-verify/verify.mjs --console-dir .compat-upstream --fail-on-warnings` on all 6 golden fixtures (`minimal-valid`, `multi-bus-basic`, `m3-mixing-and-events`, `m6-composite-sounds`, `m7-rtpc-and-curves`, `m8-music-and-smartloop`).
4. Builds and runs [`tools/compat-verify/export-helper`](../tools/compat-verify/export-helper/src/main.rs) into `${RUNNER_TEMP}/compat-exports` and runs `verify.mjs --fail-on-warnings --package-dir` on the freshly exported Combined JSON and Split JSON packages for all 6 fixtures.
5. Prints `.compat-upstream/node_modules/.bin/tsc --version`, runs standalone `tsc --noEmit --strict` on the 4 standalone golden barrels (`minimal-valid`, `multi-bus-basic`, `m3-mixing-and-events`, `m6-composite-sounds`) and all 6 freshly generated standalone TypeScript barrels (including `m7-rtpc-and-curves/ts-barrel/index.ts` and `m8-music-and-smartloop/ts-barrel/index.ts`), and runs separate per-fixture `tsc -p` checks for each opt-in `SceneGridRegistry` barrel (`m3-mixing-and-events`, `m6-composite-sounds`, generated and golden `m7-rtpc-and-curves`, and generated and golden `m8-music-and-smartloop`) using `.compat-upstream`'s `@scene-grid/engine` and `@scene-grid/shared` declaration files.
6. Builds `studio-mcp` (`cargo build -p studio-mcp --bin studio-mcp --locked`), exports Combined JSON, Split JSON, standalone TS Barrel, and opt-in `SceneGridRegistry` TS Barrel packages for `m3-mixing-and-events`, `m6-composite-sounds`, `m7-rtpc-and-curves`, and `m8-music-and-smartloop` over stdio JSON-RPC 2.0, verifies `verify.mjs --fail-on-warnings --package-dir` on the MCP-exported Combined and Split packages, type-checks both MCP-exported TS barrels for each fixture with `tsc --noEmit --strict`, and asserts byte-for-byte parity of `m7-rtpc-and-curves` and `m8-music-and-smartloop` MCP exports against `expected/`.
