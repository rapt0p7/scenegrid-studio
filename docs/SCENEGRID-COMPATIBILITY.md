# SceneGrid Compatibility Contract Audit

> **Status:** Upstream contract audited and pinned at `5792402dde290faf7961af23237f1aff69117c25` (`@scene-grid/engine@0.4.0`, `@scene-grid/cli@0.4.0`; see Section 14 for the `0.3.0 → 0.4.0` upgrade audit).
> - **Implemented locally:** Milestone 1 `studio-core::scenegrid` model (`LocalPreflightOnly`), 41-code preflight validator, PCM WAV parser, transactional WAV package exporter (Combined JSON, Split JSON, ES/TypeScript Barrel + optional `aliases.json`), and Slint `1.19` desktop MVP (including snapshot bus-override removal and multi-action event data-loss protection; full multi-action event authoring remains deferred).
> - **Tested locally:** Pure-Rust unit, integration, WAV export, controller, and MCP-adapter tests (`cargo test --workspace`) plus workspace compilation (`cargo build --workspace`).
> - **Pinned Console verification:** Validated separately via [`tools/compat-verify/verify.mjs`](../tools/compat-verify/verify.mjs) (including `--package-dir` for real exported Combined/Split packages) and `tsc --noEmit` against the exact pinned Console commit `5792402dde290faf7961af23237f1aff69117c25` (never inferred from Rust tests, compilation, or unpinned runs).
> - **Not verified / open:** Interactive manual desktop GUI testing and automated CI compatibility verification in [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) remain open.

## 1. Audit Metadata & Scope

- **Reference repository:** [`rapt0p7/scenegrid-console`](https://github.com/rapt0p7/scenegrid-console) (`main` branch, read-only inspection)
- **Current inspected commit SHA:** [`7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`](https://github.com/rapt0p7/scenegrid-console/commit/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5) (`2026-11-29T14:08:08Z`, `fix(config): resolve music fsm, stream loop, and bus gain contract gaps`)
- **Delta since prior re-audit (`55d00dd1fea4523eec85ce3a2cd5d599a9c8643d`):**
  - `MusicFSMRule` now validates `IMusicTransitionEdge.syncRule` via `QuantizeRule` (`required: true`) on both `globalEdges` and state `edges` ([`MusicFSMRule.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Validation/Rules/MusicFSMRule.ts#L12-L107)).
  - `AudioBusSystem.getDefaultGain()` now returns `1` when `busConfig`, the bus entry, or `gain` is omitted, matching `AudioBus`, `MixerStateResolver`, and `GhostDuckingRule` ([`AudioBusSystem.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Infrastructure/busSystem/AudioBusSystem.ts#L92-L98)).
  - `@scene-grid/cli` chunked stream manifests (`generateChunkedStream`) now default `isLooping` to `false` instead of hardcoding `true`, and `aliases.json` supports optional `isLooping?: boolean` metadata per sound ([`stream.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/stream.ts#L17-L25); [`pipeline.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/pipeline.ts#L16-L24)).
- **Historical baseline audits (superseded reference only):** `a75b9fd7cdb618d686feeb6a0b1b3d954746c665` (initial 10-finding audit), `35b7348d91dc397251e7e4e6a5736a6ba2d4daf6` (first re-audit), and `55d00dd1fea4523eec85ce3a2cd5d599a9c8643d` (second re-audit).
- **Package versions at `7dfbcb35`:** `@scene-grid/engine@0.3.0`, `@scene-grid/cli@0.3.0` (monorepo pre-1.0)
- **Status labels used in this document:**
  - Evidence: **Confirmed** (implementation, validation rules, CLI, or tests), **Inferred** (types, schema, or examples without direct runtime test).
  - Finding / Decision verdicts: **Resolved**, **Still present**, **Partially resolved**, **Not a confirmed discrepancy**, **Requires product decision**, **Not applicable / superseded**.

---

## 2. Export Artifacts & Formats

**Confirmed:** `AudioEngine` does not read a single monolithic project file from disk. Host applications instantiate `new AudioEngine(config: IAudioEngineConfig)` in JavaScript/TypeScript ([`AudioEngine.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Application/AudioEngine.ts#L254-L256); [`examples/main.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/examples/main.ts#L32-L44)).

Observed on-disk artifacts at `7dfbcb35`:

| Artifact | Format | Producer / Consumer | Purpose & Notes | Evidence |
|---|---|---|---|---|
| `sound-manifest.json` | JSON (`ISpriteSoundManifest`) | Emitted by `@scene-grid/cli` ([`pipeline.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/pipeline.ts)); passed as `config.manifest` | Maps `SoundId` keys to `{ url, priority?, isStream? }`. CLI emits `isStream: true` on chunk-routed streams and omits `priority` on ladder entries unless supplied via structured `aliases.json`. | **Confirmed** |
| `audio-sizes.json` | JSON (`Record<string, number>`) | Emitted by `@scene-grid/cli` (`pipeline.ts`); passed as `config.precalculatedSizes` | Maps pre-first-dot filename stem to uncompressed 32-bit float PCM size in MiB. | **Confirmed** |
| `<stem>[.<hash6>].json` | JSON (`IStreamManifest`) | Emitted by `@scene-grid/cli` ([`stream.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/stream.ts#L12-L25)); fetched by `BankManagerAdapter` | Stream chunk manifest (`{ isLooping, chunks: [{ url, trimStartSamples, durationSamples }] }`). `isLooping` defaults to `false` unless explicitly set to `true` via structured `aliases.json`. | **Confirmed** |
| `<stem>_NNN[.<hash6>].ogg` | Ogg Vorbis audio chunks | Emitted by `@scene-grid/cli` (`stream.ts`); fetched by `ChunkedLoader` | 5-second logical chunks (`libvorbis`, `-q:a 4`, `0.25s` overlap padding). | **Confirmed** |
| Preloaded audio files (`.wav`, `.webm`, `.mp3`, `.ogg`, `.m4a`) | Audio binary files | CLI accepts `.wav`, `.mp3`, `.ogg`, `.flac`, `.aiff`, `.m4a` and emits `[.webm, .mp3, .m4a]` codec ladders ([`ladder.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/ladder.ts)); `AudioBufferLoader` decodes all five extensions (`mimeMap`) | Single URL or candidate URL array referenced from `manifest[soundId].url`. | **Confirmed** |
| `aliases.json` | JSON (`AliasMap`) | Optional CLI input (`init-aliases` / `--aliases`, [`pipeline.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/pipeline.ts#L16-L24)) | Maps logical `SoundId` keys to physical file basenames (`string`) or `{ file: string, priority?: 'high' \| 'low', isLooping?: boolean }` at CLI build time; **not** read by `AudioEngine`. | **Confirmed** |
| Domain config modules (`Buses`, `Snapshots`, `SoundMap`, `RTPCManifest`, `Events`, `BankManifest`, `MusicFSM`) | TS/JS modules (or JSON equivalents) | Authored in host project (`examples/audio-config/*.ts`, re-exported via `index.ts`); JSON example in `examples/verticalLayeringSnapshot.json` | All config fields except `loaderOptions.customValidator` are JSON-serializable ([`schema.json`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/mcp-server/generated/schema.json)). Host/Studio assembles and passes them to `new AudioEngine(config)`. | **Confirmed** |

---

## 3. Configuration Entities, Required Data, Relationships & Evidence

Primary sources inspected at `7dfbcb35`:
- [`IAudioEngineConfig.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Application/Ports/IAudioEngineConfig.ts#L11-L30) & [`MinimalRuntimeConfig.test.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Application/__tests__/MinimalRuntimeConfig.test.ts#L126-L170)
- [`ISoundConfig.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts), [`IBankConfig.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Configuration/Ports/IBankConfig.ts), [`ISpriteSoundManifest.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Configuration/Ports/ISpriteSoundManifest.ts), `ISoundMap.ts`, `IStreamManifest.ts`, `IEventConfig.ts`, `IRTPCConfig.ts`, `IMusicFSMConfig.ts`, `IAudioBufferLoaderOptions.ts`
- `packages/engine/src/Domain/BusSystem/Ports/` (`IBuses.ts`, `IFilter.ts`), `Domain/Mixer/Ports/` (`ISnapshots.ts`, `IMixerTransitionEngine.ts`), `Kernel/RTPC/Ports/IRTPCManifest.ts`
- `packages/shared/src/Types/` (`Condition.ts`, `Musical.ts`), `packages/shared/src/Math/MathCurve.ts`
- [`ConsistencyChecker.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Validation/ConsistencyChecker.ts), `Domain/Validation/Rules/*.ts`, and [`schema.json`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/mcp-server/generated/schema.json)

| Entity / Section | Required Data & Defaults | Relationships | Evidence Status |
|---|---|---|---|
| **Top-level `IAudioEngineConfig`** | Required: `manifest`, `buses`, `snapshots` (`{}` valid), `soundMap`, `events` (`{}` valid), `banks`. Optional: `rtpcManifest`, `musicFSM`, `globalVoiceLimit` (default `32`), `seed` (default `Date.now()`), `ramQuotaMb` (`Number.MAX_SAFE_INTEGER` in `AudioEngine`/`ValidationContext`; `50` in `RamQuotaRule`/`AudioBufferLoader`), `precalculatedSizes`, `sequencer.ppqn` (`96 \| 192 \| 480 \| 960`), `remoteSyncUri`, `loaderOptions`. | Root payload passed to `new AudioEngine(config)` and `ConsistencyChecker.validate(config)`. | **Confirmed** (`IAudioEngineConfig.ts`, `AudioEngine.ts`, `MinimalRuntimeConfig.test.ts`, `schema.json`) |
| **`manifest` (`ISpriteSoundManifest`)** | Dictionary `Record<SoundId, { url: string \| string[], priority?: 'high' \| 'low', isStream?: boolean }>`. Asset loading `priority` defaults to `'low'` (`BankManagerAdapter`, `pipeline.ts` self-check) and is separate from voice-stealing priority (`IVoiceConfig.priority`). | Keyed by canonical `SoundId`. Referenced by `BankManagerAdapter` during `loadBank()`, `RamQuotaRule`, and `OrphanManifestRule`. | **Confirmed** (`ISpriteSoundManifest.ts`, `BankManagerAdapter.ts`, `pipeline.ts`, `RamQuotaRule.ts`) |
| **`buses` (`IBuses`)** | At least 1 bus required (`BusesRule.ts`). Each `IBus`: optional `gain` (canonically defaults to `1` across `AudioBus`, `AudioBusSystem.getDefaultGain()`, `MixerStateResolver`, and `GhostDuckingRule`), `filter` (`type` required; biquad needs `frequency`; `'reverb'` has optional `reverbTime`/`reverbDecay`), `sends` (`Record<BusId, number>`), `rtpc`, `sidechain.enabled` (`boolean`). | Must form an acyclic graph (`RoutingCyclesRule`); `sends` and `rtpc.sendLevel.sendTargetBus` must reference existing buses. | **Confirmed** (`IBuses.ts`, `IFilter.ts`, `BusesRule.ts`, `RoutingCyclesRule.ts`, `AudioBusSystem.ts`, `AudioBus.ts`) |
| **`soundMap` — Leaf (`ISoundConfig`)** | `busId` required in TS, JSON Schema (`schema.json`, line 448), and `SoundMapRule`. `src` indirection removed. Optional: `isLoop`, `voice` (`priority`, `virtualization`), `variation` (`pitchVar`, `volumeVar`, `randomOffset`), `ducking` (`target`, `intensity`), `rtpc`, `tail`, `spatial` (`ISpatialConfig \| boolean`), `hasPanner`. | Canonical `SoundId` key matches `manifest` and `banks[].sounds` 1:1. `busId` -> `buses`; `ducking.target` -> `buses` with `sidechain.enabled: true`; `tail` -> `SoundId`; must belong to 1 bank (`BankSystemRule`). | **Confirmed** (`ISoundConfig.ts`, `SoundMapRule.ts`, `OrphanManifestRule.ts`, `schema.json`) |
| **`soundMap` — Container (`IContainerSoundConfig`)** | `isContainer: true`, `mode` (`'random' \| 'random_no_repeat' \| 'sequence'`), non-empty `sources` (`SoundId \| { id: SoundId, weight: number }`, `weight > 0`). Optional: `busId`, `volumeRange` (`[min, max]`), `pitchRange` (`[min, max]`). | `sources` -> `manifest`/`soundMap` (missing target is warning). Exempt from direct bank membership (`BankSystemRule`) and `busId` requirement (`SoundMapRule`). | **Confirmed** (`ISoundConfig.ts`, `ContainerSoundRule.ts`, `ContainerSourcesRule.ts`, `SoundMapRule.ts`) |
| **`soundMap` — Layered (`ILayeredSoundConfig`)** | `isLayered: true`, `busId` required in TS, schema, and `SoundMapRule`, `layers` array of `{ src: SoundId, delay: ms, volume: number, rate: number }`. | Each `layer.src` must exist in `manifest` or `soundMap` (`LayeredSoundRule`). Must be assigned to 1 bank (`BankSystemRule`). | **Confirmed** (`ISoundConfig.ts`, `LayeredSoundRule.ts`, `SoundMapRule.ts`, `BankSystemRule.ts`) |
| **`soundMap` — Switch (`ISwitchSoundConfig`)** | `isSwitch: true`, `switchGroup: GameParamId`, `switches: Record<string \| number, SoundId>`. Optional in TS, schema, and `SoundMapRule`: `busId` (omitted inherits child's effective bus; supplied overrides child bus), `defaultSwitch`, `hysteresis` (`>= 0`). | `switchGroup` -> `rtpcManifest` (when non-empty); `switches` / `defaultSwitch` -> `manifest`/`soundMap` (missing is warning). Exempt from bank assignment. | **Confirmed** (`ISoundConfig.ts`, `SoundMapRule.ts`, `SwitchSoundRule.ts`, `AudioRouter.ts`, `AudioRouter.test.ts`, `schema.json`) |
| **`soundMap` — Scatterer (`IScattererSoundConfig`)** | `isScatterer: true`, non-empty `sources`, `spawnRate: [minMs, maxMs]`. Excludes `busId` in TS (`Omit<IBaseSoundConfig, 'busId'>`) and schema; rejected by `SoundMapRule` if supplied. Optional: `scatterDistance: [min, max]`, `maxPolyphony > 0`, `sync: { quantize, referenceTrackId }`. | `sources` -> `manifest`/`soundMap`; spawned voices route via child sound configs (`AudioRouter.test.ts`); `sync.quantize` supports full `QuantizeType` (`QuantizeRule` + `ScattererOrchestrator`); `sync.referenceTrackId` -> `smartLoop`. Exempt from bank assignment. | **Confirmed** (`ISoundConfig.ts`, `SoundMapRule.ts`, `ScattererSoundRule.ts`, `ScattererOrchestrator.ts`, `AudioRouter.test.ts`, `schema.json`) |
| **`soundMap` — SmartLoop (`ISmartLoopSoundConfig`)** | `busId` required in TS, schema, and `SoundMapRule`; `smartLoop.regions` (`Record<RegionId, [startSample, endSample, preEntryMs?, tailMs?]>` with `start < end`). Optional: `bpm`, `beatsPerBar`, `crossfade`, `magnets[]` (`IMagnetConfig`, including `offsetMode?: 'None' \| 'Relative' \| 'Inverted'`). | Expected in `manifest` (`OrphanManifestRule`); must be assigned to 1 bank (`BankSystemRule`). `magnets[].condition.param` -> `rtpcManifest`. | **Confirmed** (`ISoundConfig.ts`, `SmartLoopRule.ts`, `SmartLoopTransitionPolicy.ts`, `SoundMapRule.ts`, `schema.json`) |
| **`banks` (`IBankManifest` / `IBankConfig`)** | `Record<string, { id?: BankId, sounds: SoundId[] }>`. Map key is authoritative; `id` is optional (`IBankConfig.ts`, line 11; `schema.json`, line 1728). Every non-container/scatterer/switch `soundMap` entry must belong to **exactly one** bank; bank sounds must exist in `soundMap` or `manifest`. | Partition of loadable `SoundId`s (`BankSystemRule.ts`). Loaded explicitly via `audio.banks.load(bankId)`. | **Confirmed** (`IBankConfig.ts`, `BankSystemRule.ts`, `BankManagerAdapter.ts`, `BankManifest.ts`, `schema.json`) |
| **`snapshots` (`ISnapshots`)** | Required top-level key (`{}` valid and tested at runtime). Each snapshot has optional `buses: Record<BusId, { gain?, filter?, sends?, rtpc? }>`. | Snapshot `buses` keys and `sends` targets must exist in global `buses` (`SnapshotsRule`). Checked for silent ducking (`GhostDuckingRule`) and RTPC scaling (`MultiplicativeVetoesRule`). | **Confirmed** (`ISnapshots.ts`, `IAudioEngineConfig.ts`, `MinimalRuntimeConfig.test.ts`, `SnapshotsRule.ts`) |
| **`events` (`IEventMap`)** | Required top-level key (`{}` valid and tested at runtime). Each event has `actions: EventAction[]` supporting 16 `type`s (`play`, `stop`, `pause`, `resume`, `set_rtpc`, `start_loop`, `stop_loop`, `music_transition`, `play_stinger`, `set_mixer_state`, `add_mixer_modifier`, `remove_mixer_modifier`, `trigger_event`, `load_bank`, `unload_bank`, `cancel_pending`). Common optional fields: `delay >= 0`, `probability` in `[0, 1]`, `condition`, `tags: string[]`. | `play`/`stop`/`pause`/`resume` warn if target missing; `set_rtpc` & `condition.param` -> `rtpcManifest`; `trigger_event` -> `events` (no self-loop); `load_bank`/`unload_bank` -> `banks`; `music_transition`/`play_stinger` `quantize` validated via `QuantizeRule`. | **Confirmed** (`IEventConfig.ts`, `EventsRule.ts`, `QuantizeRule.ts`, `MinimalRuntimeConfig.test.ts`) |
| **`rtpcManifest` (`IRTPCManifest`) & `IRTPCConfig`** | Optional global map `Record<GameParamId, { attack?, release?, defaultValue? }>` (default `attack`/`release` = `0`). Inline `rtpc` on buses/sounds/snapshots maps target (`gain \| filterFrequency \| pan \| pitch \| sendLevel`) to `{ gameParam, curve, sendTargetBus?, smoothing? }`. | `curve` is either `Point2D[]` (`length >= 2`) or preset `{ type: 'linear' \| 'logarithmic' \| 'exponential' \| 's-curve', minX, maxX, minY, maxY }`. `sendLevel` requires valid `sendTargetBus`. | **Confirmed** (`IRTPCManifest.ts`, `IRTPCConfig.ts`, `MathCurve.ts`, `RTPCRule.ts`, `AudioEngine.ts`) |
| **`musicFSM` (`IMusicFSMConfig`)** | Optional (`{}` ignored). Requires `initialState` (in `states`), `globalEdges[]`, `states: Record<MusicStateId, { id, soundId, sequencerRegion, activeSnapshot?, edges[] }>`. | `state.soundId` -> `smartLoop`; `sequencerRegion` & `edge.transitionRegionName` -> `smartLoop.regions`; `activeSnapshot` -> `snapshots`; `stingerId` -> `soundMap`; `conditions[].param` -> `rtpcManifest`; `edges[].syncRule` validated via `QuantizeRule`. | **Confirmed** (`IMusicFSMConfig.ts`, `MusicFSMRule.ts`, `MusicFSMRule.test.ts`, `ConsistencyChecker.test.ts`) |
| **`precalculatedSizes` (`audio-sizes.json`)** | Optional `Record<string, number>` (MiB). Falls back to `5.0` MB per asset if omitted or unmatched (`RamQuotaRule.ts`, `BankManagerAdapter.ts`). | Keys matched against pre-first-dot filename stem of `manifest[id].url`. Used for `RamQuotaRule` (`priority: 'high'`) and `AudioBufferLoader` LRU eviction. | **Confirmed** (`RamQuotaRule.ts`, `BankManagerAdapter.ts`, `AudioBufferLoader.ts`) |

---

## 4. WAV / Asset Path, URL Policy, and Bank/Manifest Behavior (Confirmed)

1. **Direct WAV & Multi-Codec Playback Support:**
   - `AudioBufferLoader` ([`AudioBufferLoader.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Infrastructure/loader/AudioBufferLoader.ts#L11-L20)) maps `webm`, `mp3`, `ogg`, `wav` (`audio/wav`), and `m4a`, fetches the resolved URL, and decodes via `AudioContext.decodeAudioData()`.
   - When `manifest[soundId].url` is an array of candidate URLs, `resolveFirstSupportedUrl()` iterates in array order, probes `audio.canPlayType(mime)`, and falls back to `url[0]` if none report support.
2. **URL Security Policy (`AudioUrlValidator.ts`):**
   - `validateAudioUrl()` allows relative URLs (no scheme and not starting with `//`, e.g., `assets/kick.wav` or `/assets/kick.wav`), `blob:`, and `data:audio/` / `data:application/octet-stream` by default.
   - `http:` / `https:` URLs targeting `localhost`, `127.0.0.1`, `::1`, or private IPv4/IPv6 ranges are blocked unless permitted via `loaderOptions.allowLoopback` / `loaderOptions.allowedDomains`.
3. **Stream vs. Buffer Routing (`BankManagerAdapter.ts`):**
   - `isStreamSound()` treats a manifest entry as a stream if `isStream === true` **or** if the primary URL matches `/\.json($|\?)/u`.
   - Stream entries are fetched as `IStreamManifest` JSON during `loadBank()` and decoded on demand by `ChunkedLoader` (4-chunk lookahead).
4. **PCM Weight Formula & Filename Keying:**
   - `calculatePCMSize()` ([`pcm.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/pcm.ts#L3-L8)) computes uncompressed 32-bit float PCM MiB as:
     $$\text{sizeMiB} = \frac{\text{durationSec} \times \text{channels} \times \text{sampleRate} \times 4}{1024 \times 1024}$$
   - Both `RamQuotaRule` and `BankManagerAdapter` derive the `precalculatedSizes` lookup key via `primaryUrl.split('/').pop().split('.')[0]` (substring before the **first dot** in the filename).
   - **Constraint for Studio exports:** Exported audio filenames must **not** contain extra `.` characters in their stem (e.g., `kick_01.wav`, not `kick.v1.wav`), or `precalculatedSizes` lookup will miss and fall back to `5.0` MB.
5. **CLI Input Directory, Alias Layout & Stream Loop Metadata (`@scene-grid/cli`):**
   - `processAssets()` and `prepareAliases()` scan `inputDir` non-recursively (`fs.readdirSync`, [`pipeline.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/pipeline.ts#L300)) for `.wav`, `.mp3`, `.ogg`, `.flac`, `.aiff`, `.m4a`. Subdirectories under `inputDir` are not traversed.
   - `aliases.json` supports shorthand string entries (`"<SoundId>": "<physicalBasenameWithoutExt>"`) and structured entries (`"<SoundId>": { "file": "<physicalBasenameWithoutExt>", "priority"?: "high" | "low", "isLooping"?: boolean }`, `parseAliasEntry`, lines 16–110).
   - For chunk-routed streams, `resolveStreamIsLooping()` (`pipeline.ts`, lines 174–188) defaults `isLooping` to `false` when omitted and throws an error if multiple aliases pointing to the same physical file specify conflicting `isLooping` values.
6. **Bank Loading Lifecycle:**
   - `AudioEngine.init()` does **not** load any bank automatically; host apps call `await audio.banks.load(bankId)`.
   - `unloadBank(bankId)` stops active playbacks for the bank's sounds (`allowTail: false`), purges pooled instances and cached buffers/stream manifests, and sets bank state to `'UNLOADED'`.

---

## 5. Validation, Loading Behavior & Discrepancy Re-Verification

### Runtime Validation & Available Commands

- `ConsistencyChecker.validate(config, options)` executes 12 top-level rules: `RoutingCyclesRule`, `BusesRule`, `SoundMapRule` (with 7 sub-rules), `SnapshotsRule`, `GhostDuckingRule`, `OrphanManifestRule`, `MultiplicativeVetoesRule`, `RTPCManifestRule`, `BankSystemRule`, `EventsRule`, `MusicFSMRule`, and `RamQuotaRule`, using `QuantizeRule` across `SmartLoopRule`, `EventsRule`, `ScattererSoundRule`, and `MusicFSMRule`.
- During `AudioEngine.init({ isStrictValidation })`: validation **errors** fail initialization (`Err(report.errors)`) when `isStrictValidation` is `true` (otherwise warn and continue); **warnings** never fail `init()`.
- **Available commands/tools in `scenegrid-console`:**
  - `ConsistencyChecker.validate(payload, { isReturnWithReport: true })` (`@scene-grid/engine`)
  - `@scene-grid/mcp-server` tools: `validate_configurations` and `get_schema`
  - `npm run generate-schema` (`scripts/generate-schema.mjs` -> `packages/mcp-server/generated/schema.json` & `schema.dereferenced.json`)
  - `scenegrid` CLI (`@scene-grid/cli`, requires `ffmpeg` and `ffprobe` on `PATH`; subcommands: default asset pipeline, `init-aliases`, `generate-schemas`)
  - `npm test` (`vitest run`)

### Historical Baseline Summary (Superseded Audits)

- Initial audit (`a75b9fd7`): identified 10 discrepancies across examples, types, validation rules, runtime behavior, and CLI output.
- First re-audit (`35b7348d`): 7 resolved (#1, #2, #4, #6, #7, #8, #9), 2 partially resolved (#5 stale `schema.json`, #10 switch/scatterer/leaf `busId`), 1 still present (#3 `AudioBusSystem.getDefaultGain()`).
- Second re-audit (`55d00dd1`): 9 resolved (#1, #2, #4, #5, #6, #7, #8, #9, #10), 1 still present (#3 `AudioBusSystem.getDefaultGain()`), plus `MusicFSMRule.syncRule` and CLI stream `isLooping` gaps open.

### Current Re-Verification of All Ten Findings at `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`

| # | Original Finding (`a75b9fd7` baseline) | Status at `7dfbcb35` | Verified Evidence Across Types, Runtime, Validation, CLI, Tests & Schema |
|---|---|---|---|
| 1 | `ducking.duration` in examples vs. declared/consumed ducking config | **Resolved** | [`examples/audio-config/SoundMap.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/examples/audio-config/SoundMap.ts#L16-L37) omits `duration`, matching [`IDuckingConfig`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts#L31-L34), `DuckingTargetRule.ts`, [`AudioRouter.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Router/AudioRouter.ts#L92-L94), `DuckingManager.ts`, and `schema.json`. |
| 2 | `smoothingMs` vs. `smoothing` | **Resolved** | [`examples/verticalLayeringSnapshot.json`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/examples/verticalLayeringSnapshot.json#L19-L34) uses `smoothing`, matching [`IRTPCConfig.smoothing`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Configuration/Ports/IRTPCConfig.ts#L21), `RTPCRule.ts` (lines 37–39), and `schema.json`. |
| 3 | Conflicting defaults for an omitted bus `gain` | **Resolved** *(updated from Still present at `55d00dd1`)* | [`AudioBusSystem.getDefaultGain()`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Infrastructure/busSystem/AudioBusSystem.ts#L92-L98) now returns `1` when `busConfig`, bus entry, or `gain` is missing, matching [`AudioBus.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Infrastructure/busSystem/AudioBus.ts#L98), [`MixerStateResolver.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Mixer/MixerStateResolver.ts#L14), and `GhostDuckingRule.ts` (line 32), verified in [`AudioBusSystem.test.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Infrastructure/busSystem/__tests__/AudioBusSystem.test.ts#L551-L585). |
| 4 | `QuantizeType` object forms vs. validation rules | **Resolved** | [`QuantizeRule.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Validation/Rules/QuantizeRule.ts#L1-L75) (+ `QuantizeRule.test.ts`) validates `'Immediate'`, `'NextBeat'`, `'NextBar'`, `NextGridDivision`, and `ExactPulse` across [`SmartLoopRule.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Validation/Rules/SmartLoopRule.ts#L72), [`EventsRule.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Validation/Rules/EventsRule.ts#L183-L215), [`ScattererSoundRule.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Validation/Rules/ScattererSoundRule.ts#L42), and now [`MusicFSMRule.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Validation/Rules/MusicFSMRule.ts#L107) (+ `MusicFSMRule.test.ts`, `ConsistencyChecker.test.ts`), matching `Sequencer.ts`, `ScattererOrchestrator.ts`, and `schema.json`. |
| 5 | `magnet.offsetMode` in validation vs. declared type & schema | **Resolved** | [`IMagnetConfig.offsetMode`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts#L67) is declared in TS, validated in `SmartLoopRule.ts` (lines 79–89), forwarded in [`SmartLoopTransitionPolicy.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Orchestration/SmartLoopTransitionPolicy.ts#L63) (+ tests), consumed in `Sequencer.ts` (lines 335–354), and present in [`schema.json`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/mcp-server/generated/schema.json#L588-L618). |
| 6 | `spatial` boolean in types vs. validation + `spatial.position` | **Resolved** | [`SpatialSettingsRule.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Validation/Rules/SpatialSettingsRule.ts#L10-L41) accepts `boolean` and `ISpatialConfig` (`panningModel` included) without `spatial.position` checks (+ `SpatialSettingsRule.test.ts`), matching `ISoundConfig.ts`, `SoundInstance.ts`, `NodeChain.ts`, `AudioNodeFactory.ts`, and `schema.json`. |
| 7 | CLI self-check payload & `precalculatedSizes` key | **Resolved** | [`pipeline.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/pipeline.ts#L242-L277) builds schema-valid `buses`, `banks`, `soundMap`, defaults ladder self-check priority to `'low'` (`value.priority ?? 'low'`, line 255), and keys `precalculatedSizes` via `extractAssetBasename` (lines 51–56), verified by [`selfCheck.test.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/__tests__/selfCheck.test.ts). |
| 8 | `isStream` in examples vs. CLI output & runtime detection | **Resolved** | [`pipeline.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/src/pipeline.ts#L222-L257) emits `isStream: true` on chunk-routed entries in `sound-manifest.json` and the self-check payload (+ `assembly.test.ts`), matching `ISpriteSoundManifest.ts`, `examples/audio-config/sound-manifest.json`, `BankManagerAdapter.isStreamSound()`, and `schema.json`. |
| 9 | `.webm` handling in `AudioBufferLoader` vs. CLI ladders | **Resolved** | [`AudioBufferLoader.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Infrastructure/loader/AudioBufferLoader.ts#L11-L20) maps `webm: 'audio/webm'` (+ [`AudioBufferLoader.test.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Infrastructure/loader/__tests__/AudioBufferLoader.test.ts#L136-L166)). |
| 10 | `busId` types vs. validation across sound types | **Resolved** | Leaf `ISoundConfig` ([`ISoundConfig.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts#L52-L58); `schema.json` line 448), `ISmartLoopSoundConfig`, and `ILayeredSoundConfig` require `busId` everywhere; `IContainerSoundConfig` and `ISwitchSoundConfig` (`ISoundConfig.ts`, lines 90–101; `schema.json` line 891) keep `busId` optional in types, [`SoundMapRule.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Validation/Rules/SoundMapRule.ts#L36-L49), and [`AudioRouter.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Router/AudioRouter.ts#L87-L90); `IScattererSoundConfig` (`ISoundConfig.ts`, lines 125–136; `schema.json` lines 893–980) excludes `busId` and `SoundMapRule` rejects it, matching [`examples/audio-config/SoundMap.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/examples/audio-config/SoundMap.ts#L41-L46), [`SoundMapRule.test.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Validation/Rules/__tests__/SoundMapRule.test.ts#L89-L170), and [`AudioRouter.test.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/engine/src/Domain/Router/__tests__/AudioRouter.test.ts). |

### Additional Fixes Explicitly Verified at `7dfbcb35`

1. **`MusicFSMRule` validating `IMusicTransitionEdge.syncRule` (`Resolved`):** `MusicFSMRule.ts` (lines 12, 107) validates `edge.syncRule` via `QuantizeRule` (`required: true`) for both `globalEdges` and state `edges`, verified by regression tests in `MusicFSMRule.test.ts` and `ConsistencyChecker.test.ts`.
2. **CLI per-sound stream `isLooping` metadata & default (`Resolved`):** `generateChunkedStream()` (`stream.ts`, lines 24, 98) defaults `isLooping` to `false`. `pipeline.ts` parses optional `isLooping?: boolean` from structured `aliases.json` entries (lines 21, 70–76, 174–188, 208–218), throws on conflicting `isLooping` values across aliases sharing one chunk-routed physical file, and documents the behavior in `packages/cli/README.md` (lines 59–79), verified in `pipeline.test.ts` (lines 164–183) and `assembly.test.ts`.
3. **Canonical omitted-bus-gain default (`Resolved`):** `AudioBusSystem.getDefaultGain()` (`AudioBusSystem.ts`, lines 92–98) returns `1` for missing config, bus, or `gain`, matching `AudioBus`, `MixerStateResolver`, and `GhostDuckingRule`, verified in `AudioBusSystem.test.ts` (lines 551–585).

---

## 6. Studio Product Decisions & Verified Console Alignment

> **Boundary note:** Studio product decisions below describe how SceneGrid Studio will package, track, and stage exports. They are intentionally separate from verified SceneGrid Console runtime contracts.

### Recorded Studio Product Decisions

1. **Compatibility tracking:** Studio will record its own project-format version and the target SceneGrid Console/engine version in Studio project metadata (and may record the exact Console commit SHA when needed for reproducibility). This metadata lives strictly outside SceneGrid runtime payloads; Studio will never add unrecognized fields to exported SceneGrid configurations.
2. **Explicit bus `gain`:** Studio exports an explicit numeric `gain` for every bus rather than relying on omitted-field defaults.
3. **Initial asset workflow & user-selectable packaging:**
   - Studio authors and exports canonical `.wav` assets (single-dot stems) and SceneGrid-compatible asset manifests (`sound-manifest.json`, `audio-sizes.json`).
   - `@scene-grid/cli` remains the optional production hand-off for transcoding/streaming (Studio does not bundle or implement FFmpeg).
   - Studio / host tooling owns combining CLI-generated asset artifacts with authored SceneGrid configuration across three user-selectable packaging modes (`AudioEngine` never auto-loads files from disk; host code passes the assembled `IAudioEngineConfig` into `new AudioEngine(config)`):
     1. **Combined JSON configuration:** Single JSON file matching `IAudioEngineConfig` (directly validatable by `ConsistencyChecker.validate()` and `validate_configurations`).
     2. **Split JSON configuration files:** Per-domain JSON files (`buses.json`, `snapshots.json`, `sound-map.json`, `events.json`, `banks.json`, `sound-manifest.json`, `audio-sizes.json`, optional `rtpc-manifest.json` / `music-fsm.json`) assembled by host code.
     3. **ES / TypeScript module or barrel export:** Typed/ES modules and barrel matching [`examples/audio-config/index.ts`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/examples/audio-config/index.ts) and `examples/main.ts` (`SceneGridRegistry` augmentation and Vite HMR), compiled by the host bundler/runtime.
4. **Feature staging:** Direct WAV authoring/export is the initial compatibility milestone. Interactive Music FSM authoring and chunked-stream authoring are later milestones and will only be described as supported once their complete runtime and validation contracts are verified.
5. **CLI `aliases.json` loop & priority metadata:** Downstream Studio should emit `"isLooping": true` in structured `aliases.json` entries for chunk-routed looping assets (leaving non-looping entries omitted or `false` to match CLI's `false` default), preserve per-sound `priority` (`'high' | 'low'`), and continue emitting explicit bus `gain` values.

### Verification of Console Contract Alignment (at `7dfbcb35`)

| Contract Area | Verification Status | Supporting Console Evidence (`7dfbcb35`) |
|---|---|---|
| `ISoundConfig.src` removed; canonical 1:1 `SoundId` across `soundMap`, `manifest`, `banks` | **Confirmed** | `src` removed from `ISoundConfig` (`ISoundConfig.ts`, lines 52–58), `schema.json` (lines 393–449), and `OrphanManifestRule.ts` (lines 44–46). |
| Empty `snapshots: {}` and `events: {}` at runtime | **Confirmed** | Documented in `IAudioEngineConfig.ts` (lines 14–19); verified end-to-end in `MinimalRuntimeConfig.test.ts` (lines 126–170). |
| `IBankConfig.id` optional; `IBankManifest` map key authoritative | **Confirmed** | `IBankConfig.ts` (lines 9–12), `schema.json` (lines 1714–1729, `"required": ["sounds"]`), `examples/audio-config/BankManifest.ts`. |
| `ISwitchSoundConfig.busId` optional (inherit child / override); `IScattererSoundConfig` disallows `busId` | **Confirmed** | `ISoundConfig.ts` (lines 90–101, 125–136), `schema.json` (lines 837–980), `SoundMapRule.ts` (lines 36–49), `AudioRouter.ts` (lines 87–90, 258–274, 363–408), `SoundMapRule.test.ts`, `AudioRouter.test.ts`. |
| Ladder/manifest `priority` defaults to `'low'`, separate from `IVoiceConfig.priority` | **Confirmed** | `ISpriteSoundManifest.ts` (lines 6–12), `IVoiceConfig` (`ISoundConfig.ts`, lines 42–46), `BankManagerAdapter.ts`, `pipeline.ts` (lines 16–110, 255), `selfCheck.test.ts`, `packages/cli/README.md`. |
| CLI emits asset artifacts/manifests only; Studio/host owns config assembly | **Confirmed** | [`packages/cli/README.md`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/cli/README.md#L83-L85) and `pipeline.ts` outputs. |
| Generated MCP schema (`schema.json`) consistent with `IAudioEngineConfig` ports | **Confirmed** | `packages/mcp-server/generated/schema.json` matches all `IAudioEngineConfig` TypeScript ports (`7dfbcb35` made no `IAudioEngineConfig` type changes). |
| Format-version tracking | **Confirmed (no upstream field) / Decided** | No `schemaVersion` exists in SceneGrid payloads or `schema.json`; handled via Studio Decision #1 (external Studio metadata). |

---

## 7. Versioning & Stability Assessment

- **Stability:** **Pre-1.0 / actively evolving.** `@scene-grid/engine` and `@scene-grid/cli` are at `0.3.0`.
- **Versioning:** There is **no** `schemaVersion` or manifest format version field in `IAudioEngineConfig`, `sound-manifest.json`, `audio-sizes.json`, `IStreamManifest`, or `schema.json`.
- **Schema vs. cross-entity validation:** `packages/mcp-server/generated/schema.json` matches the TypeScript configuration types at `7dfbcb35`, while `ConsistencyChecker` remains required for cross-entity invariants (unique bank membership, acyclic bus sends, `sidechain.enabled`, `ramQuotaMb`, etc.).

---

## 8. Unresolved Questions & Deferred-Milestone Notes

**Unresolved questions for Milestone 1:** **None.** All previously open questions (`ISoundConfig.src`, empty `snapshots`/`events`, `IBankConfig.id`, switch/scatterer `busId`, CLI `'low'` priority default and `isLooping` metadata, Studio/CLI merge boundary, omitted bus `gain` default, `MusicFSMRule.syncRule`, and compatibility version tracking) are resolved by `7dfbcb35` and the Studio decisions in Section 6.

**Deferred-milestone verification notes (non-blocking for Milestone 1, per Studio Decision #4):**
- **Chunked streaming (later milestone):** `resolveStreamIsLooping()` (`pipeline.ts`, lines 174–188) requires all aliases targeting the same chunk-routed physical file to agree on `isLooping`. If a future streaming workflow reuses one audio file as both looping and non-looping, separate physical files must be staged in the CLI `--input` directory (default `./raw-assets`).
- **Interactive Music FSM & RTPC authoring (later milestones):** Complete runtime contracts (e.g., `MusicConductor`, `SmartLoop` sample-rate/BPM handling, and RTPC curve evaluation/smoothing) have not yet been audited for authoring export and remain deferred until their dedicated milestones.

---

## 9. Recommended First Compatibility Milestone & Test Strategy

### Milestone 1: Direct WAV Authoring & Export

Target a strict, verified subset across all three user-selectable packaging modes:

- **Packaging modes over one canonical `studio-core::scenegrid` model:**
  1. Combined JSON (`scenegrid.config.json`)
  2. Split JSON files (`buses.json`, `snapshots.json`, `sound-map.json`, `events.json`, `banks.json`, `sound-manifest.json`, `audio-sizes.json`)
  3. ES/TypeScript barrel export (following `examples/audio-config/index.ts`)
  *(Studio project/target-version metadata is stored in Studio's own project file only, never inside SceneGrid payloads.)*
- **Asset & CLI hand-off outputs:**
  - Relative `.wav` files with single-dot stems (`assets/<stem>.wav`)
  - `sound-manifest.json`: `{ "<soundId>": { "url": "<baseUrl>/<stem>.wav", "priority": "high" | "low" } }` (default `'low'`, separate from `IVoiceConfig.priority`)
  - `audio-sizes.json`: `{ "<stem>": <32-bit float PCM MiB> }`
  - Optional `aliases.json` (`string` or `{ "file": "<stem>", "priority"?: ..., "isLooping"?: true }` for looping chunked assets) for `@scene-grid/cli` hand-off; pass Studio's flat exported `assets/` directory via `scenegrid --input <export-dir>/assets --aliases <export-dir>/aliases.json` (Studio does not duplicate WAVs into `raw-assets/`).
- **Supported entity subset:**
  - `buses`: `>= 1` bus, **explicit** numeric `gain`, optional acyclic `sends` (no `filter`, `rtpc`, or `sidechain` yet).
  - `soundMap`: leaf `ISoundConfig` entries only (`busId` required, canonical 1:1 `SoundId`, no `src`, optional `isLoop`, `variation`, `voice`).
  - `banks`: `>= 1` bank (`{ "sounds": [...] }`, with `IBankManifest` map key authoritative and optional `id` omitted or matching key), every leaf sound assigned to **exactly one** bank.
  - `snapshots`: `{}` (verified runtime-safe) or simple bus-gain snapshots (`gain` only).
  - `events`: `{}` (verified runtime-safe) or minimal `play` / `stop` actions targeting defined sounds.
- **Explicitly deferred to later milestones:** Bus filters/reverb/sidechain/ducking; Containers, Layered, Switch, and Scatterer sounds; `rtpcManifest` and RTPC curves; `smartLoop` and `musicFSM`; chunked stream authoring (`IStreamManifest`).

### Compatibility-Test Strategy & Initial Fixtures

1. **Layer 1 — Pure Rust Preflight & Golden Tests (`studio-core`):**
   - Mirror `ConsistencyChecker` Milestone 1 invariants (`>= 1` bus, acyclic sends, explicit bus `gain`, canonical 1:1 `SoundId`, single-bank membership, valid `busId`/`bank` references, PCM MiB formula, single-dot asset stem check).
   - Golden-test all three packaging formats (Combined JSON, Split JSON, TS/ES barrel) plus shorthand/structured `aliases.json` emission (including `"isLooping": true` on looping assets) and verify Studio version metadata is excluded from SceneGrid payloads.
2. **Layer 2 — Upstream Contract Verification Harness (External / CI Check):**
   - Validate exported JSON fixtures against pinned [`packages/mcp-server/generated/schema.json`](https://github.com/rapt0p7/scenegrid-console/blob/7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5/packages/mcp-server/generated/schema.json) (Draft-07) and `@scene-grid/engine`'s `ConsistencyChecker.validate(payload, { isReturnWithReport: true })` (pinned to `7dfbcb35`+), asserting zero errors and zero unexpected warnings.
3. **Initial Compatibility Fixtures:**
   - `minimal-valid`: 1 bus (`master`, `gain: 1.0`), 1 WAV sound, 1 bank (`main`: `{ "sounds": [...] }`), empty `snapshots: {}` and `events: {}` (matching `MinimalRuntimeConfig.test.ts`).
   - `multi-bus-basic`: 2 buses (`master`, `sfx` sending to `master`), 2 WAV sounds across 2 banks, 1 bus-gain snapshot, 1 `play`/`stop` event pair.
   - `invalid-cases` (negative tests): sound missing from all banks, sound duplicated in 2 banks, cyclic bus send (`A -> B -> A`), unknown `busId`, and high-priority RAM quota breach.

---

## 10. M3 Audited Contract (Pinned at `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`)

> **Audit scope:** Read-only inspection of `rapt0p7/scenegrid-console` at pinned commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5` (`@scene-grid/engine@0.3.0`) covering `packages/mcp-server/generated/schema.json` (Draft-07), `@scene-grid/engine` TypeScript ports/types, `ConsistencyChecker` rules, and runtime consumers prior to M3 Rust/Slint implementation.

### 10.1 Bus `filter` and `sidechain`

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/BusSystem/Ports/IBuses.ts`
- `packages/engine/src/Domain/BusSystem/Ports/IFilter.ts`
- `packages/engine/src/Infrastructure/types/IFilter.ts`
- `packages/mcp-server/generated/schema.json` (`IBus` L103–148, `IFilter` L149–158, `IBiquadConfig` L159–173, `AudioFilterType` L174–177, `IReverbConfig` L178–193)
- `packages/engine/src/Domain/Validation/Rules/BusesRule.ts`
- `packages/engine/src/Infrastructure/busSystem/AudioBus.ts`, `AudioBusSystem.ts`
- `packages/engine/src/Infrastructure/plugins/FiltersPlugin.ts`, `SidechainDucker.ts`
- `packages/engine/src/Domain/BusSystem/ValueObjects/filterEquals.ts`

**Draft-07 `schema.json` & TypeScript Port Constraints:**
- **`IBus.filter`** (optional, `$ref: #/definitions/IFilter` = `anyOf: [IBiquadConfig, IReverbConfig]`):
  - **`IBiquadConfig`:**
    - `type` (**required**, `string`): enum of 8 Web Audio biquad types — `"lowpass" | "highpass" | "bandpass" | "lowshelf" | "highshelf" | "peaking" | "notch" | "allpass"`.
    - `frequency` (**required**, `number`): no `minimum`/`maximum` in `schema.json`.
    - `Q` (optional, `number`): **uppercase `"Q"`** (not `"q"`), no `minimum`/`maximum` in `schema.json`.
    - **No `gain` field:** Domain `IBiquadConfig` (`Domain/BusSystem/Ports/IFilter.ts`) and `schema.json` do **not** declare a `gain` property (unlike `Infrastructure/types/IFilter.ts` `IFilterConfig` used for per-voice `NodeChain` filters). Studio must not emit `gain` on bus or snapshot filters.
  - **`IReverbConfig`:**
    - `type` (**required**, `string`, `const: "reverb"`).
    - `reverbTime` (optional, `number`): no `minimum`/`maximum` in `schema.json`.
    - `reverbDecay` (optional, `number`): no `minimum`/`maximum` in `schema.json`.
    - Domain `IReverbConfig` declares `frequency?: never` (omitted in `schema.json`); Studio must never emit `frequency` or `Q` on `reverb`.
- **`IBus.sidechain`** (optional, `object`):
  - Single property `enabled` (**required** when `sidechain` object is present, `boolean`).
  - No additional sidechain parameters (`attack`, `release`, `lookahead`, `threshold`, etc.) exist in `IBus` or `schema.json`.

**`ConsistencyChecker` (`BusesRule.ts`) — Errors vs. Warnings:**
- **Errors only** (zero warnings emitted by `BusesRule`):
  - When `busCfg.filter` is defined: asserts `filter` is `object` and `filter.type` is required `string`.
  - When `busCfg.sidechain` is defined: asserts `sidechain` is `object`; if `sidechain.enabled` is defined, asserts it is `boolean`.
- **Schema vs. `ConsistencyChecker` gaps:**
  - `BusesRule` does **not** check `filter.type` against the 9 enum values, does **not** require `frequency` on biquad filters, does **not** type/range-check `frequency`, `Q`, `reverbTime`, or `reverbDecay`, and does **not** reject `frequency` on `reverb`. Draft-07 `schema.json` enforces the enum and biquad `required: ["type", "frequency"]`, while neither enforces numeric bounds.
  - `BusesRule` accepts `sidechain: {}` (omitted `enabled`), whereas `schema.json` requires `"required": ["enabled"]`.
  - Neither `BusesRule` nor `DuckingTargetRule` warns if `sidechain: { enabled: true }` has no referencing sound.

**Runtime Defaults & Nuances:**
- `FiltersPlugin.createNode()` applies `type`, `frequency`, and `Q` (ignoring `gain`); omitted `Q` uses the browser's `BiquadFilterNode` default. For `'reverb'`, `reverbTime` defaults to `2` (seconds) and `reverbDecay` defaults to `2` (envelope exponent `(1 - n)^decay`). Because `generateImpulseResponse()` computes `length = sampleRate * duration` and calls `context.createBuffer(2, length, sampleRate)`, non-positive `reverbTime` (`<= 0`) will fail at runtime — Studio preflight should enforce finite numeric values with `frequency > 0` (e.g. `20..20_000` Hz warning/bounds), `Q > 0`, `reverbTime > 0`, and `reverbDecay > 0` (or `>= 0`).
- `AudioBus.applyFilterTarget()` clamps RTPC-modulated biquad `frequency` to `[20, 20_000]` Hz. `isFilterEqual()` (`filterEquals.ts`) compares only `(reverbTime, reverbDecay)` for `'reverb'` and `(frequency, Q)` for biquad types.
- `AudioBusSystem` treats omitted `sidechain` or `sidechain.enabled: false` identically (`Boolean(busConfig.sidechain?.enabled)`). When `enabled: true`, `createSidechain()` creates a `SidechainDucker` using internal constructor defaults (no config fields are forwarded from `IBus.sidechain`). Studio should omit `sidechain` when disabled (or emit `{ "enabled": true }` only when enabled) to keep M1/M2 outputs byte-identical.

---

### 10.2 Snapshot `filter` and `sends` Overrides + `GhostDuckingRule`

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Mixer/Ports/ISnapshots.ts`
- `packages/engine/src/Domain/Mixer/Ports/IMixerTransitionEngine.ts`
- `packages/mcp-server/generated/schema.json` (`ISnapshots` / `ISnapshot` / `MixerSnapshot` L284–354, `Sends` L355–360)
- `packages/engine/src/Domain/Validation/Rules/SnapshotsRule.ts`
- `packages/engine/src/Domain/Validation/Rules/GhostDuckingRule.ts`
- `packages/engine/src/Domain/Validation/Rules/RoutingCyclesRule.ts`
- `packages/engine/src/Domain/Mixer/MixerStateResolver.ts`, `MixerTransitionEngine.ts`, `MixerSnapshotManager.ts`
- `packages/shared/src/guards.ts`

**Draft-07 `schema.json` & TypeScript Port Constraints:**
- `MixerSnapshot = Partial<MixerState>`: top-level `buses` and `metadata` are optional. (`metadata: { snapshotId?, timestamp }` is runtime-stamped by `MixerSnapshotManager.activateSnapshot()` and must not be emitted in authored configs.)
- **Critical `schema.json` requirement on `snapshots.<snapshotId>.buses.<busId>`:**
  - `gain` (**required** in `schema.json` L338 `"required": ["gain"]`, `number`): because `MixerState.buses[BusId].gain` is non-optional (`Partial<MixerState>` is shallow), Draft-07 `schema.json` **requires** numeric `gain` on every snapshot bus entry even when overriding only `filter` or `sends`. Studio **must always emit explicit numeric `gain`** on every `snapshots.<id>.buses.<busId>` entry to pass Ajv `schema.json` validation.
  - `filter` (optional, `anyOf: [IFilter, { "type": "null" }]`):
    - omitted -> inherit base/lower-layer bus filter;
    - `IFilter` (`IBiquadConfig` or `IReverbConfig`) -> replace bus filter;
    - `null` -> explicitly clear/bypass the bus filter.
  - `sends` (optional, `$ref: #/definitions/Sends` = `Record<BusId, number | null>`, `additionalProperties: { "type": ["number", "null"] }`):
    - omitted -> inherit base/lower-layer sends;
    - `number` -> override/modulate send level to target bus;
    - `null` -> explicitly remove that send target.
  - No `minimum`/`maximum` bounds on `gain` or `sends` values in `schema.json`.

**`ConsistencyChecker` (`SnapshotsRule.ts` & `GhostDuckingRule.ts`) — Errors vs. Warnings:**
- **`SnapshotsRule` — Errors only** (zero warnings):
  - `busId` must exist in `config.buses` (error: `Snapshot "<id>" refers to unknown bus "<busId>"`).
  - `gain` is checked as optional `number` (`if (isDefined(busState.gain))`) — **more permissive than `schema.json`**, which requires `gain`.
  - `filter`: because `isDefined(null)` is `false` (`guards.ts`), `filter: null` passes without error; non-null `filter` only asserts `filter.type` is required `string` (does not check enum or biquad/reverb parameters).
  - `sends`: asserts `sends` is `object`; for each `[targetBus, sendGain]`, `assertOptionalType(..., 'number')` allows `null` (via `isAbsent(null) === true`) and verifies `targetBus` exists in `config.buses` (error: `Snapshot "<id>" bus "<busId>" sends to unknown bus "<targetBus>"`).
  - **Gaps in `SnapshotsRule` / `RoutingCyclesRule`:** Neither `SnapshotsRule` nor `RoutingCyclesRule` checks snapshot `sends` for **self-sends** (`busId === targetBus`) or **snapshot-introduced routing cycles** (`RoutingCyclesRule` inspects only `config.buses[*].sends`). Neither checks numeric gain bounds. Studio preflight should defensively reject snapshot self-sends and cycles in the effective bus+snapshot send graph.
- **`GhostDuckingRule` — Warnings only** (never errors; however, fails `verify.mjs --fail-on-warnings`):
  - Returns early if `snapshots`, `soundMap`, or `buses` is absent.
  - For each `[soundId, soundCfg]` in `soundMap` where `soundCfg` is a non-null object with defined `ducking` and a `busId` (`parentBusId`) present in `config.buses`:
    - Note: does **not** check whether `ducking.target` is defined/non-empty (even `ducking: {}` triggers the check).
    - For each `[snapshotId, snapshotCfg]` in `snapshots` where `snapshotCfg.buses` is defined (including empty `{}`):
      - Computes `logicalGain`: `snapshotCfg.buses[parentBusId].gain` if both the bus entry and its `gain` are defined, else `config.buses[parentBusId]?.gain ?? 1`.
      - If `logicalGain === 0` (strict equality to `0`), emits **warning**:
        `Ghost Ducking Risk: Sound "<soundId>" on bus "<parentBusId>" triggers ducking on [<targets>]. However, bus "<parentBusId>" has a logical gain of 0 in snapshot "<snapshotId>". This will cause silent ducking.`
  - **Diagnostic intent:** Sound voices tap sidechain triggers pre-bus (`NodeChain.sidechainTriggerNode`), so muting `parentBusId` (`gain: 0`) in a snapshot (or via base bus `gain: 0` when any snapshot has a `buses` object) silences the trigger sound on its bus while still ducking target buses.

**Runtime Nuances:**
- `MixerStateResolver.resolveBus()` multiplies `clamp(baseGain * patchGain, 0, 4)` across stacked mixer layers (defaulting omitted `patchGain` to `1`).
- `MixerStateResolver.resolveSends()` deletes targets set to `null`; for numeric `patchValue`, if `base[target]` is defined it **multiplies** `clamp(baseValue * patchValue, 0, 4)`, otherwise it sets `clamp(patchValue, 0, 4)`.
- `MixerStateResolver.resolveFilter()` returns `null` for `patch === null`, `patch` when defined, and `base ?? null` when omitted.

---

### 10.3 Leaf Sound `ducking`, `tail`, `spatial`, and `hasPanner`

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts`
- `packages/mcp-server/generated/schema.json` (`ISoundConfig` L392–448, `IDuckingConfig` L463–483, `ISpatialConfig` L500–521)
- `packages/engine/src/Domain/Validation/Rules/DuckingTargetRule.ts`, `SpatialSettingsRule.ts`, `SoundMapRule.ts`
- `packages/engine/src/Domain/Managers/DuckingManager.ts`, `Domain/Router/AudioRouter.ts`
- `packages/engine/src/Infrastructure/nodes/NodeChain.ts`, `AudioNodeFactory.ts`
- `packages/engine/src/Infrastructure/plugins/SidechainDucker.ts`
- `packages/engine/src/Application/AudioEngine.ts`, `Infrastructure/instance/SoundPoolManager.ts`

**1. `ducking` (`ISoundConfig.ducking?: IDuckingConfig`):**
- **Draft-07 `schema.json` (`IDuckingConfig` L463–483):** Both fields optional (no `required`):
  - `target`: `BusId | BusId[]` (`string` or `string[]`).
  - `intensity`: `number` (no `minimum`/`maximum` in `schema.json`).
- **`ConsistencyChecker` (`DuckingTargetRule.ts`) — Errors only** (zero warnings):
  - Asserts `ducking` is `object` when defined.
  - When `ducking.target` is defined, normalizes `string | string[]` and checks each target:
    - non-string -> error (`Sound "<id>" has non-string ducking target`);
    - unknown bus ID -> error (`Sound "<id>" has invalid ducking target "<target>"`);
    - target bus missing `sidechain` or `sidechain.enabled !== true` -> error (`Sound "<id>" targets bus "<target>" for ducking, but sidechain is not enabled on "<target>" bus.`).
  - Does **not** validate `ducking.intensity` type or bounds, does **not** reject empty `target: []` or omitted `target`, and **permits** a sound to duck its own `busId` (explicitly tested in `DuckingTargetRule.test.ts`).
- **Runtime defaults & nuances:**
  - `AudioRouter.applyConfigToPlayback()` triggers ducking only when `config.ducking?.target` is truthy and defaults `intensity` to `1` (`config.ducking.intensity ?? 1`).
  - **Upstream multi-target intensity nuance (`DuckingManager.ts` L24–30):** When `target` is an array of 2+ buses and `intensity` is a single number (the only schema-valid type), `DuckingManager.triggerDucking()` wraps `intensity` as `[intensity]` and indexes `intensityArray[index] ?? 1`, so `index >= 1` receives `1` instead of the authored `intensity`. Studio exports standard `IDuckingConfig` (`intensity?: number`), and should document this upstream runtime quirk rather than inventing an array-typed `intensity` (which would violate `schema.json`).

**2. `tail` (`ISoundConfig.tail?: SoundId`):**
- **Critical type finding:** On leaf sounds (`IBaseSoundConfig` / `ISoundConfig`), `tail` is **NOT** a numeric duration — it is an optional **`SoundId` string** (`"$ref": "#/definitions/SoundId"`, `schema.json` L424–426; example in `examples/audio-config/SoundMap.ts`: `tail: 'kickDrum2'`). *(Numeric tail durations belong exclusively to SmartLoop regions and `IMagnetConfig.tailDuration` in M6.)*
- **`ConsistencyChecker`:** **No validation rule** checks `ISoundConfig.tail` in `7dfbcb35` (neither type nor existence in `soundMap`/`manifest` nor self-reference).
- **Runtime behavior (`AudioRouter.ts` L206–221, L247–269):** When `stop(id, options)` runs with `options?.allowTail ?? true`, `spawnTailForPlayback()` calls `this.play(config.tail)` and copies the stopped voice's 3D panner position if present. If `config.tail` does not exist in `soundMap`, `AudioRouter.play()` logs a warning and drops it. Studio preflight should validate that `tail` (if set) references an existing defined sound (and guard against self-tail loops).

**3. `spatial` (`ISoundConfig.spatial?: ISpatialConfig | boolean`) and `hasPanner` (`ISoundConfig.hasPanner?: boolean`):**
- **Draft-07 `schema.json` (`ISoundConfig` L433–445, `ISpatialConfig` L500–521):**
  - `spatial` (optional): `boolean` or `ISpatialConfig` object.
  - `ISpatialConfig` (all fields optional, no `required`, no numeric bounds in `schema.json`):
    - `distanceModel`: `"exponential" | "inverse" | "linear"`.
    - `refDistance`: `number`.
    - `maxDistance`: `number`.
    - `rolloffFactor`: `number`.
    - `panningModel`: `"HRTF" | "equalpower"` (note uppercase `"HRTF"`).
  - `hasPanner` (optional): `boolean`.
- **`ConsistencyChecker` (`SpatialSettingsRule.ts`) — Errors only** (zero warnings):
  - Accepts absent `spatial`, `true`, `false`, or plain object; rejects arrays and other primitives with error (`Type Error at "soundMap.<id>.spatial": expected boolean or object, got <type>`).
  - Validates `distanceModel` against `['linear', 'inverse', 'exponential']` (error on invalid).
  - Validates `panningModel` against `['equalpower', 'HRTF']` (error on invalid).
  - Asserts `refDistance`, `maxDistance`, and `rolloffFactor` are optional `number`s (no numeric range or `refDistance <= maxDistance` check).
  - **`hasPanner` is NOT checked** by `SpatialSettingsRule` or `SoundMapRule` (only boolean-typed in `schema.json`), and **no error or warning** is emitted when both `spatial` (truthy) and `hasPanner: true` are set.
- **Runtime defaults, clamps & precedence (`NodeChain.ts` L37–43, L112–123; `AudioNodeFactory.ts` L260–276):**
  - **Precedence:** `if (options.spatial) { create3DPanner(...) } else if (options.hasPanner) { createStereoPanner(0) }`. Truthy `spatial` (`true` or `{...}`) always creates a 3D `PannerNode` and silently shadows `hasPanner: true` (2D `StereoPannerNode`). Studio may surface a non-blocking UX/preflight warning when both are enabled.
  - **3D Panner defaults & clamps (`AudioNodeFactory.mutate3DPanner`):** `panningModel = 'HRTF'`, `distanceModel = 'inverse'`, `refDistance = clamp(val ?? 1, 0.1, 10_000)`, `maxDistance = clamp(val ?? 10_000, refDistance, 100_000)`, `rolloffFactor = clamp(val ?? 1, 0, 10)`.
  - **Upstream pooling nuance (`AudioEngine.ts` L551–576; `SoundPoolManager.ts` L41–48, L86):** In `7dfbcb35`, `AudioEngine.createSoundPool()` passes `voiceConfigResolver` without `soundConfigResolver`, while `createSoundInstance()` reads `soundConfig?.spatial` and `soundConfig?.hasPanner`; this is an upstream runtime detail and does not change the config schema.

---

### 10.4 Expanded Non-RTPC / Non-Music Event Actions & Action Metadata

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/IEventConfig.ts`
- `packages/mcp-server/generated/schema.json` (`IEventMap` / `IEventConfig` / `EventAction` and all 16 action schemas, L1008–1627)
- `packages/engine/src/Domain/Validation/Rules/EventsRule.ts`
- `packages/engine/src/Domain/Validation/Core/ValidationContext.ts` (`checkTargetExists`)
- `packages/engine/src/Domain/Orchestration/AudioEventOrchestrator.ts`
- `packages/engine/src/Domain/Mixer/MixerLayer.ts` (`PRIORITY`)

**Attachment Level of `delay`, `probability`, and `tags` (Action-Level, NOT Event-Level):**
- `IEventConfig` contains **only** `{ actions: EventAction[] }` (`schema.json` L1014–1025).
- `delay`, `probability`, `tags` (and deferred `condition`) live on **`IBaseEventAction`** — i.e., **per action** inside `events.<eventId>.actions[i]`:
  - `delay?: number` (milliseconds): optional `number` in `schema.json` (no `minimum`); `EventsRule` emits **error** if not `number` or `< 0` (`delay: 0` valid). Runtime schedules action if `delay > 0`.
  - `probability?: number`: optional `number` in `schema.json` (no bounds); `EventsRule` emits **error** if not `number` or `< 0 || > 1` (`0.0` and `1.0` valid). Runtime skips action if `prng.next() > probability`.
  - `tags?: string[]`: optional `string[]` in `schema.json`; `EventsRule` emits **error** if not array or any item is not `string` (empty `[]` valid). Runtime attaches tags to delayed scheduled actions and active `play`/`start_loop` playbacks for `cancel_pending`.

**M1 + M3 Event Action Contract Table (11 of 16 `EventAction` variants):**

| Action `type` | Required JSON fields | Optional JSON fields *(beyond `delay`, `probability`, `tags`)* | `EventsRule` Errors | `EventsRule` Warnings | Runtime / Schema Nuances |
|---|---|---|---|---|---|
| `play` *(M1+M3)* | `type`, `target` (`SoundId`) | — | `target` missing/non-string | `target` missing from both `manifest` and `soundMap` | `AudioEventOrchestrator` tracks playback IDs when `tags` present. |
| `stop` *(M1+M3)* | `type`, `target` (`SoundId`) | `options?: { allowTail?: boolean, fadeOut?: number (ms) }` | `target` missing/non-string; `options` non-object; wrong types on `allowTail`/`fadeOut` | `target` missing from both `manifest` and `soundMap` | Exact field is `options.fadeOut` (ms, not `fadeTime`). Neither `schema.json` nor `EventsRule` rejects negative `fadeOut`; Studio preflight enforces `>= 0`. |
| `pause` *(M3)* | `type`, `target` (`SoundId`) | — | `target` missing/non-string | `target` missing from both `manifest` and `soundMap` | Calls `router.pause(target)`. |
| `resume` *(M3)* | `type`, `target` (`SoundId`) | — | `target` missing/non-string | `target` missing from both `manifest` and `soundMap` | Calls `router.resume(target)`. |
| `set_mixer_state` *(M3)* | `type`, **`snapshotName`** (`SnapshotId`) | — | `snapshotName` missing/non-string | None | Exact field is `snapshotName` (not `snapshotId`/`stateId`). **`EventsRule` does NOT verify `snapshotName` exists in `config.snapshots`!** Runtime activates layer `'scene_main'` at `PRIORITY.BASE` (`0`), default fade `500` ms (silently no-ops if snapshot missing). Studio preflight should validate `snapshotName` against `project.snapshots`. |
| `add_mixer_modifier` *(M3)* | `type`, **`snapshotName`** (`SnapshotId`), **`modifierId`** (`LayerId`) | `priority?: number` | `snapshotName` or `modifierId` missing/non-string; `priority` non-number | None | **`EventsRule` does NOT verify `snapshotName` exists in `config.snapshots`!** Runtime defaults `priority` to `PRIORITY.OVERLAY` (`100`; constants: `BASE=0`, `OVERLAY=100`, `MODAL=200`, `TRANSIENT=300`; higher wins). |
| `remove_mixer_modifier` *(M3)* | `type`, **`modifierId`** (`LayerId`) | — | `modifierId` missing/non-string | None | Calls `mixer.clearLayer(modifierId)` (dynamic layer ID; no static table to cross-check). |
| `trigger_event` *(M3)* | `type`, **`target`** (`EventId`) | — | `target` missing/non-string; `target` not in `config.events`; direct self-loop `target === eventId` | None | Exact field is `target` (not `eventId`). **`EventsRule` only checks direct self-loops (`A -> A`), NOT multi-hop cycles (`A -> B -> A`)!** Runtime caps recursion at `depth > 10`. Studio preflight must reject direct self-loops (and should guard multi-hop cycles). |
| `load_bank` *(M3)* | `type`, **`target`** (`BankId`) | — | `target` missing/non-string; `target` not in `config.banks` | None | Exact field is `target` (not `bankId`). |
| `unload_bank` *(M3)* | `type`, **`target`** (`BankId`) | — | `target` missing/non-string; `target` not in `config.banks` | None | Exact field is `target` (not `bankId`). |
| `cancel_pending` *(M3)* | `type`, **`targetTags`** (`string[]`) | `stopActiveVoices?: boolean` | `targetTags` absent, non-array, or contains non-string | None | Empty `targetTags: []` passes schema and `EventsRule`. **`EventsRule` does NOT validate `stopActiveVoices`**, and **at runtime `AudioEventOrchestrator.handleCancelPendingAction()` ignores `stopActiveVoices`** (it always cancels matching delayed actions AND stops matching tagged active playbacks). |

**Still-Deferred Event Actions & Base Field (5 of 16 actions + `condition`):**
- **Deferred to M5 (RTPC):** `set_rtpc` (`param`, `value`) and action-level `condition` (`IConditionConfig`: `param`, `operator`, `value`, `hysteresis`).
- **Deferred to M6 (Music / SmartLoop):** `start_loop` (`target`, `startRegion`), `stop_loop` (`target`), `music_transition` (`target`, `targetRegion`, `transitionRegionName?`, `options?`), `play_stinger` (`target`, `quantize?`, `referenceTrackId?`).

---

### 10.5 Optional `SceneGridRegistry` Type Augmentation in ES / TypeScript Barrel Export

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Application/Ports/SceneGridRegistry.ts`
- `packages/engine/src/index.ts` (re-exports `export type { SceneGridRegistry }`)
- `packages/engine/src/Application/AudioEngine.ts`, `Application/Ports/IAudioEngine.ts`
- `packages/engine/package.json` (`"name": "@scene-grid/engine"`, `"types": "./dist/src/index.d.ts"`)
- `packages/engine/README.md`, `examples/main.ts`, `examples/audio-config/index.ts`

**Upstream Declaration & Consumption:**
- Module specifier: **`'@scene-grid/engine'`**.
- Exact interface name: **`SceneGridRegistry`** (`export interface SceneGridRegistry {}`).
- Exact 5 recognized property keys (mapped via `ExtractRegistry<K>` -> `Autocomplete* = ExtractRegistry<K> | (string & {})`):
  - `SoundIds` (`keyof typeof SoundMap`) -> `play`, `stop`, `pause`, `resume`, `music.playLoop`, `music.stopLoop`, `music.playStinger`
  - `EventIds` (`keyof typeof Events`) -> `postEvent`
  - `BankIds` (`keyof typeof BankManifest`) -> `banks.load`, `banks.unload`, `banks.getState`
  - `SnapshotIds` (`keyof typeof Snapshots`) -> `mixer.setState`, `mixer.addModifier`
  - `GameParamIds` (`keyof typeof RTPCManifest`) -> `rtpc.set`, `rtpc.get` *(omit in M3; omitted keys fall back to `string` via `ExtractRegistry` until M5 adds `RTPCManifest.ts`)*
- **No `BusIds` property exists** in `SceneGridRegistry` at `7dfbcb35` — Studio must not emit `BusIds`.
- Empty objects (`export default {} as const;` for `Events` or `Snapshots`) produce `keyof typeof Events = never`, which merges cleanly as `never | (string & {})` under `tsc --strict`.

**Required Generated Shape & Verified `tsc --noEmit --strict` Behavior:**
- Because Studio's `index.ts` uses `export { default as ... } from './....js';` (which does not bind identifiers in local scope), a generated augmentation requires local `import type` bindings **and** an explicit type-only import of `'@scene-grid/engine'`:
  ```ts
  import type {} from '@scene-grid/engine';
  import type BankManifest from './BankManifest.js';
  import type Events from './Events.js';
  import type Snapshots from './Snapshots.js';
  import type SoundMap from './SoundMap.js';

  declare module '@scene-grid/engine' {
      export interface SceneGridRegistry {
          SoundIds: keyof typeof SoundMap;
          EventIds: keyof typeof Events;
          BankIds: keyof typeof BankManifest;
          SnapshotIds: keyof typeof Snapshots;
      }
  }
  ```
- **Empirically verified `tsc --noEmit --strict` implications (tested against Console's `tsc`):**
  1. **Why `import type {} from '@scene-grid/engine';` is required:** Without importing `'@scene-grid/engine'` in the compilation unit, TypeScript rejects `declare module '@scene-grid/engine'` with `TS2664: Invalid module name in augmentation, module '@scene-grid/engine' cannot be found.` even when `paths` maps `'@scene-grid/engine'` to `packages/engine/dist/src/index.d.ts`. Adding `import type {} from '@scene-grid/engine';` (erased at emit time, zero runtime side effects) resolves the module and passes `tsc --noEmit --strict` with exit code `0`.
  2. **Standalone `tsc` implication (without `@scene-grid/engine` installed/mapped):** Running standalone `tsc --noEmit --strict ... ts-barrel/index.ts` (as Studio's existing `compat-verify` CI job does for default fixtures) **fails** (`TS2307` / `TS2664`) if `declare module '@scene-grid/engine'` is emitted unconditionally.
  3. **M3 Studio design requirement:** `SceneGridRegistry` augmentation **must be opt-in** (e.g., `ExportSettings.emit_registry_augmentation: bool`, defaulting to `false`) so existing/default TS barrel exports remain standalone-checkable and byte-identical. Verification of the opt-in augmentation requires passing a `tsconfig.json` (or `node_modules` resolution) that maps `'@scene-grid/engine'` (and `'@scene-grid/shared'`) to the built Console declaration files.

---

### 10.6 Cross-Format Mapping & M1/M2 Backward Compatibility

- **Combined JSON (`scenegrid.config.json`):** All M3 fields serialize directly inside `buses`, `snapshots`, `soundMap`, and `events` (including explicit JSON `null` for snapshot `filter: null` and `sends.<busId>: null`). Top-level runtime scalars (`ramQuotaMb`, `globalVoiceLimit`, `seed`) remain Combined JSON only.
- **Split JSON (`buses.json`, `snapshots.json`, `sound-map.json`, `events.json`, `banks.json`, `sound-manifest.json`, `audio-sizes.json`):** Identical per-domain JSON shapes to Combined JSON (`buses.json` gains `filter`/`sidechain`; `snapshots.json` gains `filter`/`sends`; `sound-map.json` gains `ducking`/`tail`/`spatial`/`hasPanner`; `events.json` gains M3 action types and action-level `delay`/`probability`/`tags`). No new split files are added in M3, and top-level runtime scalars remain omitted by contract.
- **ES / TypeScript Barrel (`Buses.ts`, `Snapshots.ts`, `SoundMap.ts`, `Events.ts`, `BankManifest.ts`, `sound-manifest.json`, `audio-sizes.json`, `index.ts`):** Every `.ts` module wraps the exact normalized JSON payload in `export default <json> as const;`, preserving literal types and `null` overrides. Optional `SceneGridRegistry` augmentation applies exclusively to ES / TypeScript Barrel exports when explicitly enabled.
- **Backward Compatibility for M1/M2 `.studio.json` & Golden Outputs:**
  - All new M3 fields on `BusConfig`, `SnapshotBusConfig`, `SoundConfig`, `EventAction`, and `ExportSettings` must be additive and optional (`#[serde(default)]` + `skip_serializing_if` when unset/empty/`false`).
  - Snapshot `filter` and `sends` overrides must represent a 3-state model (`Inherit` / omitted vs. `Override(value)` vs. `Clear` / explicit JSON `null`) cleanly in `.studio.json` without emitting `null` when inherited.
  - Existing M1/M2 `.studio.json` fixtures (`minimal-valid`, `multi-bus-basic`) must continue to deserialize without migration and export **byte-identical** Combined JSON, Split JSON, ES/TS Barrel, and `aliases.json` outputs.
  - Studio metadata (`studio_format_version`, `target_console_version`, `target_console_commit`, local paths) remains strictly confined to `.studio.json` and is never emitted into any SceneGrid payload.

---

## 11. M6 Audited Contract — Composite Sound Types (Pinned at `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`)

> **Audit scope:** Read-only inspection of `rapt0p7/scenegrid-console` at pinned commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5` (`@scene-grid/engine@0.3.0`) via `git show` / `git grep` covering `packages/mcp-server/generated/schema.json` (Draft-07), `@scene-grid/engine` TypeScript ports, `ConsistencyChecker` validation rules and tests, and runtime handlers (`AudioRouter`, `ContainerPlaybackPolicy`, `SwitchPlaybackPolicy`, `ScattererOrchestrator`, `BankManagerAdapter`, `SoundController`, `AudioEngine`, `AudioEventOrchestrator`, `RTPCManager`) prior to M6 Rust, MCP, or Slint implementation.

### 11.1 Container (`isContainer: true`)

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts` (`IBaseSoundConfig` L17–23, `ContainerMode` L50, `ContainerSourceItem` L52, `IContainerSoundConfig` L87–93)
- `packages/mcp-server/generated/schema.json` (`IContainerSoundConfig` L692–772, `ContainerMode` L773–776, `ContainerSourceItem` L777–795)
- `packages/engine/src/Domain/Validation/Rules/SoundMapRule.ts` (L38–57), `ContainerSoundRule.ts` (L7–20), `ContainerSourcesRule.ts` (L7–55), `BankSystemRule.ts` (L54–91), `OrphanManifestRule.ts` (L24–35)
- `packages/engine/src/Domain/Validation/Core/ValidationContext.ts` (`validateTuple` L93–110, `isContainer` L126–128)
- `packages/engine/src/Domain/Router/AudioRouter.ts` (`applyConfigToPlayback` L86–98, `play` L104–143, `getTailSoundId` L225–233, `handleContainer` L275–323)
- `packages/engine/src/Domain/Managers/ContainerPlaybackPolicy.ts` (L10–74) & `Domain/Router/VariationResolver.ts` (L11–36)

**Draft-07 `schema.json` & TypeScript Port Constraints:**
- `IContainerSoundConfig extends IBaseSoundConfig`:
  - **Required fields (`schema.json` L771):**
    - `isContainer`: `boolean`, `const: true` (`schema.json` L727–730).
    - `mode`: `$ref: #/definitions/ContainerMode` (`schema.json` L773–776) — exact enum `"random" | "random_no_repeat" | "sequence"`.
    - `sources`: `array` of `ContainerSourceItem` (`schema.json` L734–739; **no `minItems` in `schema.json`**).
      - `ContainerSourceItem` (`schema.json` L777–795; `ISoundConfig.ts` L52): `anyOf`:
        1. `SoundId` (`string`); or
        2. `{ "id": SoundId, "weight": number }` with `"required": ["id", "weight"]` (no `minimum`/`exclusiveMinimum` in `schema.json`).
  - **Optional fields:**
    - `busId`: `BusId` (`string`) — optional routing override.
    - `volumeRange`: 2-element tuple `[min: number, max: number]` (`minItems: 2`, `maxItems: 2`; no numeric bounds in `schema.json`, L740–754).
    - `pitchRange`: 2-element tuple `[min: number, max: number]` (`minItems: 2`, `maxItems: 2`; no numeric bounds in `schema.json`, L755–769).
    - Inherited from `IBaseSoundConfig`: `variation` (`IVariationConfig`), `ducking` (`IDuckingConfig`), `rtpc` (`Partial<Record<RTPCTargetProperty, IRTPCConfig>>`), `tail` (`SoundId`).
  - **Fields NOT declared on `IContainerSoundConfig`:** No `history`, `noRepeatCount`, `isLoop`, `voice`, `spatial`, `hasPanner`, or `volume` fields exist in TS or `schema.json`.

**`ConsistencyChecker` (`ContainerSoundRule`, `ContainerSourcesRule`, `SoundMapRule`, `BankSystemRule`) — Errors vs. Warnings:**
- **Errors:**
  - `mode`: `assertRequiredType('soundMap.<id>.mode', cfg.mode, 'string')` (`ContainerSoundRule.ts` L12). *Schema vs. rule gap:* `ContainerSoundRule` does **not** check enum membership (`'random' | 'random_no_repeat' | 'sequence'`); `schema.json` enforces the enum.
  - `sources`: required array (`ContainerSourcesRule.ts` L9); empty `[]` -> error `'"soundMap.<id>.sources" cannot be empty.'` (L12–15); `null`/`undefined` item -> error (L20–23); item neither `string` nor plain `object` -> error (L43–48); object item requires `id: string` (L32); if `weight` is defined, requires `number` and `weight > 0` (`<= 0` -> error `'Weight at "<itemPath>.weight" must be > 0.'`, L35–41).
    - *Schema vs. rule gap on `weight`:* `ContainerSourcesRule.ts` L35 (`if (isDefined(obj.weight))`) and `ContainerPlaybackPolicy.ts` L52 (`s.weight ?? 1`) allow omitting `weight` on `{ id }`, whereas Draft-07 `schema.json` L792 (`"required": ["id", "weight"]`) and `ISoundConfig.ts` L52 **require** `weight` on object source items. Studio must always emit plain `SoundId` strings for unweighted items or `{ "id": ..., "weight": <number > 0> }` for weighted items.
  - `volumeRange` / `pitchRange` (when defined): `context.validateTuple` (`ValidationContext.ts` L93–110) — error if not a 2-number array `[min, max]` or if `min > max` (no non-negative/positive/finite bounds enforced).
  - `busId` (optional): exempt from missing-`busId` error (`SoundMapRule.ts` L49); if defined, must be `string` and exist in `config.buses` (L44–48).
  - `ducking` / `rtpc` (when defined): validated by `DuckingTargetRule` and `RTPCRule` (`SoundMapRule.ts` L19, L53).
- **Warnings:**
  - Missing source target: `ContainerSourcesRule.ts` L50–52 emits **warning** (not error) when `targetId` is absent from both `manifest` and `soundMap` (`'Source item at "<itemPath>" references missing sound "<targetId>".'`).
  - Cross-bank children: `BankSystemRule.ts` L69–90 emits **warning** when direct `sources` resolve to >1 bank (`'Container/Scatterer "<id>" uses sounds from different banks: [...]. Ensure they are loaded together to avoid missing sounds.'`). Inspects direct `sources` only; ignores targets not listed in any bank.
  - Ghost ducking: `GhostDuckingRule.ts` L18–45 emits **warning** when both `ducking` and `busId` are set and `busId` resolves to gain `0` in a snapshot.
- **Not checked by `ConsistencyChecker`:** Nested composite refs are permitted; self-references and multi-hop composite cycles are **not** checked (Studio preflight must detect and reject cycles); `tail` and `variation` are not checked.

**Runtime Behavior & Audited Quirks (`7dfbcb35`):**
- **Parent-vs-child field precedence (`AudioRouter.ts` L86–98, L307–324):** `handleContainer()` applies `VariationResolver.apply(config, options, this.prng)` first, recurses into `this.play(nextSource, finalOptions, depth + 1)` (max recursion guard `depth > 10` at L105 & L281), and then calls `applyConfigToPlayback(playbackResult, config)` **after** the child:
  - `busId`: omitted inherits the selected child's effective bus; supplied **overrides** the child's bus via a second `routeToBus(playbackId, config.busId)` call.
  - `ducking` & `rtpc`: applied **additively** on top of any child `ducking`/`rtpc`.
  - `variation`: applied **before** recursing, so parent and child `pitchVar`/`volumeVar` combine sequentially (note `IControllerPlayOptions` in `ISoundController.ts` L11–18 has no `volume` parameter, so `finalOptions.volume` is not forwarded to `soundController.play()`).
  - `tail`: **ignored at runtime on a Container** — `getTailSoundId()` (`AudioRouter.ts` L225–233) resolves `soundController.getSoundId(playbackId)` (the leaf child ID), not the Container ID.
  - `spatial` / `hasPanner`: read exclusively from the leaf child config inside `AudioEngine.createSoundInstance()` (L537, L554–555).
- **Quirk 1 — `volumeRange` and `pitchRange` are unused at runtime (`7dfbcb35`):** Both fields are typed in `ISoundConfig.ts` (L91–92), present in `schema.json` (L740–769), and validated by `ContainerSoundRule.ts` (L16–17), but **zero runtime files read them** (`AudioRouter.ts`, `VariationResolver.ts`, and `ContainerPlaybackPolicy.ts` never inspect `volumeRange` or `pitchRange`). Studio should preserve/export them for schema parity and may surface an informational/preflight quirk warning when set.
- **Quirk 2 — `random_no_repeat` with exactly 2 sources loops infinitely on the 3rd play (`ContainerPlaybackPolicy.ts` L38, L66–73):** `evaluateNext()` retains up to 2 recent indices (`nextHistory = [nextIndex, ...history].slice(0, 2)`), while `calculateNoRepeat()` only short-circuits `if (sources.length <= 1) return 0;` before looping `do { index = calculateWeightedRandom(sources); } while (history.includes(index));`. With `sources.length === 2`, after 2 plays `history` contains both indices `[1, 0]` and the `do...while` never terminates. Studio preflight should emit a clear quirk warning when `mode == 'random_no_repeat'` and `sources.len() == 2`.
- **Note on `sequence` mode:** `ContainerPlaybackPolicy.ts` L26–28 cycles `(lastIndex + 1) % length` and ignores `weight` on weighted items.

---

### 11.2 Layered (`isLayered: true`)

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts` (`ILayerConfig` L108–113, `ILayeredSoundConfig` L115–120)
- `packages/mcp-server/generated/schema.json` (`ILayeredSoundConfig` L796–817, `ILayerConfig` L818–835)
- `packages/engine/src/Domain/Validation/Rules/SoundMapRule.ts` (L44–51), `LayeredSoundRule.ts` (L6–29), `BankSystemRule.ts` (L54–64), `OrphanManifestRule.ts` (L16–23)
- `packages/engine/src/Domain/Router/AudioRouter.ts` (`handleLayering` L325–360)
- `packages/engine/src/Infrastructure/loader/SoundController.ts` (`play` L105–157), `BankManagerAdapter.ts` (`collectSoundEntries` L154–176, `unloadBank` L116–137)
- `packages/engine/src/Domain/Shared/Ports/ISoundController.ts` (`IControllerPlayOptions` L11–18)
- `packages/engine/src/Application/AudioEngine.ts` (`createSoundRegistry` L515–523, `createSoundInstance` L525–559)

**Draft-07 `schema.json` & TypeScript Port Constraints:**
- `ILayeredSoundConfig` does **not** extend `IBaseSoundConfig` (`ISoundConfig.ts` L115–120).
- **Required fields (`schema.json` L816):**
  - `isLayered`: `boolean`, `const: true` (`schema.json` L799–802).
  - `busId`: `BusId` (`string`, required, L803–805).
  - `layers`: `array` of `ILayerConfig` (L809–814; **no `minItems` in `schema.json`**).
- **Optional fields:**
  - `ducking`: `IDuckingConfig` (L806–808).
- **Fields NOT declared on `ILayeredSoundConfig`:** No `variation`, `rtpc`, `tail`, `spatial`, `hasPanner`, `isLoop`, or `voice`.
- **`ILayerConfig` item shape (`schema.json` L818–835; `ISoundConfig.ts` L108–113) — ALL 4 fields required in TS and `schema.json`:**
  - `src`: `SoundId` (`string`) — **required**.
  - `delay`: `Milliseconds` (`number`) — **required** (no `minimum` in `schema.json`).
  - `volume`: `number` — **required** (no bounds in `schema.json`).
  - `rate`: `number` — **required** (no bounds in `schema.json`).

**`ConsistencyChecker` (`LayeredSoundRule`, `SoundMapRule`, `BankSystemRule`, `OrphanManifestRule`) — Errors vs. Warnings:**
- **Errors:**
  - `busId`: required (`SoundMapRule.ts` L49–50: `'Sound "<id>" has no busId'`) and must exist in `config.buses` (L46–47).
  - `layers`: required array (`LayeredSoundRule.ts` L9); empty `[]` is **not** flagged by `LayeredSoundRule` or `schema.json` (Studio preflight should reject empty `layers`).
  - Each `layers[i]` (`LayeredSoundRule.ts` L11–26): must be plain `object` (L13); `src` required `string` (L14); `delay` optional `number` (L15); `volume` optional `number` (L16); **`rate` is not checked at all** by `LayeredSoundRule`, and no numeric bounds (`delay >= 0`, `volume >= 0`, `rate > 0`) are enforced.
    - *Schema vs. rule gap:* Draft-07 `schema.json` L834 requires all four fields (`["src", "delay", "volume", "rate"]`), whereas `LayeredSoundRule` treats `delay`/`volume` as optional and ignores `rate`. Studio **must always emit all four fields** on every layer (e.g., defaults `delay: 0`, `volume: 1.0`, `rate: 1.0`).
  - Missing `layer.src`: **error** (stronger than Container/Switch/Scatterer warnings): `'Layered sound "<id>" references missing audio "<src>"'` when `layer.src` is absent from both `manifest` and `soundMap` (`LayeredSoundRule.ts` L18–24).
  - **Bank membership (`BankSystemRule.ts` L54–64):** `Layered` is **not** exempted at line 55 (`isContainer || isScatterer || isSwitch` only). Every `Layered` sound **must belong to exactly 1 bank**, otherwise `BankSystemRule` emits **error**: `'Sound "<id>" exists in SoundMap but is not assigned to any Bank. It will never be loaded.'` Duplication across >1 bank emits `'Critical: Sound "<id>" is duplicated in multiple banks: [...]'` (L47–51).
  - `ducking` (optional): checked by `DuckingTargetRule` (`SoundMapRule.ts` L19).
- **Warnings:**
  - Zero warnings emitted by `LayeredSoundRule`.
  - `BankSystemRule.ts` L69 does **not** emit cross-bank warnings for `Layered` (only for `Container` and `Scatterer`).
  - `GhostDuckingRule.ts` L18–45 warns if `ducking` is set and the layered sound's `busId` has gain `0` in a snapshot.
- **Not checked by `ConsistencyChecker`:** Does not reject composite `layer.src` targets or cycles/self-references (critical runtime discrepancy below).

**`BankSystemRule` + `sound-manifest.json` + Runtime Behavior for `Layered` (`7dfbcb35`):**
1. **Why `Layered` requires 1 bank yet MUST NOT have a WAV `manifest` entry:**
   - `BankSystemRule.ts` L54–64 requires every non-`Container`/non-`Scatterer`/non-`Switch` `soundMap` entry — including `Layered` — to appear in exactly 1 bank's `sounds[]` (valid because L38 accepts any key in `soundMap` or `manifest`).
   - Simultaneously, `OrphanManifestRule.ts` L16–23 only adds each `layer.src` to `referenced` — **not** the `Layered` sound's own key! Emitting a `sound-manifest.json` entry for a `Layered` sound ID triggers an `OrphanManifestRule` **warning** (`'Manifest sound "<id>" is not referenced in SoundMap'`), failing `verify.mjs --fail-on-warnings`.
   - At runtime, `BankManagerAdapter.collectSoundEntries()` (`BankManagerAdapter.ts` L161–163) checks `const soundMeta = this.soundManifest[soundId]; if (!isDefined(soundMeta)) continue;` — cleanly skipping the `Layered` ID during `loadBank()` while loading the referenced leaf WAV assets from `manifest`.
   - **M6 requirement:** Studio must assign every `Layered` sound to **exactly 1 bank** (and never emit `sound-manifest.json`, `audio-sizes.json`, or `aliases.json` entries for the `Layered` sound itself).
2. **Critical runtime constraint — `layer.src` MUST be a manifest-backed sound (`Leaf`, or `SmartLoop` in M8), NOT another composite:**
   - `AudioRouter.handleLayering()` (`AudioRouter.ts` L325–360) calls `this.soundController.play(layer.src, ...)` **directly** rather than recursing through `this.play(layer.src, ...)`.
   - `AudioEngine.createSoundRegistry()` (`AudioEngine.ts` L515–523) registers **only** keys present in `this.config.manifest`.
   - If `layer.src` points to a `Container`, `Layered`, `Switch`, or `Scatterer`, `soundController.play()` finds no registry entry (`SoundController.ts` L116–119) and silently returns `null` (dropping the layer). Studio preflight should reject composite `layer.src` references as an error.
3. **Layer routing & `layer.volume` runtime quirk (`AudioRouter.ts` L325–360; `ISoundController.ts` L11–18):**
   - `handleLayering()` applies the **Layered** config (`this.applyConfigToPlayback(playbackId, config)`, L355), routing all layers to the Layered sound's `busId` and firing the Layered sound's `ducking` (child leaf `busId`/`ducking`/`rtpc`/`variation` are bypassed, while `AudioEngine.createSoundInstance()` still reads `spatial`/`hasPanner`/`voice` from `soundMap[layer.src]`).
   - `layer.delay` (ms -> `when`) and `layer.rate` (`rate`) are applied at runtime.
   - **Quirk — `layer.volume` is NOT applied at runtime in `7dfbcb35`:** `handleLayering()` passes `{ ...options, ...layer }` into `VariationResolver.apply()`, but `IControllerPlayOptions` (`ISoundController.ts` L11–18) has no `volume` field and `handleLayering()` never calls `soundController.setVolume()`. Because `schema.json` L834 requires `volume`, Studio must still author and export numeric `volume` (default `1.0`) and may surface a non-blocking quirk warning when `volume != 1.0`.

---

### 11.3 Switch (`isSwitch: true`)

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts` (`IBaseSoundConfig` L17–23, `ISwitchSoundConfig` L95–106)
- `packages/mcp-server/generated/schema.json` (`GameParamId` L219–221, `ISwitchSoundConfig` L836–893)
- `packages/engine/src/Domain/Validation/Rules/SoundMapRule.ts` (L44–57), `SwitchSoundRule.ts` (L8–55), `BankSystemRule.ts` (L54–64), `OrphanManifestRule.ts` (L36–46)
- `packages/engine/src/Domain/Validation/Core/ValidationContext.ts` (L31, `isSwitch` L134–136)
- `packages/engine/src/Domain/Validation/Rules/__tests__/SwitchSoundRule.test.ts` (L20–54)
- `packages/engine/src/Domain/Router/AudioRouter.ts` (`handleSwitch` L362–407) & `Domain/Router/__tests__/AudioRouter.test.ts` (L1280–1322)
- `packages/engine/src/Domain/Managers/SwitchPlaybackPolicy.ts` (L9–56)
- `packages/engine/src/Infrastructure/state/SwitchHistoryRegistry.ts` (L5–37) & `Kernel/RTPC/RTPCManager.ts` (`getValue` L80)

**Draft-07 `schema.json` & TypeScript Port Constraints:**
- `ISwitchSoundConfig extends IBaseSoundConfig`:
  - **Required fields (`schema.json` L891):**
    - `isSwitch`: `boolean`, `const: true` (`schema.json` L871–874).
    - `switchGroup`: `GameParamId` (`string`, L875–877; no `minLength` in `schema.json`).
    - `switches`: `object` with `additionalProperties: SoundId` (`Record<string, SoundId>`, L878–883; empty `{}` allowed by `schema.json`).
  - **Optional fields:**
    - `busId`: `BusId` (`string`, L839–841) — omitted inherits child bus; supplied overrides child bus.
    - `defaultSwitch`: `SoundId` (`string`, L884–886).
    - `hysteresis`: `number` (L887–889; no `minimum` in `schema.json`).
    - Inherited from `IBaseSoundConfig`: `variation`, `ducking`, `rtpc`, `tail`.
  - **Fields NOT declared on `ISwitchSoundConfig`:** No `spatial`, `hasPanner`, `isLoop`, or `voice`.

**`ConsistencyChecker` (`SwitchSoundRule`, `SoundMapRule`, `BankSystemRule`) — Errors vs. Warnings:**
- **Errors:**
  - `switchGroup`: required `string` (`SwitchSoundRule.ts` L11).
  - **`switchGroup` vs. `rtpcManifest` (`SwitchSoundRule.ts` L13–17; `ValidationContext.ts` L31; `SwitchSoundRule.test.ts` L20–54):**
    - `ValidationContext` defaults omitted `rtpcManifest` to `{}`.
    - `SwitchSoundRule` checks `if (typeof cfg.switchGroup === 'string' && Object.keys(context.config.rtpcManifest).length > 0)` and errors (`'Switch "<id>" uses unknown switchGroup (RTPC param) "<group>".'`) **only when `rtpcManifest` is non-empty**!
    - **M6-vs-M7 consequence:** When `rtpcManifest` is omitted or empty `{}` (the exact state of Studio exports in M6 before M7 introduces `rtpcManifest`), `SwitchSoundRule` **skips the `rtpcManifest` check with 0 errors and 0 warnings**. A valid M6 `Switch` passes `verify.mjs --fail-on-warnings` without emitting `rtpcManifest`. Once M7 populates `rtpcManifest`, every `switchGroup` must match a declared `rtpcManifest` key.
  - `switches`: must be plain non-null, non-array `object` (L19–22; aborts sub-checks on failure); every value `switches[stateKey]` must be `string` (`assertRequiredType`, L31).
  - `defaultSwitch` (when defined): must be `string` (`assertRequiredType`, L39).
  - `hysteresis` (when defined): must be `number` (`assertOptionalType`, L47) and `>= 0` (`< 0` -> error `'Switch "<id>" hysteresis cannot be negative.'`, L48–50; `0` is valid).
  - `busId` (optional): exempt from missing-`busId` error (`SoundMapRule.ts` L49); if defined, must be `string` and exist in `config.buses` (L44–48).
  - `ducking` / `rtpc` (when defined): validated by `DuckingTargetRule` and `RTPCRule`.
- **Warnings:**
  - Empty `switches` AND omitted `defaultSwitch` (`SwitchSoundRule.ts` L26–28): **warning** `'Switch "<id>" has empty switches and no defaultSwitch.'`. (Empty `switches: {}` with a valid `defaultSwitch`, or non-empty `switches` with omitted `defaultSwitch`, both emit 0 warnings.)
  - Missing target in `switches[stateKey]` (`SwitchSoundRule.ts` L33–35): **warning** `'Switch "<id>" references missing source "<targetId>".'` (absent from both `manifest` and `soundMap`).
  - Missing `defaultSwitch` target (`SwitchSoundRule.ts` L41–43): **warning** `'Switch "<id>" references missing defaultSwitch "<defaultSwitch>".'` (absent from both `manifest` and `soundMap`).
  - Ghost ducking: `GhostDuckingRule` warns when both `ducking` and `busId` are set and `busId` resolves to gain `0` in a snapshot.
- **Not checked by `ConsistencyChecker`:** Nested composites are permitted (`AudioRouter.handleSwitch` recurses via `this.play(nextSource, finalOptions, depth + 1)`); cycles/self-references are **not** checked (Studio preflight must reject cycles); cross-bank child warnings are **not** emitted by `BankSystemRule` for `Switch`; empty string `switchGroup: ""` is not rejected by Console (Studio preflight should require non-empty `switchGroup`).

**Runtime Behavior & Audited Quirks (`7dfbcb35`):**
- **`busId` inheritance vs. override (`AudioRouter.ts` L393–408; `AudioRouter.test.ts` L1281–1322):** Identical to Container — child plays first, then parent `applyConfigToPlayback()` runs. Omitting `busId` follows the child's effective bus; supplying `busId` overrides it. `ducking`/`rtpc` apply additively; `variation` applies before recursion; `tail` on Switch is ignored at runtime (`getTailSoundId()` inspects the leaf child ID).
- **State evaluation (`SwitchPlaybackPolicy.ts` L11–55; `AudioRouter.ts` L368–374):**
  - `currentValue = switchHistoryRegistry.getOverride(name) ?? rtpcAdapter.getValue(config.switchGroup)`. `RTPCManager.getValue()` (`RTPCManager.ts` L80) returns `0` for unknown/unregistered params.
  - **String value** (only reachable via `setSwitchOverride`): exact key lookup `config.switches[currentValue] ?? config.defaultSwitch ?? null`.
  - **Numeric value** (standard RTPC path): extracts keys where `!Number.isNaN(Number(k))`, sorts ascending, initializes `targetKey = keys[0]` (lowest numeric key — even when `currentValue < keys[0]`), and selects the greatest numeric key `<= currentValue`.
  - **`defaultSwitch` & string-keyed switch nuance:** If `switches` contains any numeric key, numeric evaluation never yields `targetKey === null`, so `defaultSwitch` is only reached when `switches` has zero numeric keys (empty `{}` or string-only keys such as `{ "wood": ..., "stone": ... }`) or on an unmatched string override. Because RTPC values are always numeric, a string-only `switches` map evaluated via RTPC always falls back to `defaultSwitch` (or blocks if omitted) unless overridden via `setSwitchOverride`.
  - **Hysteresis (`SwitchPlaybackPolicy.ts` L35–47):** Active only for numeric evaluation when `hysteresis > 0` and previous `currentSwitchKey` was numeric: upward switch requires `currentValue >= targetKey + hysteresis`; downward switch requires `currentValue <= prevKey - hysteresis`.

---

### 11.4 Scatterer (`isScatterer: true`)

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts` (`IScattererSyncConfig` L131–134, `IScattererSoundConfig` L136–147)
- `packages/mcp-server/generated/schema.json` (`QuantizeType` L643–684, `GridDivision` L685–688, `Pulses` L689–691, `IScattererSoundConfig` L894–975, `IScattererSyncConfig` L976–987)
- `packages/engine/src/Domain/Validation/Rules/SoundMapRule.ts` (L38–43), `ScattererSoundRule.ts` (L12–66), `ContainerSourcesRule.ts` (L7–55), `QuantizeRule.ts` (L7–75), `BankSystemRule.ts` (L54–91), `OrphanManifestRule.ts` (L24–35)
- `packages/engine/src/Domain/Router/AudioRouter.ts` (`handleScatterer` L257–273, `stop` L170–185, `getTailSoundId` L225–233)
- `packages/engine/src/Domain/Orchestration/ScattererOrchestrator.ts` (L23–151)

**Draft-07 `schema.json` & TypeScript Port Constraints:**
- `IScattererSoundConfig extends Omit<IBaseSoundConfig, 'busId'>`:
  - **`busId` is excluded** in TypeScript (`ISoundConfig.ts` L140) and omitted from `IScattererSoundConfig.properties` (`schema.json` L896–972).
  - **Required fields (`schema.json` L973):**
    - `isScatterer`: `boolean`, `const: true` (`schema.json` L926–929).
    - `sources`: `array` of `ContainerSourceItem` (`SoundId` or `{ id: SoundId, weight: number }`, L930–935; no `minItems` in `schema.json`).
    - `spawnRate`: 2-element tuple `[min: Milliseconds, max: Milliseconds]` (`minItems: 2`, `maxItems: 2`, L936–950; no `minimum` in `schema.json`).
  - **Optional fields:**
    - `scatterDistance`: 2-element tuple `[min: number, max: number]` (`minItems: 2`, `maxItems: 2`, L951–965; no `minimum` in `schema.json`).
    - `maxPolyphony`: `number` (L966–968; no `minimum` or `integer` constraint in `schema.json`).
    - `sync`: `IScattererSyncConfig` (`schema.json` L976–987, `"required": ["quantize", "referenceTrackId"]`):
      - `quantize`: `QuantizeType` (`"Immediate" | "NextBeat" | "NextBar" | { "type": "NextGridDivision", "division": "1/4" | "1/8" | "1/16" | "1/32" } | { "type": "ExactPulse", "pulseOffset": number }`, L643–691).
      - `referenceTrackId`: `SoundId` (`string`, L982–984).
    - Inherited from `Omit<IBaseSoundConfig, 'busId'>`: `variation`, `ducking`, `rtpc`, `tail`.
  - *Schema vs. rule gap on `busId`:* Because `IScattererSoundConfig` does **not** declare `"additionalProperties": false`, Draft-07 `schema.json` does **not** reject a stray `busId` on a Scatterer; `SoundMapRule` enforces the prohibition.

**`ConsistencyChecker` (`SoundMapRule`, `ScattererSoundRule`, `ContainerSourcesRule`, `QuantizeRule`, `BankSystemRule`) — Errors vs. Warnings:**
- **Errors:**
  - **`busId` forbidden (`SoundMapRule.ts` L38–43):** If `'busId' in baseCfg && isDefined(baseCfg.busId)` -> **error**: `'Scatterer "<id>" does not support "busId"; scatterer voices inherit routing from child sounds.'`.
  - `sources`: validated by `ContainerSourcesRule` (required non-empty array; string or `{ id: string, weight?: number }` with `weight > 0`).
  - `spawnRate`: `context.validateTuple('soundMap.<id>.spawnRate', cfg.spawnRate)` (`ScattererSoundRule.ts` L24) — 2-number tuple `[min, max]` with `min <= max` (Console does not check `min >= 0`; Studio preflight should enforce `min >= 0` and `max > 0`).
  - `scatterDistance` (optional): `context.validateTuple('soundMap.<id>.scatterDistance', cfg.scatterDistance)` (L25–27) — 2-number tuple `[min, max]` with `min <= max` (Console does not check `min >= 0`; Studio preflight should enforce `min >= 0`).
  - `maxPolyphony` (optional): `assertOptionalType(..., 'number')` and `<= 0` -> **error** `'Scatterer "<id>" maxPolyphony must be strictly greater than 0.'` (L29–35). Studio should enforce positive integers (`>= 1`).
  - `sync` (optional, L37–63):
    - Requires plain `object` (L38).
    - `sync.quantize`: validated via `QuantizeRule` (`required: true`, L42) — enforces all 5 `QuantizeType` forms (`Immediate`, `NextBeat`, `NextBar`, `NextGridDivision` with `1/4|1/8|1/16|1/32`, `ExactPulse` with finite `pulseOffset >= 0`).
    - `sync.referenceTrackId`: required `string` (L45); must exist in `config.soundMap` (L57–59 error) **and** satisfy `context.isSmartLoop(refCfg)` (L51–55 error: `'Scatterer sync reference track "<refId>" at "<syncPath>" must be a smartLoop sound to provide a music grid.'`).
    - **M6-vs-M8 boundary:** Because `ScattererSoundRule` unconditionally requires `sync.referenceTrackId` to reference a `SmartLoop` sound (even when `quantize: "Immediate"`), no `Scatterer` with `sync` populated can pass `ConsistencyChecker` until M8 adds `SmartLoop`. In M6, `Scatterer.sync` must be omitted (`None`) for valid exports, and Studio preflight must reject any populated `sync` whose target is not a `SmartLoop` (or reject `sync` with a clear M8 dependency diagnostic until M8 lands).
  - `ducking` / `rtpc` (when defined): validated by `DuckingTargetRule` and `RTPCRule` (`GhostDuckingRule` skips scatterers since `busId` is absent).
- **Warnings:**
  - Missing source target: `ContainerSourcesRule.ts` L50–52 **warning**.
  - Cross-bank children: `BankSystemRule.ts` L69–90 **warning** (`'Container/Scatterer "<id>" uses sounds from different banks: [...]'`).
- **Not checked by `ConsistencyChecker`:** Nested composites are permitted; cycles/self-references are **not** checked (Studio preflight must reject cycles).

**Runtime Behavior & Audited Quirks (`7dfbcb35`):**
- **Virtual session voice (`AudioRouter.ts` L257–273; `ScattererOrchestrator.ts` L36–151):**
  - `handleScatterer()` creates a virtual voice (`soundController.playVirtual(name)`) and starts a session in `ScattererOrchestrator`. Spawned child sounds are played via `this.router.play(evaluation.soundId)` and inherit routing/bus/ducking/variation from their child configs (`AudioRouter.test.ts` L1324–1343).
  - Stopping the scatterer via `router.stop(scattererId)` removes the virtual voice (`SoundController.ts` L228–230); `ScattererOrchestrator.tick()` drops the session on the next tick (already-spawned child voices finish naturally). Pausing/resuming the scatterer pauses/resumes spawning while accumulating `deltaTime` to avoid time debt (`ScattererOrchestrator.ts` L63–66).
- **Quirk 1 — Inherited `variation`, `ducking`, and `rtpc` on a Scatterer are unused at runtime (`AudioRouter.ts` L257–273):** `handleScatterer()` never calls `applyConfigToPlayback()` or `VariationResolver.apply()`. Studio should avoid exposing misleading scatterer-level `variation`/`ducking` controls (or warn if present in loaded projects). Conversely, `tail` **does** fire when `router.stop(scattererId)` runs with `allowTail: true`, because the virtual voice's `soundId` equals the Scatterer ID (`AudioRouter.ts` L180–182, L225–233).
- **Quirk 2 — Stateless source selection (`ScattererOrchestrator.ts` L82–88):** `spawn()` passes a synthetic `{ isContainer: true, mode: 'random_no_repeat', sources }` to `containerPolicy.evaluateNext()` **without** passing prior state (`currentState` is always `undefined`), so it behaves as weighted random with empty history (and therefore does **not** trigger Container's 2-source `random_no_repeat` infinite loop).
- **Polyphony & 3D positioning (`ScattererOrchestrator.ts` L43, L78–80, L92–110):** Omitting `maxPolyphony` disables the spawn cap (`isDefined(session.config.maxPolyphony)` is false, though the backing array is preallocated to length `16`). `scatterDistance` generates random polar coordinates on the XZ plane (`y = 0`) and calls `soundController.setPosition(id, x, 0, z)` (only audible as 3D positioning when the spawned child leaf sound enables `spatial`).

---

### 11.5 Cross-Cutting Contracts: `BankSystemRule`, Manifests, Events, Mutual Exclusivity & Safe Rename

#### Bank Membership & Asset Manifest Matrix (All Sound Kinds at `7dfbcb35`)

| Sound Kind | `busId` (`SoundMapRule.ts`) | `BankSystemRule.ts` (L54–64) | `sound-manifest.json` & `audio-sizes.json` (`OrphanManifestRule.ts`) | `aliases.json` | Cross-Bank Child Warning (`BankSystemRule.ts` L69–90) |
|---|---|---|---|---|---|
| **Leaf** | Required | **Required (exact 1 bank)** | **Required** (own key) | Yes (when enabled) | N/A |
| **SmartLoop** *(M8)* | Required | **Required (exact 1 bank)** | **Required** (own key) | Yes (when enabled) | N/A |
| **Layered** | Required | **Required (exact 1 bank)** *(not exempted at L55)* | **MUST NOT emit** (own key triggers orphan warning; layers reference child keys) | **MUST NOT emit** | Not emitted by Console *(Studio may warn)* |
| **Container** | Optional (override) | **Exempt** (omit from banks) | **MUST NOT emit** | **MUST NOT emit** | **Warning** (direct `sources` across >1 bank) |
| **Switch** | Optional (override) | **Exempt** (omit from banks) | **MUST NOT emit** | **MUST NOT emit** | Not emitted by Console *(Studio may warn)* |
| **Scatterer** | **Forbidden** (error) | **Exempt** (omit from banks) | **MUST NOT emit** | **MUST NOT emit** | **Warning** (direct `sources` across >1 bank) |

- **Orphaned manifest entries & RAM quota:** `OrphanManifestRule.ts` (L16–58) never marks a composite sound's own key as referenced, so any manifest entry emitted for a `Container`, `Layered`, `Switch`, or `Scatterer` ID produces a warning (`'Manifest sound "<key>" is not referenced in SoundMap'`). `RamQuotaRule.ts` (L18–33) iterates over `manifest` only, so composites contribute `0` MiB directly (their leaf children are accounted for once via their own manifest entries). `verify.mjs` (L224–231) additionally asserts every `manifest[*].url` exists on disk under `--package-dir`.
- **Empty `banks: {}`:** `BankSystemRule.ts` L11–14 emits a warning (`'No banks defined...'`).

#### Events, `tail`, Ducking, Spatial & Mutual Exclusivity

- **`EventsRule` (`EventsRule.ts` L103–137; `ValidationContext.ts` L112–115):**
  - `play`, `stop`, `pause`, `resume` call `checkTargetExists`, which accepts any key in `soundMap` (all 4 composites included) or `manifest` with 0 errors and 0 warnings.
  - **Runtime caveat (`AudioRouter.ts` L170–205, L235–255; `AudioEventOrchestrator.ts` L167–201):** `play` works for all 4 composite kinds (returning `PlaybackId` or `PlaybackId[]`, both tracked by `handlePlayAction` when `tags` are present so `cancel_pending` stops them). However, `stop`/`pause`/`resume` targeting a string `SoundId` match `soundController.getSoundId(playbackId) === target`: this works for `Leaf` and `Scatterer` (virtual voice ID = scatterer ID), but is a **no-op at runtime** for `Container`, `Layered`, and `Switch` (whose active voices are registered under the resolved leaf child IDs).
- **`tail` (`AudioRouter.ts` L211–233):** Not validated by `ConsistencyChecker`. A `Leaf` (or `Scatterer`) may target a composite sound as its `tail` (`spawnTailForPlayback()` calls `this.play(config.tail)`), whereas `tail` authored *on* a `Container` or `Switch` is never triggered at runtime.
- **`DuckingTargetRule` (`DuckingTargetRule.ts` L9–38) & `GhostDuckingRule` (`GhostDuckingRule.ts` L15–46):** `DuckingTargetRule` checks `'ducking' in cfg` for all sound kinds (errors on unknown bus or `sidechain.enabled !== true`). `GhostDuckingRule` checks any sound with both `ducking` and a valid `busId` (`Leaf`, `Layered`, and `Container`/`Switch` when `busId` is set; skips `Scatterer` and bus-less `Container`/`Switch`).
- **`SpatialSettingsRule` (`SpatialSettingsRule.ts` L10–43):** Checks `'spatial' in cfg` on any entry, but `spatial` and `hasPanner` are declared only on leaf `ISoundConfig` in TS/`schema.json` and read only from leaf child configs at runtime. Studio must not emit `spatial` or `hasPanner` on composite sounds.
- **Mutual exclusivity of sound-kind flags:**
  - `SmartLoop` has **no** `isSmartLoop` boolean flag (`ValidationContext.isSmartLoop` L130 checks `'smartLoop' in cfg`).
  - Neither Draft-07 `schema.json` (`AnySoundConfig` uses `anyOf` L370–391 with no `additionalProperties: false` on any sound config) nor `ConsistencyChecker` (`SoundMapRule.ts` L55–57 runs all 7 sub-rules independently) enforces mutual exclusivity of `isContainer`, `isLayered`, `isSwitch`, `isScatterer`, and `smartLoop`.
  - Furthermore, `AudioRouter.play()` (`isContainer > isLayered > isSwitch > isScatterer > Leaf`) and `OrphanManifestRule` (`isLayered > isContainer/isScatterer > isSwitch > isSmartLoop > Leaf`) resolve overlapping flags in **conflicting orders**.
  - Studio's single-kind `SoundKind` model guarantees strict mutual exclusivity and emits at most one composite discriminator flag per `soundMap` entry.

#### M5.1 Safe Rename Cross-References Required in M6

- **`rename_sound(old_id, new_id)`** — in addition to existing `sounds.<id>.tail`, `banks.<bankId>.sounds[idx]`, and `events.<eventId>.actions[idx].target` (`play`/`stop`/`pause`/`resume`), M6 must also update:
  1. `Container`: `sounds.<id>.sources[idx]` (both bare `SoundId` and weighted `{ id, weight }` entries).
  2. `Layered`: `sounds.<id>.layers[idx].src`.
  3. `Switch`: `sounds.<id>.switches[<stateKey>]` (map values only; keys are state/threshold identifiers, not sound IDs) and `sounds.<id>.defaultSwitch`.
  4. `Scatterer`: `sounds.<id>.sources[idx]` (bare and weighted entries) and `sounds.<id>.sync.referenceTrackId` (when `sync` is present, future-proofing for M8).
  - **Leaf-only `explicit_stem_mapping` guard:** `StudioCore::rename_sound()` must only update `explicit_stem_mapping = asset_stem != new_id` on `Leaf` sounds (never on composite sounds, which have no `asset_stem`).
- **`rename_bus(old_id, new_id)`** — must update `sound.bus_id` whenever `Some(old_id)` across `Leaf`, `Layered`, and optional-override `Container`/`Switch` sounds (skipping `Scatterer`), plus `sound.ducking.target` on all sound kinds supporting `ducking`.
- **`rename_bank`, `rename_snapshot`, `rename_event`:** No new composite sound references (`banks.<bankId>.sounds[]` already holds `Layered` IDs transparently).

---

### 11.6 Cross-Format Mapping, Backward Compatibility & M6-vs-M7/M8 Boundary Summary

- **Combined JSON (`scenegrid.config.json`):** Composite sounds serialize inside `soundMap` with their exact discriminator (`isContainer: true`, `isLayered: true`, `isSwitch: true`, `isScatterer: true`) and schema-required properties; they are omitted from `manifest` and `precalculatedSizes`. `Layered` sound IDs appear in 1 bank in `banks`; `Container`/`Switch`/`Scatterer` IDs are omitted from `banks`.
- **Split JSON (`buses.json`, `snapshots.json`, `sound-map.json`, `events.json`, `banks.json`, `sound-manifest.json`, `audio-sizes.json`):** Identical per-domain shapes; no new split files are added in M6.
- **ES / TypeScript Barrel (`SoundMap.ts`, `BankManifest.ts`, `index.ts`, ...):**
  - `SoundMap.ts` wraps the normalized `soundMap` JSON in `export default <json> as const;` (including stringified numeric switch keys such as `"0": "kickDrum"`, which satisfy `Record<string | number, SoundId>`).
  - **Opt-in `SceneGridRegistry['SoundIds']` (`keyof typeof SoundMap`):** Automatically includes all composite sound IDs with zero changes to `index.ts` augmentation syntax (`AudioEngine.play`/`stop`/`pause`/`resume` autocomplete composite IDs alongside leaf IDs).
- **Backward compatibility for M1–M5 `.studio.json` & golden outputs:**
  - All new composite fields on `SoundConfig` must be additive and optional (`#[serde(default, skip_serializing_if = "Option::is_none")]`), while preserving seamless deserialization of existing M1–M5 leaf `SoundConfig` entries (`kind: "leaf"`, string `bus_id`, string `asset_stem`) so existing fixtures (`minimal-valid`, `multi-bus-basic`, `m3-mixing-and-events`) deserialize without migration and export **byte-identical** Combined JSON, Split JSON, TS Barrel, and `aliases.json` outputs.
- **M6-vs-M7/M8 boundary summary:**
  - **M6 vs. M7 (`rtpcManifest`):** `Switch.switchGroup` requires no `rtpcManifest` in M6 (`SwitchSoundRule.ts` L13 skips lookup when `rtpcManifest` is empty `{}`). Inline `rtpc` on composite sounds remains deferred to M7.
  - **M6 vs. M8 (`SmartLoop`):** `Scatterer.sync` requires `referenceTrackId` to target a `SmartLoop` sound (`ScattererSoundRule.ts` L49–60), so `sync` cannot pass `ConsistencyChecker` until M8 lands; M6 exports scatterers with `sync` omitted and rejects/defers `sync` in preflight until M8 introduces `SmartLoop`.

---

## 12. M7 Audited Contract — RTPC Parameters, Curves & Dynamic Modulation (Pinned at `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`)

> **Audit scope:** Read-only inspection of `rapt0p7/scenegrid-console` at pinned commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5` (`@scene-grid/engine@0.3.0`) via `git show` / `git grep` covering `packages/mcp-server/generated/schema.json` (Draft-07), `@scene-grid/engine` and `@scene-grid/shared` TypeScript ports/math, `ConsistencyChecker` validation rules and tests (`RTPCManifestRule`, `RTPCRule`, `MultiplicativeVetoesRule`, `BusesRule`, `SnapshotsRule`, `SoundMapRule`, `SwitchSoundRule`, `EventsRule`, `SmartLoopRule`, `MusicFSMRule`), runtime consumers (`RTPCManager`, `InstanceRTPCBinder`, `ConditionEvaluator`, `AudioEventOrchestrator`, `MixerStateResolver`, `MixerTransitionEngine`, `AudioBusSystem`, `AudioBus`, `AudioRouter`, `SoundController`, `SoundInstance`, `NodeChain`, `AutomationEngine`, `AudioEngine`), and `examples/` prior to M7 Rust, MCP, or Slint implementation.

### 12.1 Global `rtpcManifest` & `RTPCManifestRule`

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Application/Ports/IAudioEngineConfig.ts` (L17)
- `packages/engine/src/Kernel/RTPC/Ports/IRTPCManifest.ts` (`IGlobalRTPCParameterConfig` L3–7, `IRTPCManifest` L9)
- `packages/engine/src/Kernel/RTPC/Ports/IRTPCManager.ts` (L3–10)
- `packages/shared/src/Types/Branded.ts` (`GameParamId` L14, `Milliseconds` L28)
- `packages/mcp-server/generated/schema.json` (`IAudioEngineConfig.rtpcManifest` L21–23, `GameParamId` L219–221, `IRTPCManifest` L988–993, `IGlobalRTPCParameterConfig` L994–1007)
- `packages/engine/src/Domain/Validation/Core/ValidationContext.ts` (L31)
- `packages/engine/src/Domain/Validation/Rules/RTPCManifestRule.ts` (L5–29) & `__tests__/RTPCManifestRule.test.ts` (L6–60)
- `packages/engine/src/Kernel/RTPC/RTPCManager.ts` (L6–146)
- `packages/engine/src/Application/AudioEngine.ts` (L142–147, L272, L411–413, L426–438, L808)

**Draft-07 `schema.json` & TypeScript Port Constraints:**
- Top-level `IAudioEngineConfig.rtpcManifest?: IRTPCManifest` is **optional** (`schema.json` L21–23; omitted from top-level `required`).
- `IRTPCManifest` (`schema.json` L988–993): dictionary `Record<GameParamId, IGlobalRTPCParameterConfig>` (`additionalProperties: $ref #/definitions/IGlobalRTPCParameterConfig`; no key length or pattern constraint in `schema.json`).
- `IGlobalRTPCParameterConfig` (`IRTPCManifest.ts` L3–7; `schema.json` L994–1007) has **only 3 optional fields** (no `required` array, no numeric bounds, and **no `min`/`max` range fields**):
  - `attack?: Milliseconds` (`number`, **milliseconds**, not seconds).
  - `release?: Milliseconds` (`number`, **milliseconds**, not seconds).
  - `defaultValue?: number`.
- An empty entry `{}` is schema-valid and rule-valid (`RTPCManifestRule.test.ts` L26–28).

**`ConsistencyChecker` (`RTPCManifestRule.ts`) — Errors vs. Warnings:**
- **Errors only** (zero warnings emitted by `RTPCManifestRule`):
  - `ValidationContext` defaults omitted `rtpcManifest` to `{}` (`ValidationContext.ts` L31).
  - If `rtpcManifest` is defined, asserts it is a plain `object` (`RTPCManifestRule.ts` L9).
  - For each `[gameParamId, config]`: asserts `config` is a required plain `object` (L14); when defined, asserts `attack`, `release`, and `defaultValue` are each `number` (L16–26).
- **Schema vs. `RTPCManifestRule` gaps:**
  - Neither `schema.json` nor `RTPCManifestRule` rejects negative `attack` or `release`, empty parameter ID keys `""`, non-finite numbers (invalid in JSON anyway), or exceeding `RTPCManager`'s `MAX_PARAMS = 1024` capacity (`RTPCManager.ts` L6).
  - Studio preflight should enforce non-empty parameter IDs, finite `defaultValue`, finite `attack >= 0` and `release >= 0` (ms), and guard against `> 1024` parameters.

**Runtime Evaluation & Smoothing (`AudioEngine.ts` & `RTPCManager.ts`):**
- **Initialization order (`AudioEngine.ts` L272, L426–438):** When `config.rtpcManifest` is defined, `initRTPC()` iterates entries and calls `setValue(param, config.defaultValue)` (if defined) **before** `configureParam(param, config.attack ?? 0, config.release ?? 0)`. Because `attack`/`release` start at `0` in `Float32Array`, initial `defaultValue` snaps immediately without slewing on startup; omitted `defaultValue` leaves `current = 0`, `target = 0`. *(During `_hotReloadConfig()`, previously configured `attack`/`release` are already active, so updating `defaultValue` slews.)*
- **Omitted/unregistered parameters (`RTPCManager.ts` L35–46, L80–85, L137–145):** `getValue(name, defaultValue = 0)` returns `defaultValue` (`0` for all engine callers) when `name` has never been registered. Calling `setValue()` on an undeclared parameter dynamically allocates a slot up to `MAX_PARAMS = 1024` (hard typed-array cap; exceeding 1024 silently writes out-of-bounds). Values and slew times are stored in `Float32Array` (32-bit float precision).
- **Exponential 1-pole slew smoothing (`RTPCManager.ts` L10, L102–135; `AudioEngine.ts` L808):**
  - Ticks at `RTPCManager.TICK_DIVIDER = 3`.
  - Uses `attack` (ms) when `target > current` and `release` (ms) when `target < current`.
  - `slewTimeMs <= 0` snaps immediately (`current = target`).
  - `slewTimeMs > 0` computes `timeConstant = slewTimeMs / 1000 / 5` (~5τ ≈ 99.3% settling time over `slewTimeMs`), `alpha = 1 - Math.exp(-deltaTimeSec / Math.max(0.001, timeConstant))`, and `current = c + (t - c) * alpha`, snapping when `Math.abs(c - t) < 1e-4`.
  - `setValue()` skips work when `target === value` (L37) and immediately assigns `current = value` only when `attack <= 0 && release <= 0` (L41–45).

---

### 12.2 Inline `rtpc` Bindings, Curves (`Point2D[]` & Presets), `RTPCRule`, and `MultiplicativeVetoesRule`

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/IRTPCConfig.ts` (L9–23)
- `packages/shared/src/Math/MathCurve.ts` (`Point2D` L1–4, `MathCurveType` L6, `MathCurvePresetDefinition` L8–14, `MathCurveDefinition` L16)
- `packages/shared/src/Math/rtpcMath.ts` (`evaluateRTPCCurve` L15–67) & `__tests__/rtpcMath.test.ts`
- `packages/engine/src/Domain/BusSystem/Ports/IBuses.ts` (L9)
- `packages/engine/src/Domain/Mixer/Ports/IMixerTransitionEngine.ts` (`MixerState.buses[BusId].rtpc` L12)
- `packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts` (`IBaseSoundConfig.rtpc` L21; `ISoundConfig` L54; `ISmartLoopSoundConfig` L73; `IContainerSoundConfig` L87; `ISwitchSoundConfig` L100; `ILayeredSoundConfig` L115; `IScattererSoundConfig` L140)
- `packages/mcp-server/generated/schema.json` (`IBus.rtpc` L118–137, `IRTPCConfig` L194–218, `MathCurveDefinition`/`Point2D`/`MathCurvePresetDefinition`/`MathCurveType` L222–277, `MixerState.buses.*.rtpc` L317–336, `ISoundConfig.rtpc` L404–423, `IContainerSoundConfig.rtpc` L704–723, `ILayeredSoundConfig` L796–817, `ISwitchSoundConfig.rtpc` L848–867, `IScattererSoundConfig.rtpc` L903–922)
- `packages/engine/src/Domain/Validation/Rules/RTPCRule.ts` (L13–80) & `__tests__/RTPCRule.test.ts`
- `packages/engine/src/Domain/Validation/Rules/MultiplicativeVetoesRule.ts` (L8–37) & `__tests__/MultiplicativeVetoesRule.test.ts`
- `packages/engine/src/Domain/Validation/Rules/BusesRule.ts` (L55), `SnapshotsRule.ts` (L60), `SoundMapRule.ts` (L53)
- `packages/engine/src/Infrastructure/busSystem/AudioBusSystem.ts` (L84–89, L306, L418–420) & `AudioBus.ts` (L50, L70–75, L185–204, L230–245, L255–403)
- `packages/engine/src/Domain/Mixer/MixerStateResolver.ts` (L59, L103–128) & `MixerTransitionEngine.ts` (L64–66, L150–181)
- `packages/engine/src/Domain/Router/AudioRouter.ts` (L95–97, L165, L257–273, L313–320, L355, L398–404)
- `packages/engine/src/Domain/Managers/InstanceRTPCBinder.ts` (L17–82)
- `packages/engine/src/Infrastructure/loader/SoundController.ts` (L446–456), `Infrastructure/instance/SoundInstance.ts` (L149–189), `Infrastructure/nodes/NodeChain.ts` (L38–66), `Infrastructure/automation/AutomationEngine.ts` (L127–144)

#### Entity Support Matrix (`schema.json` vs. `ConsistencyChecker` vs. Runtime)

| Entity | Declared in TS & `schema.json`? | Validated by `RTPCRule`? | Runtime Support & Confirmed Quirks (`7dfbcb35`) |
|---|---|---|---|
| **Bus (`IBus.rtpc`)** | **Yes** (`IBuses.ts` L9; `schema.json` L118–137) | **Yes** (`BusesRule.ts` L55) | **Supported** (`AudioBusSystem.ts` L418–420; `AudioBus.ts` L189–345). Effective targets: `gain`, `filterFrequency` *(additive quirk below)*, `sendLevel` *(existing-send-only quirk below)*. **`pan` and `pitch` are no-ops** on buses. |
| **Snapshot (`snapshots.<id>.buses.<busId>.rtpc`)** | **Yes** (`IMixerTransitionEngine.ts` L12; `schema.json` L317–336; example in `examples/verticalLayeringSnapshot.json` L8–38) | **Yes** (`SnapshotsRule.ts` L60) | **Supported** (`MixerStateResolver.ts` L103–128; `MixerTransitionEngine.ts` L176–179), **with 2 critical discrepancies:** (1) `schema.json` does **not** allow `null` for snapshot `rtpc` or target entries even though `MixerStateResolver.resolveRtpc()` accepts `null` — Studio must never emit `null` in snapshot `rtpc`; (2) `MixerTransitionEngine.forceInstantTransition()` (L150–161) **never calls `bus.bindRTPC()`**, so the initial snapshot activation (`isInitialized === false`) or any `duration <= 0` transition skips snapshot RTPC binding until a `duration > 0` transition runs! |
| **Sound — `Leaf` (`ISoundConfig.rtpc`)** | **Yes** (`ISoundConfig.ts` L21, L54; `schema.json` L404–423) | **Yes** (`SoundMapRule.ts` L53) | **Supported** (`AudioRouter.ts` L95–97, L165 -> `InstanceRTPCBinder.ts`). Effective targets: `gain`, `pitch`, `pan` *(only with `hasPanner: true` and no truthy `spatial`)*. **`filterFrequency` is effectively dead** (no voice filter created from config) and **`sendLevel` is ignored** (`InstanceRTPCBinder.ts` L35). |
| **Sound — `Container` (`IContainerSoundConfig.rtpc`)** | **Yes** (`ISoundConfig.ts` L87; `schema.json` L704–723) | **Yes** (`SoundMapRule.ts` L53) | **Supported** (`AudioRouter.ts` L313–320): bound additively to resolved child playback after child's own `rtpc`. Same instance target behavior as `Leaf`. |
| **Sound — `Switch` (`ISwitchSoundConfig.rtpc`)** | **Yes** (`ISoundConfig.ts` L100; `schema.json` L848–867) | **Yes** (`SoundMapRule.ts` L53) | **Supported** (`AudioRouter.ts` L398–404): bound additively to resolved child playback after child's own `rtpc`. Same instance target behavior as `Leaf`. |
| **Sound — `Scatterer` (`IScattererSoundConfig.rtpc`)** | **Yes** (`ISoundConfig.ts` L140; `schema.json` L903–922) | **Yes** (`SoundMapRule.ts` L53) | **Ignored at runtime** (`AudioRouter.ts` L257–273): `handleScatterer()` never calls `applyConfigToPlayback()`. Spawned children use only their own child sound `rtpc`. Studio should omit/avoid exposing scatterer-level `rtpc` (or emit a quirk warning if present). |
| **Sound — `Layered` (`ILayeredSoundConfig`)** | **No** (`ISoundConfig.ts` L115–120; `schema.json` L796–817; does not extend `IBaseSoundConfig`) | *(Accidental via `(cfg as ISoundConfig).rtpc` cast in `SoundMapRule.ts` L53)* | Not part of the declared schema/TS contract (`additionalProperties` is simply not `false` in `schema.json`). **Studio must NOT emit `rtpc` on `Layered` sounds.** |
| **Sound — `SmartLoop` (`ISmartLoopSoundConfig`, M8)** | **No** (`ISoundConfig.ts` L73–85; `schema.json` L522–587) | *(Accidental via cast in `SoundMapRule.ts` L53)* | Not part of the declared schema/TS contract. Deferred to M8 (`SmartLoop` uses `magnets[].condition` instead of inline `rtpc`). |

#### Exact `IRTPCConfig` & Curve Shape (`schema.json` & TypeScript Ports)

- **Map keyed by target property (not an array):** Inline `rtpc` is `Partial<Record<RTPCTargetProperty, IRTPCConfig>>`. Consequently, an entity can bind at most **one** `IRTPCConfig` per target property (e.g., at most one `sendLevel` binding targeting one `sendTargetBus` per bus/snapshot).
- **Exact allowed `RTPCTargetProperty` keys (5):** `"gain" | "filterFrequency" | "pan" | "pitch" | "sendLevel"`.
- **Exact `IRTPCConfig` properties (`IRTPCConfig.ts` L18–23; `schema.json` L194–218):**
  - `gameParam` (**required**, `string` / `GameParamId`) — exact key is **`gameParam`** (not `param` or `paramId`).
  - `curve` (**required**, `anyOf: [Point2D[], MathCurvePresetDefinition]`).
  - `sendTargetBus` (optional in `schema.json`, `string` / `BusId`) — required by `RTPCRule` for `sendLevel`, **forbidden** by `RTPCRule` for all other targets.
  - `smoothing` (optional, `number` / `Milliseconds`) — no `minimum` in `schema.json`; runtime defaults to `50` ms (`AudioBus.ts` L196; `InstanceRTPCBinder.ts` L69).
- **Curve union (`MathCurve.ts` L1–16; `schema.json` L222–277) — presets and piecewise points are mutually exclusive forms of `curve`:**
  1. **Piecewise array (`Point2D[]`):** JSON array of `{ "x": number, "y": number }` objects (`Point2D`, `"required": ["x", "y"]` — **objects, not `[x, y]` tuples**).
     - `schema.json` has **no `minItems`**; `RTPCRule` requires `length >= 2`.
     - Neither `schema.json` nor `RTPCRule` enforces sorted `x`, unique `x`, or a maximum point count.
  2. **Preset object (`MathCurvePresetDefinition`):** `{ "type": MathCurveType, "minX": number, "maxX": number, "minY": number, "maxY": number }` with **all 5 fields required** (`schema.json` L269).
     - Exact `MathCurveType` enum (4): `"linear" | "logarithmic" | "exponential" | "s-curve"`.
     - Neither `schema.json` nor `RTPCRule` enforces `minX < maxX` (and `minY > maxY` is valid for descending/inverted curves).

#### `ConsistencyChecker` (`RTPCRule.ts` L13–80) — Errors vs. Warnings

- **Errors only** (zero warnings emitted by `RTPCRule`):
  - Non-object `rtpc` map -> type error (L16).
  - Unknown target property key (not in the 5 `RTPCTargetProperty` strings) -> error + skips entry (L27–30).
  - Missing/non-string `gameParam` -> error + skips entry (L34).
  - Defined non-number `smoothing` -> type error (L36–38; negative values not rejected by Console).
  - Missing `curve` -> error (L41–42).
  - Array `curve`: `length < 2` -> error (`'... has invalid curve (needs >= 2 points).'`, L44–45); otherwise asserts each `curve[i].x` and `curve[i].y` is required `number` (L47–50).
  - Object `curve` with `'type' in curve`: `type` must be `string` in `['linear', 'logarithmic', 'exponential', 's-curve']` (L55–60), and `minX`, `maxX`, `minY`, `maxY` must each be required `number` (L61–64). Any other value -> type error (L65–67).
  - `sendTargetBus`:
    - When target is `'sendLevel'`: absent -> error (`"... is missing 'sendTargetBus'."`, L70–71); not in `config.buses` -> error (`'... references unknown bus "<bus>".'`, L72–73).
    - When target is NOT `'sendLevel'` and `sendTargetBus` is defined -> error (`"... specifies 'sendTargetBus', but target property is not 'sendLevel'."`, L75–77).
- **Critical `RTPCRule` gaps (vs. naive assumptions and runtime):**
  1. **`RTPCRule` NEVER checks `gameParam` against `config.rtpcManifest`!** Even when `rtpcManifest` is non-empty, `RTPCRule` only asserts `typeof gameParam === 'string'` (`RTPCRule.ts` L34). Studio preflight should validate that every inline `gameParam` exists in `project.rtpc_manifest` (or report a clear error/diagnostic so authored projects stay self-consistent).
  2. **`RTPCRule` is entity-agnostic:** It does not reject bus no-op targets (`pitch`, `pan`) on buses/snapshots, sound-ignored targets (`sendLevel`, `filterFrequency`) on sounds, or scatterer-ignored `rtpc`.
  3. **`sendLevel` static-send / self-send gap:** `RTPCRule` does not check whether `sendTargetBus === busId` (self-send) or whether the bus/snapshot actually defines a static send to `sendTargetBus` (required at runtime!).
  4. **Curve geometry gap:** `RTPCRule` does not check `minX < maxX` on presets, duplicate `x` coordinates in piecewise arrays, or `smoothing >= 0`. Studio preflight should enforce finite numbers, `smoothing >= 0`, `minX < maxX` on presets, and strictly ascending/unique `x` on `Point2D[]`.

#### `MultiplicativeVetoesRule` (`MultiplicativeVetoesRule.ts` L8–37) — Exact Semantics & Severity

- **Severity: WARNINGS ONLY** (never emits errors — **however**, warnings fail `verify.mjs --fail-on-warnings`!).
- **Pass 1 — Base Buses (L12–22):**
  - Collects every `busId` where `Boolean(busCfg.rtpc?.gain)` is truthy into `rtpcGainBuses`.
  - **Trigger 1 (`[Orchestration Rule]` warning):** If `busCfg.gain !== undefined && busCfg.gain < 1` (strictly `< 1`; `gain === 1`, `gain > 1`, and `undefined` do **not** warn):
    `'[Orchestration Rule] Bus "<busId>" is RTPC-driven for gain, but its base gain is <gain>. RTPC values will be scaled down. Consider setting base gain to 1.0.'`
- **Pass 2 — Snapshots (L24–35):**
  - For every `[snapshotId, snapshot]` with `snapshot.buses` defined and every `[busId, busState]` in `snapshot.buses`:
  - **Trigger 2 (`[Multiplicative Veto]` warning):** If `rtpcGainBuses.has(busId) && busState.gain !== undefined && busState.gain !== 1` (fires for **any** `gain !== 1`, both `< 1` and `> 1`; only `gain === 1` or `undefined` is silent):
    - `action = busState.gain === 0 ? 'MUTES' : 'SCALES'`.
    - `'[Multiplicative Veto] Snapshot "<snapshotId>" explicitly <MUTES|SCALES> gain (<gain>) for bus "<busId>", which is RTPC-driven. This overrides the RTPC curve (Final = <gain> * RTPC).'`
- **Exact boundary conditions (for 100% Studio parity):**
  - Only considers **base bus** `buses.<busId>.rtpc.gain` (does **not** trigger when `rtpc.gain` is declared only on a snapshot bus, as in `examples/verticalLayeringSnapshot.json`).
  - Only considers the `gain` target (never `sendLevel`, `filterFrequency`, `pan`, `pitch`, or sound-level `rtpc`).
  - **Schema interaction:** Because Draft-07 `schema.json` L338 requires numeric `gain` on every `snapshots.<id>.buses.<busId>` entry, any snapshot overriding `filter`, `sends`, or `rtpc` on a bus that has base `rtpc.gain` must set snapshot `gain: 1.0` to pass `verify.mjs --fail-on-warnings`.

#### Runtime Curve Evaluation & Target Application Quirks (`7dfbcb35`)

1. **`evaluateRTPCCurve()` (`packages/shared/src/Math/rtpcMath.ts` L15–67):**
   - **Strict clamping (no extrapolation):** Piecewise clamps `input <= first.x -> first.y` and `input >= last.x -> last.y` (L29–30); presets clamp `input <= minX -> minY` and `input >= maxX -> maxY` (L45–46).
   - **Per-call sort on piecewise arrays:** Allocates and sorts `[...curve].sort((a, b) => a.x - b.x)` on every evaluation (L23).
   - **Duplicate `x` zero-division (`NaN`) hazard:** If two adjacent interior points share `p1.x === p2.x === inputValue` (with `first.x < inputValue < last.x`), `(inputValue - p1.x) / (p2.x - p1.x)` evaluates `0 / 0 = NaN` (L36–37). Studio preflight must reject duplicate `x` values and normalize points sorted ascending by `x`.
   - **Degenerate preset `minX >= maxX`:** Never interpolates; collapses to a step function (`<= minX -> minY`, `> minX -> maxY`, L45–46). Studio preflight should enforce `minX < maxX` (while allowing `minY > maxY` for inverted curves).
   - **Exact preset easing formulas (`t = (x - minX) / (maxX - minX)`, L48–66):**
     - `'linear'`: `t`
     - `'logarithmic'`: `Math.log10(1 + 9 * t)`
     - `'exponential'`: `t * t`
     - `'s-curve'`: `t * t * (3 - 2 * t)` (cubic Hermite smoothstep)
     - Output: `minY + eased * (maxY - minY)`.
2. **Bus target quirks (`AudioBus.ts` L50, L70–75, L189–403):**
   - `gain`: Multiplicative `clamp(logical * rtpc, 0, 4)`, linear ramp (L315–320).
   - `filterFrequency`: **Additive offset**, NOT absolute Hz (`clamp(filterFrequency.logical + filterFrequency.rtpc, 20, 20_000)`, exponential ramp, L322–337). **Critical quirk:** `targetParams.filterFrequency.logical` is initialized to `20_000` (L72) and is **not** seeded from `config.filter.frequency` in `coldStart()` (L453–479) or `applyNewFilter()` (L418–445) — only `updateFilterParams()` writes it (L237). Thus positive RTPC outputs clamp at `20_000` Hz on a cold-started bus unless negative offsets are authored, and buses without a biquad filter silently no-op (L323).
   - `sendLevel`: Multiplicative `clamp((state.logical ?? 0) * state.rtpc, 0, 4)`, linear ramp (L281–291, L387–403). **Critical quirk:** If `sendTargetBus` is not already present in static `buses.<id>.sends` (or active snapshot `sends`) with non-zero gain, `state.logical` defaults to `0` and `state.targetNode` is `undefined`, so no send node is ever created (`sendLevel` RTPC can only modulate an existing non-zero send!).
   - `pan`: **Dead / no-op on buses** — `AudioBus.ts` L50 declares `private readonly pannerNode: StereoPannerNodeLike | null = null;` and never assigns it, so `applyPanTarget()` (L340) always returns early.
   - `pitch`: **Explicit no-op on buses** (`AudioBus.ts` L293–295: `case 'pitch': break;`).
   - All bus/sound RTPC ticks run at `RTPCManager.TICK_DIVIDER = 3` (`AudioEngine.ts` L808–820).
3. **Sound instance target quirks (`InstanceRTPCBinder.ts` L35–72; `SoundInstance.ts` L149–189; `NodeChain.ts` L38–66; `AutomationEngine.ts` L127–144):**
   - `gain`: Sets voice `#chain.gainParam` directly via `AutomationEngine.safeExponentialRamp()` (which safely clamps `<= 0` via `DIGITAL_SILENCE = 0.000_01` + 5 ms linear ramp to `0`).
   - `pitch`: Sets `playbackRate` directly via linear ramp (`SoundInstance.ts` L160–166).
   - `pan`: Works **only** when the voice has a 2D `StereoPannerNode` (`hasPanner: true` AND no truthy `spatial`); if `hasPanner` is omitted/false or shadowed by 3D `spatial`, `SoundInstance.ts` L170 (`'pan' in panner`) silently no-ops.
   - `filterFrequency`: **Effectively dead on config-driven sounds in `7dfbcb35`** — `NodeChain.mainFilterNode` returns `null` unless `NodeChain.setFilters()` is called (`NodeChain.ts` L64–66), and no config field or `AudioEngine`/`SoundInstance` path ever passes `initialFilters` or calls `setFilters()`.
   - `sendLevel`: **Explicitly ignored on sounds** (`InstanceRTPCBinder.ts` L35–37).

---

### 12.3 `set_rtpc` Event Action & Action-Level `condition` Predicates (`EventsRule`, `AudioEventOrchestrator`, `ConditionEvaluator`)

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/IEventConfig.ts` (`IBaseEventAction` L20–25, `ISetRtpcAction` L48–52, `IEventConfig` L136–138)
- `packages/shared/src/Types/Condition.ts` (`ConditionOperator` L3, `IConditionConfig` L5–10)
- `packages/mcp-server/generated/schema.json` (`IConditionConfig` L621–638, `ConditionOperator` L639–642, `IEventConfig` L1014–1025, `ISetRtpcAction` L1204–1234)
- `packages/engine/src/Domain/Validation/Rules/EventsRule.ts` (L63–99, L135–150) & `__tests__/EventsRule.test.ts`
- `packages/engine/src/Domain/Orchestration/AudioEventOrchestrator.ts` (L42, L87–104, L132–162, L229–231, L282–307)
- `packages/engine/src/Domain/Shared/Evaluators/ConditionEvaluator.ts` (L4–67)

**1. `set_rtpc` Action (`ISetRtpcAction`):**
- **Draft-07 `schema.json` & TS (`IEventConfig.ts` L48–52; `schema.json` L1204–1234):**
  - Required fields: `type: "set_rtpc"`, `param: GameParamId` (`string`), `value: number`.
  - Optional fields: **only** inherited `IBaseEventAction` fields (`delay`, `probability`, `condition`, `tags`).
  - **No ramp/duration/transition field exists on `set_rtpc`:** smoothing is controlled solely by `rtpcManifest[param].attack` / `release` at runtime (`AudioEventOrchestrator.ts` L229–231 calls `this.rtpcAdapter.setValue(action.param, action.value)`).
- **`EventsRule` (`EventsRule.ts` L135–150) — Errors only** (zero warnings):
  - `param`: required `string`. If `context.config.rtpcManifest && Object.keys(context.config.rtpcManifest).length > 0 && !(param in context.config.rtpcManifest)` -> error: `'Event "<eventId>" uses unknown RTPC param "<param>" at <actionPath>.'`. (Skips manifest lookup when `rtpcManifest` is omitted or empty `{}`.)
  - `value`: required `number`.

**2. `condition` Predicate (`IConditionConfig`):**
- **Attachment level — Action-level ONLY (NOT event-level):**
  - `IEventConfig` (`IEventConfig.ts` L136–138; `schema.json` L1014–1025) has **only** `{ actions: EventAction[] }`.
  - `condition?: IConditionConfig` lives strictly on **`IBaseEventAction`** (`events.<eventId>.actions[i].condition`) and is available on all 16 `EventAction` variants (including `set_rtpc` itself).
- **Exact `IConditionConfig` shape (`Condition.ts` L3–10; `schema.json` L621–642) — flat single predicate (no compound `AND`/`OR`/`NOT` combinators):**
  - `param` (**required**, `string` / `GameParamId`).
  - `operator` (**required**, `string` / `ConditionOperator`) — exact field name is **`operator`** (not `op`), exact 6 enum strings: `"==" | "!=" | ">" | ">=" | "<" | "<="`.
  - `value` (**required**, `number`).
  - `hysteresis` (optional, `number`; no `minimum` in `schema.json`).
- **`EventsRule` (`EventsRule.ts` L63–99) — Errors only** (zero warnings):
  - Asserts `condition` is a plain `object`.
  - `param`: required `string`; when `Object.keys(context.config.rtpcManifest).length > 0` and `!(param in context.config.rtpcManifest)` -> error: `'Event "<eventId>" uses unknown RTPC param "<param>" in condition at <conditionPath>.'`.
  - `operator`: required `string`; must be one of `['==', '!=', '>', '>=', '<', '<=']` -> error `'Invalid operator "<op>" at <conditionPath>.operator.'`.
  - `value`: required `number`.
  - `hysteresis` (when defined): optional `number`; `< 0` -> error `'Action at "<conditionPath>.hysteresis" cannot be negative.'` (`0` is valid).
- **Runtime Evaluation Nuances (`AudioEventOrchestrator.ts` L87–104, L132–162, L282–307; `ConditionEvaluator.ts` L5–66):**
  - **Evaluation timing:** `shouldExecuteAction()` evaluates `condition` **immediately on `postEvent()`**, *before* `probability` and *before* scheduling `delay > 0` (conditions are **not** re-evaluated when a delayed action later fires).
  - **Stateful hysteresis (`AudioEventOrchestrator.ts` L42, L282–301; `ConditionEvaluator.ts` L12–41):** Tracks `previouslyMet` per `IConditionConfig` object identity in a `WeakMap` (default `false`). With `hysteresis > 0` (`lower = value - hysteresis`, `upper = value + hysteresis`):
    - `>` and `>=`: `previouslyMet ? actual >= lower : actual >= upper` (both use `>=`).
    - `<` and `<=`: `previouslyMet ? actual <= upper : actual <= lower` (both use `<=`).
    - `==`: dead-band `actual >= lower && actual <= upper` (stateless).
    - `!=`: outside-band `actual < lower || actual > upper` (stateless).

---

### 12.4 Interaction with M6 (`Switch.switchGroup`) & Atomic Safe Rename (`rename_rtpc`, `rename_bus`)

**1. `Switch.switchGroup` Enforcement Transition (`SwitchSoundRule.ts` L11–17; `ValidationContext.ts` L31):**
- Exact upstream rule:
  `if (typeof cfg.switchGroup === 'string' && Object.keys(context.config.rtpcManifest).length > 0) { if (!(cfg.switchGroup in context.config.rtpcManifest)) context.addError(...); }`
- **Severity: ERROR** (not warning) as soon as `rtpcManifest` contains at least 1 parameter.
- In M6 (`rtpcManifest` omitted/`{}`), `SwitchSoundRule` skips the check (0 errors, 0 warnings). Once M7 populates `rtpcManifest`, **every** `Switch.switchGroup`, `set_rtpc.param`, and `action.condition.param` must exist in `rtpcManifest` or `ConsistencyChecker` fails with errors.
- *(Note M8 contrast: `SmartLoopRule.ts` L99–106 uses the same non-empty `rtpcManifest` guard for `magnets[].condition.param`, whereas `MusicFSMRule.ts` L158 checks `isAbsent(context.config.rtpcManifest[cond.param])` unconditionally even when `rtpcManifest` is empty.)*

**2. Complete `GameParamId` Reference Inventory for Atomic `StudioCore::rename_rtpc(old_id, new_id)`:**
- **M1–M7 (must all be refactored atomically in 1 Undo/Redo step by `rename_rtpc` in M7):**
  1. `project.rtpc_manifest` map key (`old_id` -> `new_id`).
  2. `buses.<busId>.rtpc.<target>.game_param` (all 5 `RTPCTargetProperty` entries on every bus).
  3. `snapshots.<snapshotId>.buses.<busId>.rtpc.<target>.game_param` (all 5 `RTPCTargetProperty` entries on every snapshot bus).
  4. `sounds.<soundId>.rtpc.<target>.game_param` (across `Leaf`, `Container`, `Switch`, and `Scatterer` if present).
  5. `sounds.<soundId>.switch_group` (on every `Switch` sound).
  6. `events.<eventId>.actions[i].param` (on every `set_rtpc` action).
  7. `events.<eventId>.actions[i].condition.param` (on every action with `condition`, across all action types).
- **M8 future references (keep in lockstep when M8 lands):**
  8. `sounds.<soundId>.smartLoop.magnets[i].condition.param` (`ISmartLoopSoundConfig` / `IMagnetConfig`).
  9. `musicFSM.globalEdges[i].conditions[j].param` and `musicFSM.states.<stateId>.edges[i].conditions[j].param` (`IMusicFSMConfig`).
- **Companion `rename_bus(old_id, new_id)` update required in M7.2:** Must also update `send_target_bus` inside `rtpc.sendLevel` bindings on buses, snapshots, and sounds whenever `send_target_bus == old_id`.

---

### 12.5 Cross-Format Exports, `SceneGridRegistry['GameParamIds']`, Backward Compatibility & `verify.mjs` Harness

**Audited Console sources (`7dfbcb35`):**
- `examples/audio-config/RTPCManifest.ts` (L1–16)
- `examples/audio-config/index.ts` (L1–9)
- `examples/main.ts` (L9, L21, L29, L40, L141)
- `packages/engine/README.md` (L29, L44, L54)
- `packages/engine/src/Application/Ports/SceneGridRegistry.ts` (L1–9)
- `packages/engine/src/Application/Ports/IAudioEngine.ts` (`params.set`/`params.get` L44–47) & `AudioEngine.ts` (L142–147)
- Studio harness: `tools/compat-verify/verify.mjs` (`assembleSplitPayload` L52–74)

**1. Exact Cross-Format Emission & Empty-Manifest Omission Rules (Preserving M1–M6 Byte-Identity):**
- **Combined JSON (`scenegrid.config.json`):**
  - Top-level key: **`"rtpcManifest"`** (`IAudioEngineConfig.ts` L17; `schema.json` L21–23).
  - **When `project.rtpc_manifest.is_empty()`:** **Omit** `"rtpcManifest"` completely so all M1/M2/M3/M6 golden fixtures (`minimal-valid`, `multi-bus-basic`, `m3-mixing-and-events`, `m6-composite-sounds`) remain **byte-identical**.
  - Omit inline `"rtpc"` on buses/snapshots/sounds when empty, and omit `"condition"` on event actions when unset.
- **Split JSON:**
  - Filename: **`rtpc-manifest.json`** (Studio's established Split JSON kebab-case convention per Section 6 Decision #3.2; `@scene-grid/cli` emits only `sound-manifest.json` and `audio-sizes.json`, not domain split configs).
  - **When `project.rtpc_manifest.is_empty()`:** **Omit** `rtpc-manifest.json` (7 Split files, byte-identical to M1–M6).
  - **When non-empty:** Emit `rtpc-manifest.json` (8 Split files).
- **ES / TypeScript Barrel (`RTPCManifest.ts` & `index.ts`):**
  - Module filename: **`RTPCManifest.ts`** (`export default <json> as const;`), matching `examples/audio-config/RTPCManifest.ts`.
  - Barrel re-export line in `index.ts`: **`export { default as RTPCManifest } from './RTPCManifest.js';`** (matching `examples/audio-config/index.ts` L2).
  - Opt-in `SceneGridRegistry` augmentation (`emit_registry_augmentation: true`, matching `examples/main.ts` L21–31 & `packages/engine/README.md` L38–46):
    - Add `import type RTPCManifest from './RTPCManifest.js';`
    - Add `GameParamIds: keyof typeof RTPCManifest;` inside `declare module '@scene-grid/engine' { export interface SceneGridRegistry { ... } }`.
    - *(Correction note vs. Section 10.5 prose: at `7dfbcb35`, `AutocompleteGameParam` powers `AudioEngine.params.set` / `AudioEngine.params.get` — `AudioEngine.ts` L142–147, `IAudioEngine.ts` L44–47 — not `rtpc.set`/`rtpc.get`.)*
  - **When `project.rtpc_manifest.is_empty()`:** **Omit** `RTPCManifest.ts`, omit `export { default as RTPCManifest } ...`, and omit `import type RTPCManifest ...` + `GameParamIds` from `SceneGridRegistry` (per `SceneGridRegistry.ts` L3, omitted `GameParamIds` falls back cleanly to `string`). This guarantees M1–M6 golden TS barrels and existing `SceneGridRegistry` tests remain **byte-identical**.

**2. Required `tools/compat-verify/verify.mjs` Harness Update in M7:**
- Currently `assembleSplitPayload(splitDir, combinedRef)` (`tools/compat-verify/verify.mjs` L52–74) loads **only** the 7 M1–M6 Split JSON files (`sound-manifest.json`, `buses.json`, `snapshots.json`, `sound-map.json`, `events.json`, `banks.json`, `audio-sizes.json`) and **ignores `rtpc-manifest.json`**.
- **Action required in M7 (`M7.1` / `M7.4`):** Update `assembleSplitPayload()` to conditionally load `rtpc-manifest.json` when present on disk:
  ```js
  const rtpcManifestPath = path.join(splitDir, 'rtpc-manifest.json');
  if (fs.existsSync(rtpcManifestPath)) {
      payload.rtpcManifest = readJson(rtpcManifestPath);
  }
  ```
  Without this update, Split JSON golden fixtures and Split `--package-dir` exports with `rtpc-manifest.json` would silently skip `RTPCManifestRule` and would fail to trigger `SwitchSoundRule` / `EventsRule` `rtpcManifest` checks during Split verification.

---

## 13. M8 Audited Contract — SmartLoop, `sequencer`, `Scatterer.sync`, `musicFSM` & Music Event Actions (Pinned at `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`)

> **Audit scope:** Read-only git-plumbing inspection of `rapt0p7/scenegrid-console` strictly at pinned commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5` (`@scene-grid/engine@0.3.0`) across all four contract layers: (1) Draft-07 `packages/mcp-server/generated/schema.json`, (2) `@scene-grid/engine` and `@scene-grid/shared` TypeScript ports and `SceneGridRegistry.ts`, (3) `ConsistencyChecker` validation rules and unit tests (`SmartLoopRule`, `MusicFSMRule`, `QuantizeRule`, `ScattererSoundRule`, `EventsRule`, `SoundMapRule`, `BankSystemRule`, `OrphanManifestRule`, `RamQuotaRule`, `DuckingTargetRule`, `GhostDuckingRule`, `SpatialSettingsRule`), and (4) runtime engine classes (`Sequencer`, `AudioGrid`, `SmartLoopTransitionPolicy`, `MusicConductor`, `MusicFsmEvaluator`, `ScattererOrchestrator`, `AudioEventOrchestrator`, `AudioRouter`, `SoundRegistry`, `SoundController`, `AudioEngine`) plus `examples/audio-config/`.

### 13.1 `SmartLoop` Sound (`SoundKind::SmartLoop`)

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts` (`IMagnetConfig` L62–71, `ISmartLoopSoundConfig` L73–85, `AnySoundConfig` L149–155)
- `packages/shared/src/Types/Musical.ts` (`GridDivision` L3, `QuantizeType` L5–10), `packages/shared/src/Types/Condition.ts` (`ConditionOperator` L3, `IConditionConfig` L5–10), `packages/shared/src/Types/Branded.ts` (`RegionId` L12, `Milliseconds` L28, `Samples` L30, `BPM` L32, `Beats` L34, `Pulses` L36)
- `packages/mcp-server/generated/schema.json` (`ISmartLoopSoundConfig` L522–577, `BPM` L578–580, `Beats` L581–583, `Samples` L584–586, `IMagnetConfig` L587–617, `RegionId` L618–620, `IConditionConfig` L621–638, `ConditionOperator` L639–642, `QuantizeType` L643–684, `GridDivision` L685–688, `Pulses` L689–691)
- `packages/engine/src/Domain/Validation/Core/ValidationContext.ts` (`isSmartLoop` L130–132)
- `packages/engine/src/Domain/Validation/Rules/SmartLoopRule.ts` (L10–125) & `__tests__/SmartLoopRule.test.ts`, `QuantizeRule.ts` (L7–75) & `__tests__/QuantizeRule.test.ts`, `SoundMapRule.ts` (L44–57), `BankSystemRule.ts` (L54–64), `OrphanManifestRule.ts` (L47–48), `RamQuotaRule.ts` (L18–33)
- `packages/engine/src/Domain/Orchestration/Sequencer.ts` (L40–655), `AudioGrid.ts` (L6–105), `SmartLoopTransitionPolicy.ts` (L8–82), `Domain/Router/AudioRouter.ts` (L86–98, L104–168), `Domain/Configuration/SoundRegistry.ts` (L9–27), `Infrastructure/loader/SoundController.ts` (L105–157, L345–347), `Application/AudioEngine.ts` (L290–298, L475, L515–559)
- `examples/audio-config/SoundMap.ts` (L67–84), `BankManifest.ts` (L6), `sound-manifest.json` (L154–156), `audio-sizes.json` (L10), `aliases.json` (L11)

**Draft-07 `schema.json` & TypeScript Port Constraints:**
- **Discriminator:** Unlike composite sounds, `ISmartLoopSoundConfig` has **no** boolean discriminator flag (`isSmartLoop` does not exist). Identity is strictly `'smartLoop' in cfg` (`ValidationContext.ts` L130–132; `Sequencer.ts` L112, L179, L389, L520).
- **Top-level shape (`ISoundConfig.ts` L73–85; `schema.json` L522–577):** `ISmartLoopSoundConfig` does **not** extend `IBaseSoundConfig`. Exactly 2 top-level properties exist (`"required": ["busId", "smartLoop"]`, L576):
  - `busId`: `BusId` (`string`) — **required**.
  - `smartLoop`: `object` — **required** (`"required": ["regions"]`, L573):
    - `regions`: `Record<RegionId, [startSample: Samples, endSample: Samples, preEntry?: Milliseconds, tail?: Milliseconds]>` — **required**.
    - `bpm`: `BPM` (`number`) — optional (no bounds in `schema.json`).
    - `beatsPerBar`: `Beats` (`number`) — optional (no `timeSignature` object exists; only scalar `beatsPerBar`).
    - `crossfade`: `Milliseconds` (`number`) — optional.
    - `magnets`: `IMagnetConfig[]` — optional array.
- **Fields NOT declared on `ISmartLoopSoundConfig`:** No `type`, `rtpc`, `ducking`, `spatial`, `hasPanner`, `tail`, `variation`, `isLoop`, `voice`, `markers`, or `segments`. Although `SoundMapRule.ts` L53 / `DuckingTargetRule` / `GhostDuckingRule` / `SpatialSettingsRule` and `AudioRouter.applyConfigToPlayback()` L86–98 would inspect stray properties (because `schema.json` omits `"additionalProperties": false`), **Studio must not emit `rtpc`, `ducking`, `spatial`, `hasPanner`, `tail`, `variation`, `isLoop`, or `voice` on `SmartLoop` sounds**.
- **CRITICAL Draft-07 `schema.json` Tuple Requirement on `smartLoop.regions` (`schema.json` L543–564):**
  - TypeScript (`ISoundConfig.ts` L81) declares `[startSample: Samples, endSample: Samples, preEntry?: Milliseconds, tail?: Milliseconds]`, `SmartLoopRule.ts` L26–44 accepts 2 to 4 numbers, and `examples/audio-config/SoundMap.ts` L73–81 uses 2-element arrays (`[1057706, 1763630]`).
  - **However, Draft-07 `schema.json` L544 & L563 enforces `"minItems": 4, "maxItems": 4`** with all 4 positional items (`startSample`, `endSample`, `preEntry`, `tail`) required! Any 2- or 3-element region tuple **fails Ajv `schema.json` validation** (`verify.mjs` fails).
  - **Studio M8 Export Rule:** Studio **must always serialize every `smartLoop.regions.<regionId>` tuple with all 4 numbers `[startSample, endSample, preEntryMs, tailMs]`**, emitting `0` when `preEntry` or `tail` is unset. `Sequencer.calculateRegionTiming()` (L554) already defaults omitted `preEntry` and `tail` to `0`, so `[start, end, 0, 0]` is behaviorally identical at runtime and satisfies both `schema.json` and `ConsistencyChecker`.
- **`IMagnetConfig` (`ISoundConfig.ts` L62–71; `schema.json` L587–617):**
  - **Required (4, L616):** `region: RegionId`, `targetRegion: RegionId`, `condition: IConditionConfig`, `quantize: QuantizeType`.
  - **Optional (4):** `transitionRegionName?: RegionId`, `crossfadeDuration?: Milliseconds`, `tailDuration?: Milliseconds`, `offsetMode?: "None" | "Relative" | "Inverted"`.
  - **Condition field name:** Exact key is **`param`** (`IConditionConfig`, `Condition.ts` L5–10; `schema.json` L621–642), **not** `gameParam`, with `operator: "==" | "!=" | ">" | ">=" | "<" | "<="`, `value: number`, and optional `hysteresis?: number`.
- **Musical & Timing Units:**
  - `regions[id][0..1]` (`startSample`, `endSample`): **`Samples`** (sample frames relative to `AudioContext.sampleRate`, NOT bars/beats/seconds).
  - `regions[id][2..3]` (`preEntry`, `tail`), `smartLoop.crossfade`, `magnet.crossfadeDuration`, `magnet.tailDuration`: **`Milliseconds`**.
  - `bpm`: beats per minute; `beatsPerBar`: beats per bar; `QuantizeType` `ExactPulse.pulseOffset`: **`Pulses`** (relative to `sequencer.ppqn`, default `960`).

**Manifest, Bank, RAM Quota & Composite Cycle Impact (Confirmed):**
- `SmartLoop` **owns its own direct WAV asset** (1:1 canonical `SoundId`, identical to `Leaf`) and references **zero** child `SoundId`s:
  - **`sound-manifest.json`:** **Required** under its own `SoundId` (`AudioEngine.createSoundRegistry()` L515–523 registers only `manifest` keys; `Sequencer.scheduleRegion()` L527 calls `controller.play(soundId, { when, offset, duration })` which resolves `soundRegistry.get(soundId)`).
  - **`OrphanManifestRule.ts` L47–48:** Explicitly marks `key` as referenced for `context.isSmartLoop(cfg)`.
  - **`BankSystemRule.ts` L54–64:** Not exempted at L55 -> **must belong to exactly 1 bank** (`examples/audio-config/BankManifest.ts` L6 includes `'smartLoop'`).
  - **`audio-sizes.json` & `RamQuotaRule.ts` L18–33:** Accounted for via its `manifest` entry and pre-first-dot stem; triggers the `> 15.0 MB` warning if large (`examples/audio-config/audio-sizes.json` L10 lists `fmod-kurs: 28.26 MB`).
  - **`aliases.json`:** Emitted identically to `Leaf` (`examples/audio-config/aliases.json` L11).
  - **Composite cycle checks:** Because `SmartLoop` holds no child `SoundId` references, it is a terminal node in the sound reference graph and cannot introduce composite cycles. (`Layered.layers[].src`, `Container.sources[]`, `Switch.switches`, and `Scatterer.sources[]` can target a `SmartLoop` without violating `ConsistencyChecker`, though triggering it through `AudioRouter.play()` bypasses `Sequencer` and plays the full buffer linearly.)

**`ConsistencyChecker` (`SmartLoopRule.ts` L10–125, `SoundMapRule.ts`, `QuantizeRule.ts`) — Errors vs. Warnings:**
- **Errors only** (zero warnings emitted by `SmartLoopRule`):
  - `busId`: required string existing in `config.buses` (`SoundMapRule.ts` L44–50).
  - `smartLoop`: required plain object (L15); `bpm` and `crossfade` optional numbers (L17–18).
  - `regions`: required plain object (L20); each `regions[regionId]` must be an array of 2..4 numbers with `range[0] < range[1]` (L24–45).
  - `magnets` (when defined): optional array of objects (L59–123); each item checks required string `region` and `targetRegion` (L72–73), `quantize` via `QuantizeRule` (`required: true`, L74), optional string `transitionRegionName` (L76), optional numbers `crossfadeDuration` and `tailDuration` (L77–78), optional enum `offsetMode` in `['None', 'Relative', 'Inverted']` (L80–91), required object `condition` (L94) with required string `param` (checked against `rtpcManifest` **only when `Object.keys(rtpcManifest).length > 0`**, L99–106), required string `operator` (L109), required number `value` (L110), and optional number `hysteresis >= 0` (L112–121).
- **Confirmed `SmartLoopRule` gaps (closed by `schema.json` or Studio preflight):**
  1. `beatsPerBar` is **never checked** by `SmartLoopRule` (not even type-checked).
  2. Empty `regions: {}` is not rejected by `SmartLoopRule` or `schema.json`.
  3. No bounds checks on `bpm > 0`, `beatsPerBar > 0`, `crossfade >= 0`, `preEntry >= 0`, `tail >= 0`, `crossfadeDuration >= 0`, `tailDuration >= 0`, `startSample >= 0`, integer samples, or `endSample <= wav.sample_frames`.
  4. `magnet.region`, `magnet.targetRegion`, and `magnet.transitionRegionName` are **never checked against `smartLoop.regions`!**
  5. `magnet.condition.operator` is only checked for `typeof === 'string'` (not enum-checked against the 6 operators — unlike `EventsRule` L83–86; `schema.json` enforces the enum).

**Runtime Behavior & Nuances (`Sequencer.ts`, `SmartLoopTransitionPolicy.ts`, `SoundController.ts`, `AudioEngine.ts`):**
- **Sample-rate context quirk (`AudioEngine.ts` L475; `SoundController.ts` L345–347; `Sequencer.ts` L344, L555):** `AudioEngine.initCoreContext()` creates `new AudioContextManager(44_100)`, and `Sequencer` divides `startSample`/`endSample` by `this.controller.getSampleRate()` (`AudioContext.sampleRate`), **not** the source WAV's sample rate. If a 48 kHz WAV is resampled by a 44.1 kHz context, raw source-WAV sample indices drift. Studio preflight should emit a non-blocking warning when a `SmartLoop` WAV's `sample_rate != 44_100`.
- **Inconsistent omitted-`bpm` defaults (`Sequencer.ts` L183 vs. L236):** `getPlaybackInfo()` defaults omitted `bpm` to **`120`**, whereas `calculateTransitionTargetTime()` defaults omitted `bpm` to **`60`**! (`beatsPerBar` consistently defaults to `4` in both and in `AudioGrid.ts` L7.) Studio preflight should emit a warning (or default explicitly to `120`) when `bpm` is omitted on a `SmartLoop`.
- **`resolveTransitionCrossfade()` (`Sequencer.ts` L244–249):** When `options.quantize === 'Immediate'`, `smartLoop.crossfade` is ignored and crossfade defaults to `options.crossfadeDuration ?? 0`; for non-`Immediate` quantize modes it falls back `options.crossfadeDuration ?? config.smartLoop.crossfade ?? 0`.
- **Region `preEntry` / `tail` scheduling (`Sequencer.ts` L554–572):** `preEntry` starts the voice early (`targetTime - preEntrySec`, offset `max(0, logicalOffsetSec - preEntrySec)`), except when `startOffsetSec > 0` (`offsetMode` `'Relative'`/`'Inverted'`), where `preEntrySec` is forced to `0` (L560). `tail` extends playback duration past `endSample` while `nextScheduleTime` advances strictly by `logicalDurationSec` so consecutive loop iterations overlap smoothly.
- **Magnet evaluation (`Sequencer.ts` L386–415; `SmartLoopTransitionPolicy.ts` L25–81):** Runs at `Sequencer.TICK_DIVIDER = 2` only while `track.state === LoopState.LOOPING`. Iterates `magnets` in array order (first match wins), skips `magnet.region !== currentRegion` and `magnet.targetRegion === currentRegion`, maintains stateful per-index `magnetStates[i]` for `ConditionEvaluator` hysteresis, and triggers `transitionTo` with `interruptable: true` (L61).

---

### 13.2 `sequencer` / `sequencer.ppqn` & Remaining Top-Level `IAudioEngineConfig` Fields

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Application/Ports/IAudioEngineConfig.ts` (L11–31)
- `packages/mcp-server/generated/schema.json` (`IAudioEngineConfig` L5–66, `sequencer` L49–57, `remoteSyncUri` L58–60, `loaderOptions` L61–63, `IAudioBufferLoaderOptions` L1730–1763)
- `packages/engine/src/Domain/Validation/Ports/IConsistencyCheckerPayload.ts` (L12–23), `ValidationContext.ts` (L26–37)
- `packages/engine/src/Application/AudioEngine.ts` (L291–298, L395–424)
- `packages/engine/src/Domain/Orchestration/Sequencer.ts` (L51, L187, L239), `AudioGrid.ts` (L8, L19, L62–104)

**Complete Top-Level `IAudioEngineConfig` Audit (All 15 Fields at `7dfbcb35`):**
- **Covered in M1–M7 (11):** `manifest`, `buses`, `snapshots`, `soundMap`, `rtpcManifest`, `events`, `banks`, `globalVoiceLimit`, `seed`, `ramQuotaMb`, `precalculatedSizes`.
- **New in M8 (2):** `musicFSM` (Section 13.3) and `sequencer` (below).
- **Remaining host/infrastructure-only fields (2 — intentionally excluded from Studio authoring payloads):**
  - `remoteSyncUri?: string` (`IAudioEngineConfig.ts` L29; `schema.json` L58–60) — Inspector WebSocket telemetry endpoint (`AudioEngine.ts` L443).
  - `loaderOptions?: IAudioBufferLoaderOptions` (`IAudioEngineConfig.ts` L30; `schema.json` L61–63, L1730–1763) — host SSRF/network security policy (`allowedDomains`, `allowLoopback`, non-JSON-serializable function `customValidator`).

**Exact `sequencer` Contract:**
- **Schema & TS (`IAudioEngineConfig.ts` L26–28; `schema.json` L49–57):**
  ```json
  "sequencer": {
      "type": "object",
      "properties": {
          "ppqn": {
              "type": "number",
              "enum": [96, 192, 480, 960]
          }
      }
  }
  ```
- **Allowed values:** Strictly the 4-value enum **`96 | 192 | 480 | 960`** (all exact multiples of `8`, ensuring `Math.floor(ppqn / divisionFactor)` in `AudioGrid.getNextDivisionTime()` L97 is exact for `'1/4'`, `'1/8'`, `'1/16'`, `'1/32'`). Arbitrary positive integers fail `schema.json`.
- **Default & omission behavior:** Runtime defaults omitted `sequencer` or omitted `ppqn` to **`960`** (`Sequencer.ts` L51, L239; `AudioGrid.ts` L8). When unset in Studio (`None`), Studio **must omit `"sequencer"` completely** so all M1–M7 golden fixtures remain byte-identical.
- **Validation gap:** `sequencer` is absent from `IConsistencyCheckerPayload` (L12–23) and `ValidationContext` (L26–37), so `ConsistencyChecker` performs **zero** checks on `sequencer.ppqn`; Draft-07 `schema.json` is the sole upstream validator.
- **Runtime usage (`AudioGrid.ts` L62–104):** `getTimeAtPulse(p) = startTime + (60 * p) / (bpm * ppqn)`, `getPulseAtTime(t) = t <= startTime ? 0 : Math.round(((t - startTime) * bpm * ppqn) / 60)`. `sequencer.ppqn` is read once at `AudioEngine.init()` (L296) and is **not** updated by `_hotReloadConfig()` (L395–424).

---

### 13.3 `musicFSM` (Interactive Music Finite State Machine)

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/IMusicFSMConfig.ts` (`IMusicFSMConfig` L11–15, `IMusicStateNode` L17–23, `IMusicTransitionEdge` L25–33)
- `packages/mcp-server/generated/schema.json` (`IMusicFSMConfig` L1628–1648, `MusicStateId` L1649–1651, `IMusicTransitionEdge` L1652–1681, `IMusicStateNode` L1682–1705)
- `packages/engine/src/Domain/Validation/Rules/MusicFSMRule.ts` (L11–165) & `__tests__/MusicFSMRule.test.ts` (L1–690)
- `packages/engine/src/Domain/Orchestration/MusicConductor.ts` (L15–164), `MusicFsmEvaluator.ts` (L4–42), `Ports/IConductorState.ts` (L3–12)
- `packages/engine/src/Application/AudioEngine.ts` (L120, L186–190, L767–770, L845–847) & `Application/Ports/IAudioEngine.ts` (L33–249)
- `examples/audio-config/MusicFSM.ts` (L1–82), `examples/main.ts` (L43, L102)

**Draft-07 `schema.json` & TypeScript Port Constraints:**
- **`IAudioEngineConfig.musicFSM?: IMusicFSMConfig`** (optional; **must be omitted when unconfigured** — empty `{}` passes `MusicFSMRule` L15 but **fails `schema.json`** L1647!).
- **`IMusicFSMConfig` (`IMusicFSMConfig.ts` L11–15; `schema.json` L1628–1648) — all 3 fields required:**
  - `initialState`: `MusicStateId` (`string`) — **required**.
  - `globalEdges`: `IMusicTransitionEdge[]` — **required** (may be `[]`; wildcard/any-state transitions evaluated *before* current-state edges).
  - `states`: `Record<MusicStateId, IMusicStateNode>` — **required**.
- **`IMusicStateNode` (`IMusicFSMConfig.ts` L17–23; `schema.json` L1682–1705) — 4 required, 1 optional:**
  - `id`: `MusicStateId` (`string`) — **required** (must equal its `states` map key).
  - `soundId`: `SoundId` (`string`) — **required** (must reference a `SmartLoop` in `soundMap`).
  - `sequencerRegion`: `RegionId` (`string`) — **required** (must exist in `soundMap[soundId].smartLoop.regions`).
  - `edges`: `IMusicTransitionEdge[]` — **required** in `schema.json` L1704 (may be `[]`).
  - `activeSnapshot`: `SnapshotId` (`string`) — optional (must exist in `config.snapshots`).
- **`IMusicTransitionEdge` (`IMusicFSMConfig.ts` L25–33; `schema.json` L1652–1681) — 4 required, 3 optional:**
  - `targetState`: `MusicStateId` (`string`) — **required** (must exist in `musicFSM.states`).
  - `conditions`: `IConditionConfig[]` — **required** (logical AND of flat RTPC predicates using **`param`**, `operator`, `value`, optional `hysteresis`).
  - `syncRule`: `QuantizeType` — **required** (all 5 `QuantizeType` forms).
  - `interruptable`: `boolean` — **required** (exact spelling **`interruptable`**, not `interruptible`).
  - `crossfadeDuration`: `Milliseconds` (`number`) — optional.
  - `transitionRegionName`: `RegionId` (`string`) — optional (must exist in `soundMap[states[targetState].soundId].smartLoop.regions` when non-empty).
  - `stingerId`: `SoundId` (`string`) — optional (must exist in `config.soundMap`).
- **No edge `priority` field exists:** Precedence is strictly array order (`globalEdges` first, then `states[currentStateId].edges`; first edge whose `conditions` all pass wins — `MusicFsmEvaluator.ts` L8–28).

**`ConsistencyChecker` (`MusicFSMRule.ts` L11–165) — Errors ONLY (ZERO Warnings):**
- Early return when `musicFSM` is absent or `{}` (L15).
- **Checked errors (with exact formats verified against `MusicFSMRule.test.ts`):**
  - `musicFSM.initialState` required string (L20) and key in `fsm.states` (L28–30: `'musicFSM.initialState "<id>" is missing from states dictionary.'`).
  - `musicFSM.globalEdges` required array (L21); `musicFSM.states` required object (L23–25: `'musicFSM.states must be an object.'`).
  - Per state `node`: object check (L47–49); `soundId` required string existing in `soundMap` (L52–55) and satisfying `isSmartLoop` (L64–68: `'<nodePath>.soundId "<id>" is linked to MusicFSM, but its config type in soundMap is NOT smartLoop.'`); `sequencerRegion` required string existing in `soundCfg.smartLoop.regions` (L57–62); optional `activeSnapshot` string existing in `config.snapshots` (L71–79: `'<nodePath>.activeSnapshot "<snap>" does not exist in global snapshots configuration.'`); `edges` optional array (`assertArray(..., true)` L81 — softer than `schema.json` L1704).
  - Per edge (`validateMusicEdge` L90–164): object check (L96–98); `targetState` required string existing in `fsm.states` (L101–107: `'<path>.targetState "<id>" points to a non-existent state node.'`, returns early if missing); `syncRule` validated via `QuantizeRule` (`required: true`, L109); non-empty `transitionRegionName` checked against `soundMap[targetNode.soundId].smartLoop.regions` (L111–136); optional `stingerId` string checked against `config.soundMap` only (L138–144 — does not check `manifest`); `conditions` required array of objects (L146–155) where each `cond.param` is a required string checked **unconditionally** against `context.config.rtpcManifest` (L157–161: `'<condPath>.param "<param>" is missing from global RTPCManifest.'` — **fires even when `rtpcManifest` is omitted or empty `{}`, unlike `SwitchSoundRule`/`EventsRule`/`SmartLoopRule`!**).
- **Confirmed `MusicFSMRule` validation gaps (vs. `schema.json` and runtime):**
  1. Never checks `node.id` (required by `schema.json` L1704; runtime assigns `this.state.currentStateId = targetNode.id` at `MusicConductor.ts` L162, so a mismatched `node.id !== stateId` corrupts FSM state!).
  2. Never checks `edge.interruptable` (required boolean in `schema.json` L1680) or `edge.crossfadeDuration` (type / `>= 0`).
  3. Never checks `cond.operator`, `cond.value`, or `cond.hysteresis` inside `edge.conditions[i]`.
  4. Never rejects empty `conditions: []` (which vacuously evaluates to `true` every tick!).

**Runtime Behavior & Critical `MusicConductor` Quirks (`7dfbcb35`):**
- **Lifecycle & API (`AudioEngine.ts` L120, L186–190, L767–770, L845–847):** Instantiated and ticked at `MusicConductor.TICK_DIVIDER = 1` only when `config.musicFSM` is present. Does **not** auto-start; host calls `audio.conductor.start()`. `AudioEngine.conductor` exposes only `start()` (omits `MusicConductor.stop()` L67–78) and is omitted from the `IAudioEngine` interface. No `EventAction` controls the conductor, and `_hotReloadConfig()` does not reload `musicFSM`.
- **Quirk 1 — `condition.hysteresis` is IGNORED in `MusicConductor` (`MusicConductor.ts` L105–108):** `checkCondition` calls `ConditionEvaluator.evaluate(value, cond.operator, cond.value)` with only 3 arguments (dropping `cond.hysteresis` and `previouslyMet`). Studio preflight should emit a quirk warning if `hysteresis` is authored on a `musicFSM` edge condition.
- **Quirk 2 — `globalEdges` self-retriggering & vacuous empty `conditions: []` (`MusicFsmEvaluator.ts` L8–42; `MusicConductor.ts` L95–102):** `evaluateEdges()` does **not** skip `edge.targetState === currentStateId`, and `evaluateConditions([])` returns `true` unconditionally. An edge with `conditions: []` or a `globalEdge` whose condition remains true in `targetState` will re-fire `executeTransition()` on every tick! Studio preflight should warn (or error) on empty `conditions: []` and warn on `globalEdges` that can self-retrigger.
- **Quirk 3 — Multi-`SmartLoop` (`soundId`) FSM transitions do not work at runtime (`MusicConductor.ts` L110–163; `Sequencer.ts` L107–108):** `executeTransition()` calls `sequencer.transitionTo({ soundId: targetNode.soundId, ... })` without stopping `currentNode.soundId` or calling `playLoop` on an idle `targetNode.soundId`. Because `Sequencer.transitionTo()` returns early when `track.state === LoopState.IDLE`, switching between two different `SmartLoop` tracks silently fails while the old track keeps looping. All states in a `musicFSM` at `7dfbcb35` should share a single `SmartLoop` `soundId` (as in `examples/audio-config/MusicFSM.ts`); Studio preflight should warn if states reference multiple distinct `soundId`s.
- **Quirk 4 — Quantized stinger & `activeSnapshot` timing race (`MusicConductor.ts` L116–160; `Sequencer.ts` L115, L174):** `executeTransition()` calls `sequencer.transitionTo(...)` *before* calling `sequencer.playStinger(...)` (L128) and `sequencer.getPlaybackInfo(currentNode.soundId)` (L135). When `syncRule` schedules more than `lookaheadWindowSec` (`0.1` s) ahead, `transitionTo()` leaves `track.state === LoopState.TRANSITIONING`, for which `getPlaybackInfo()` (L174) returns `null`! Consequently, the stinger fires immediately (`delay: 0`) and `pendingMixer.executionTime` falls back to `currentTime` (activating `activeSnapshot` on the next tick instead of on the quantized beat/bar).
- **Quirk 5 — Mixer layer `'music_fsm'` (`MusicConductor.ts` L19–20, L54–60, L86–92):** `activeSnapshot` activates on layer `'music_fsm'` at priority `100` (`PRIORITY.OVERLAY`), fade `0` ms on `start()` and `edge.crossfadeDuration ?? 0` ms on transitions. Transitioning to a state without `activeSnapshot` (or calling `stop()`) never clears `'music_fsm'`. Also `state.isTransitioning` is only set when `targetNode.activeSnapshot` is defined (L159).

---

### 13.4 `Scatterer.sync` (Deferred from M6 → M8)

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/ISoundConfig.ts` (`IScattererSyncConfig` L131–134, `IScattererSoundConfig` L136–147)
- `packages/mcp-server/generated/schema.json` (`IScattererSoundConfig` L894–975, `IScattererSyncConfig` L976–987, `QuantizeType` L643–691)
- `packages/engine/src/Domain/Validation/Rules/ScattererSoundRule.ts` (L37–63) & `__tests__/ScattererSoundRule.test.ts`, `QuantizeRule.ts` (L7–75)
- `packages/engine/src/Domain/Orchestration/ScattererOrchestrator.ts` (L42, L68–71, L113–142)

**Contract Summary & Completeness Check:**
- **Completeness from M6:** `sync` is the **only** `IScattererSoundConfig` field still unimplemented after M6/M7 (all other fields — `isScatterer`, `sources`, `spawnRate`, `scatterDistance`, `maxPolyphony`, plus inherited `IBaseSoundConfig` caveats — were audited in Section 11.4). In `studio-core`, `ScattererSyncConfig` (`crates/studio-core/src/scenegrid/model.rs` L738–743) currently stores `quantize: serde_json::Value` as a lossless placeholder and upgrades to strongly typed `QuantizeType` in M8.1a.
- **Exact wire shape (`schema.json` L976–987, `"required": ["quantize", "referenceTrackId"]`):**
  - `quantize`: `QuantizeType` (`"Immediate" | "NextBeat" | "NextBar" | { "type": "NextGridDivision", "division": "1/4" | "1/8" | "1/16" | "1/32" } | { "type": "ExactPulse", "pulseOffset": number }`).
  - `referenceTrackId`: `SoundId` (`string`).
- **Validation (`ScattererSoundRule.ts` L37–63):** Validates `sync.quantize` via `QuantizeRule` (`required: true`, L42) and unconditionally requires `sync.referenceTrackId` to exist in `soundMap` AND satisfy `isSmartLoop` (even when `quantize === "Immediate"`). Zero warnings.
- **Runtime behavior (`ScattererOrchestrator.ts` L68–71, L113–142):** Draws `rawNextTime = currentTimeMs + prng.nextRange(minMs, maxMs)`. When `sync.quantize !== 'Immediate'`, calls `sequencer.getPlaybackInfo(referenceTrackId)` and snaps `rawNextTime / 1000` onto the reference track's `AudioGrid` across all 4 quantized modes (`NextBar`, `NextBeat`, `NextGridDivision`, `ExactPulse`). Falls back silently to unsnapped `rawNextTime` if the reference `SmartLoop` is `IDLE` or `TRANSITIONING` (`getPlaybackInfo()` returns `null`). Note that `spawn()` triggers `router.play()` on `tick()` without a Web Audio `when` lookahead timestamp, so timing accuracy is quantized to `EngineTicker` tick granularity.

---

### 13.5 Remaining `EventAction` Variants (Music Actions & 16-Variant Completeness Audit)

**Audited Console sources (`7dfbcb35`):**
- `packages/engine/src/Domain/Configuration/Ports/IEventConfig.ts` (`IBaseEventAction` L20–25, `IStartLoopAction` L54–58, `IStopLoopAction` L60–63, `IMusicTransitionAction` L65–71, `IPlayStingerAction` L73–78, `EventAction` L118–134)
- `packages/engine/src/Domain/Orchestration/Ports/ISequencer.ts` (`TransitionBlendMode` L19, `ITransitionToParameters` L21–26, `TransitionOptions` L28–37)
- `packages/mcp-server/generated/schema.json` (`EventAction` L1026–1077, `IStartLoopAction` L1235–1265, `IStopLoopAction` L1266–1293, `IMusicTransitionAction` L1294–1330, `TransitionOptions` L1331–1360, `IAudioGrid` L1361–1372, `TransitionBlendMode` L1373–1376, `IPlayStingerAction` L1377–1410)
- `packages/engine/src/Domain/Validation/Rules/EventsRule.ts` (L38–99, L152–221, L284–285), `QuantizeRule.ts` (L7–75)
- `packages/engine/src/Domain/Orchestration/AudioEventOrchestrator.ts` (L87–104, L132–165, L181–202, L232–251), `Sequencer.ts` (L57–173, L214–384), `AudioRouter.ts` (L147–151)

**Completeness Verification (`7dfbcb35`):**
- The `EventAction` union contains **exactly 16 variants** across `IEventConfig.ts` L118–134, `schema.json` L1026–1077, `EventsRule.ts` L103–286, and `AudioEventOrchestrator.ts` L216–277:
  - **12 already implemented (M1/M3/M7):** `play`, `stop`, `pause`, `resume`, `set_rtpc`, `set_mixer_state`, `add_mixer_modifier`, `remove_mixer_modifier`, `trigger_event`, `load_bank`, `unload_bank`, `cancel_pending`.
  - **4 remaining M8 music actions (no other variants exist):** `start_loop`, `stop_loop`, `music_transition`, `play_stinger`. *(No conductor or MusicFSM event actions exist at `7dfbcb35`.)*

**M8 Music Event Action Contract Table:**

| Action `type` | Required JSON fields | Optional JSON fields *(beyond base `delay`, `probability`, `condition`, `tags`)* | `EventsRule` Errors *(0 warnings for all 4)* | Runtime / Schema Nuances (`7dfbcb35`) |
|---|---|---|---|---|
| `start_loop` | `type`, `target` (`SoundId`), `startRegion` (`RegionId`) | — | `target` or `startRegion` missing/non-string *(does NOT check `soundMap`, `isSmartLoop`, or `regions`!)* | Calls `sequencer.playLoop(target, startRegion)`. If `tags` present, pushes `target` into `trackedPlaybacks`, **but `isTrackedPlaybackStopped()` (L164) has an inverted `===` check**, removing running tagged loops after 1 tick so `cancel_pending` cannot stop them (only cancels delayed `start_loop` actions). |
| `stop_loop` | `type`, `target` (`SoundId`) | — *(no `options`/`fadeOut`)* | `target` missing/non-string *(does NOT check `soundMap` or `isSmartLoop`!)* | Calls `sequencer.stopLoop(target)` (cancels scheduled regions immediately). |
| `music_transition` | `type`, `target` (`SoundId`), `targetRegion` (`RegionId`) | `transitionRegionName?: RegionId`, `options?: TransitionOptions` *(see below)* | `target`/`targetRegion` missing/non-string; `transitionRegionName` non-string; `options` non-object; `options.quantize` via `QuantizeRule` (`required: false`); `crossfadeDuration`/`tailDuration` non-number; `interruptable` non-boolean; `offsetMode` not in `'None'\|'Relative'\|'Inverted'` *(does NOT check `soundMap`, `isSmartLoop`, `regions`, `quantizeInterval`, `blendMode`, `grid`, or negative durations!)* | Calls `sequencer.transitionTo(...)`. See `TransitionOptions` quirks below (`grid` crashes if serialized, `blendMode` is dead, `options: {...}` without `interruptable` defaults to non-interruptable!). |
| `play_stinger` | `type`, `target` (`SoundId`) | `quantize?: QuantizeType`, `referenceTrackId?: SoundId` | `target` missing/non-string; `quantize` via `QuantizeRule` (`required: false`); `referenceTrackId` non-string *(does NOT check `target` or `referenceTrackId` exist — not even a warning!)* | Calls `sequencer.playStinger(target, quantize, referenceTrackId)`. Omitted `quantize` defaults to **`'NextBeat'`** (`Sequencer.ts` L147). Omitted `referenceTrackId` picks first `LOOPING` track; if none, plays immediately via `router.play(target, { delay: 0 })` (supports any sound kind). **Runtime bug (`Sequencer.ts` L168 + `AudioRouter.ts` L147–151):** passes absolute `ContextTime` into `router.play(..., { when: targetTime })`, where `AudioRouter` treats `options.when` as a relative delay and adds `currentTime` a second time! |

**`music_transition.options` (`TransitionOptions`, `ISequencer.ts` L28–37; `schema.json` L1331–1376):**
1. `quantize?: QuantizeType` — runtime default `'Immediate'`.
2. `quantizeInterval?: Beats` (`number`) — beat/bar multiplier for `'NextBeat'`/`'NextBar'` (`Sequencer.ts` L224, L314; default `1`; unvalidated by `EventsRule`).
3. `crossfadeDuration?: Milliseconds` (`number`) — runtime fallback `0` for `'Immediate'`, else `smartLoop.crossfade ?? 0` (`Sequencer.ts` L244–249).
4. `tailDuration?: Milliseconds` (`number`) — when defined, overrides crossfade fade-out and stops outgoing voice at `targetTime + tailDuration` (`Sequencer.ts` L289–294).
5. `interruptable?: boolean` — **default trap (`Sequencer.ts` L105, L109):** `options = { interruptable: true, quantize: 'Immediate' }` applies *only* when the entire `options` object is omitted (`undefined`). Passing `options: { quantize: 'NextBar' }` without `interruptable` evaluates `!options.interruptable === true` (non-interruptable). Studio should either always emit explicit `interruptable` when `options` is present or surface its effective default clearly in UI/docs.
6. `offsetMode?: "None" | "Relative" | "Inverted"` — phase-matches target region start offset (`Sequencer.ts` L330–356; default `'None'`).
7. `blendMode?: "overlap" | "crossfade"` (`TransitionBlendMode`) — **dead field at `7dfbcb35`** (zero runtime consumers; unvalidated by `EventsRule`).
8. `grid?: IAudioGrid` (`schema.json` L1346–1348, L1361–1372) — **runtime-only class/interface!** `schema.json` strips `IAudioGrid`'s methods and emits `{ ppqn, beatsPerBar }`, which **crashes `Sequencer.ts` L234/L314 at runtime** (`grid.getNextBarTime is not a function`). **Studio must never author or emit `options.grid`.**

**Interaction with `delay`, `probability`, `condition`, `tags`, and `quantize`:**
- All 4 music actions inherit `IBaseEventAction` (`delay >= 0`, `probability` in `[0, 1]`, `condition`, `tags: string[]`). `AudioEventOrchestrator` evaluates `condition` -> `probability` -> `delay` on `postEvent()` before invoking `Sequencer`, so `quantize` resolves *after* any `delay` expires.
- `quantize` is **not** a base-action field; it exists only on `music_transition.options.quantize` and `play_stinger.quantize` (not on `start_loop` or `stop_loop`).
- `cancel_pending` cancels delayed actions for all 4 music actions via `tags`, does not track active voices spawned by `play_stinger` or `music_transition`, and fails to stop already-running tagged `start_loop` tracks after 1 tick due to the inverted `isTrackedPlaybackStopped()` bug above.

---

### 13.6 Export Formats, Split Reassembly, ES/TS Barrel, `SceneGridRegistry` & `verify.mjs`

**Audited Console sources (`7dfbcb35`):**
- `examples/audio-config/index.ts` (L1–9), `examples/audio-config/MusicFSM.ts` (L1–82), `examples/main.ts` (L5–48)
- `packages/engine/README.md` (L25–62)
- `packages/engine/src/Application/Ports/SceneGridRegistry.ts` (L1–9)
- `packages/engine/src/Application/Ports/IAudioEngine.ts` (L44–166), `AudioEngine.ts` (L142–190)
- Studio harness: `tools/compat-verify/verify.mjs` (`assembleSplitPayload` L53–80, `POSITIVE_FIXTURES` L9–15)

**1. `SceneGridRegistry` Completeness Check (`SceneGridRegistry.ts` L1–9):**
- Exact 5 recognized keys ONLY: `SoundIds`, `EventIds`, `BankIds`, `SnapshotIds`, `GameParamIds`.
- **No `MusicStateIds`, `RegionIds`, or `BusIds` keys exist at `7dfbcb35`.** `SmartLoop` IDs automatically flow into `SoundIds: keyof typeof SoundMap`. Studio must **not** add any extra keys to `declare module '@scene-grid/engine' { export interface SceneGridRegistry { ... } }`.

**2. Cross-Format Emission & Backward-Compatibility Rules (M1–M7 Byte-Identity):**
- **Combined JSON (`scenegrid.config.json`):**
  - `soundMap` emits `SmartLoop` entries (with 4-element `[startSample, endSample, preEntry, tail]` regions) and `Scatterer.sync`.
  - `manifest`, `precalculatedSizes`, and `banks` include `SmartLoop` assets identically to `Leaf`.
  - `events` emits typed `start_loop`, `stop_loop`, `music_transition`, `play_stinger` actions.
  - Top-level `"musicFSM"`: emitted **only** when `project.music_fsm` is `Some(...)`; **omitted completely** when `None`.
  - Top-level `"sequencer"`: `{ "ppqn": <96|192|480|960> }` emitted **only** when configured; **omitted completely** when `None`.
- **Split JSON:**
  - Existing 7 core files + conditional `rtpc-manifest.json` (M7).
  - **New conditional file: `music-fsm.json`** (matching Section 6 Decision #3.2) — emitted **only** when `project.music_fsm` is `Some(...)`; omitted when `None` so M1–M7 Split exports remain byte-identical.
  - **No `sequencer.json`:** `examples/audio-config/` has no `sequencer.json`; `sequencer.ppqn` is a top-level engine scalar option alongside `ramQuotaMb`, `globalVoiceLimit`, and `seed` (emitted in Combined JSON only; host apps using Split JSON pass `sequencer: { ppqn }` directly to `new AudioEngine(...)`).
- **ES / TypeScript Barrel:**
  - **New conditional module: `MusicFSM.ts`** (`export default <json> as const;`, matching `examples/audio-config/MusicFSM.ts`) and conditional `export { default as MusicFSM } from './MusicFSM.js';` in `index.ts` (matching `examples/audio-config/index.ts` L7) — emitted **only** when `project.music_fsm` is `Some(...)`.
  - **No `Sequencer.ts`:** None exists in `examples/audio-config/` or `packages/engine/README.md`.
  - Opt-in `SceneGridRegistry` augmentation remains unchanged (exact 5 keys).

**3. Required `tools/compat-verify/verify.mjs` Updates in M8 (`M8.3`):**
- Update `assembleSplitPayload(splitDir, combinedRef)` (L53–80) to:
  1. Conditionally load `music-fsm.json` when present on disk:
     ```js
     const musicFsmPath = path.join(splitDir, 'music-fsm.json');
     if (fs.existsSync(musicFsmPath)) {
         payload.musicFSM = readJson(musicFsmPath);
     }
     ```
  2. Forward `combinedRef.sequencer` alongside `ramQuotaMb`, `globalVoiceLimit`, and `seed` (L69–77):
     ```js
     if (combinedRef.sequencer && typeof combinedRef.sequencer === 'object') {
         payload.sequencer = combinedRef.sequencer;
     }
     ```
- Append the new M8 positive fixture(s) (e.g., `'m8-music-and-smartloop'`) to `POSITIVE_FIXTURES` (L9–15).

---

### 13.7 Contract Drift & Engine Quirks Summary, Safe Rename Matrix & M8 Implementation Plan

#### Confirmed Contract Drift & Engine Quirks at `7dfbcb35`

| # | Area | Drift / Quirk | Exact `7dfbcb35` Citations | Studio M8 Mitigation |
|---|---|---|---|---|
| 1 | `SmartLoop.regions` | `schema.json` requires `minItems: 4, maxItems: 4`, whereas TS, `SmartLoopRule`, and `examples/audio-config/SoundMap.ts` allow 2..4 elements | `schema.json` L544, L563; `ISoundConfig.ts` L81; `SmartLoopRule.ts` L26–44; `SoundMap.ts` L73–81 | Always emit 4-element `[startSample, endSample, preEntryMs, tailMs]` tuples (defaulting omitted `preEntry`/`tail` to `0`). |
| 2 | `SmartLoop` BPM default | Omitted `bpm` defaults to `120` in `getPlaybackInfo()` vs. **`60`** in `calculateTransitionTargetTime()` | `Sequencer.ts` L183 vs. L236 | Preflight warns when `bpm` is omitted (or UI defaults explicit `120`). |
| 3 | `SmartLoop` sample rate | `Sequencer` divides sample indices by `AudioContext.sampleRate` (`44_100`), not source WAV sample rate | `AudioEngine.ts` L475; `SoundController.ts` L345–347; `Sequencer.ts` L344, L555 | Preflight warns if a `SmartLoop` WAV asset has `sample_rate != 44_100`. |
| 4 | `SmartLoopRule` gaps | Ignores `beatsPerBar`, empty `regions: {}`, negative durations/samples, unknown magnet `region`/`targetRegion`/`transitionRegionName`, and `condition.operator` enum | `SmartLoopRule.ts` L17–121 | Studio preflight validates all of these strictly. |
| 5 | `sequencer.ppqn` | Absent from `IConsistencyCheckerPayload` (unvalidated by `ConsistencyChecker`); enforced only by `schema.json` enum `[96, 192, 480, 960]` | `IConsistencyCheckerPayload.ts` L12–23; `schema.json` L49–57 | Model as a 4-variant Rust enum (`96 \| 192 \| 480 \| 960`); omit `sequencer` when unset. |
| 6 | `musicFSM` `{}` & `MusicFSMRule` gaps | Empty `{}` passes `MusicFSMRule` but fails `schema.json`; `MusicFSMRule` skips `node.id` (yet runtime assigns `currentStateId = targetNode.id`), allows omitted `node.edges`, skips `edge.interruptable`/`crossfadeDuration`/`conditions[].operator`/`.value`/`.hysteresis`, and checks `rtpcManifest[cond.param]` **unconditionally** even when `rtpcManifest` is empty | `MusicFSMRule.ts` L15, L47–163; `schema.json` L1628–1705; `MusicConductor.ts` L162 | Omit `musicFSM` when absent; enforce `node.id == stateId`, always emit `edges: []` & `interruptable`, enforce `rtpcManifest` membership unconditionally for FSM conditions, and validate full `IConditionConfig`. |
| 7 | `MusicConductor` hysteresis | `checkCondition()` passes only `(value, operator, target)` — `condition.hysteresis` is ignored at runtime | `MusicConductor.ts` L105–108 | Preflight emits quirk warning when `hysteresis` is set on a `musicFSM` condition. |
| 8 | `MusicConductor` self-retrigger & empty `conditions` | `evaluateEdges()` does not guard `targetState === currentStateId` on `globalEdges`, and `conditions: []` vacuously returns `true` every tick | `MusicFsmEvaluator.ts` L8–42; `MusicConductor.ts` L95–102 | Preflight errors/warns on empty `conditions: []` and warns on potentially self-retriggering `globalEdges`. |
| 9 | Multi-`SmartLoop` `musicFSM` | `executeTransition()` calls `transitionTo(targetNode.soundId)` without stopping old track or starting idle target track -> cross-`SmartLoop` transitions silently fail | `MusicConductor.ts` L110–125; `Sequencer.ts` L107–108 | Preflight warns when `musicFSM.states` reference more than one distinct `soundId`. |
| 10 | `MusicConductor` quantized stinger/snapshot race | `transitionTo()` sets `LoopState.TRANSITIONING` (>100 ms ahead), causing subsequent `getPlaybackInfo()` to return `null` -> stinger fires immediately and `activeSnapshot` activates next tick | `MusicConductor.ts` L116–160; `Sequencer.ts` L115, L159, L174 | Documented upstream runtime quirk; no schema workaround exists. |
| 11 | `music_transition.options` | `options.grid` crashes at runtime if deserialized from JSON; `options.blendMode` is dead; passing `options: {...}` without `interruptable` flips default from `true` to `false`; `'Immediate'` ignores `smartLoop.crossfade` | `schema.json` L1331–1376; `Sequencer.ts` L105, L109, L234, L244–249 | Never emit `options.grid`; avoid/warn on dead `blendMode`; emit explicit `interruptable` whenever `options` is present (or document default). |
| 12 | `EventsRule` & `AudioEventOrchestrator` music action bugs | `EventsRule` skips `soundMap`/`isSmartLoop`/`regions` checks on all 4 music actions; `isTrackedPlaybackStopped()` has inverted `===` for tagged `start_loop`; `playStinger()` passes absolute `targetTime` to `AudioRouter.play({ when })` which adds `currentTime` again | `EventsRule.ts` L152–221; `AudioEventOrchestrator.ts` L160–165; `Sequencer.ts` L168; `AudioRouter.ts` L147–151 | Studio preflight validates `target`/`referenceTrackId` (`SmartLoop` where required) and region existence; document the two upstream runtime bugs. |
| 13 | `Scatterer.sync` | `getPlaybackInfo()` returns `null` while reference `SmartLoop` is `TRANSITIONING` (falls back to unsnapped spawn), and spawns run on ticker ticks without `when` lookahead | `ScattererOrchestrator.ts` L68–71, L117–142; `Sequencer.ts` L174 | Documented runtime behavior; `ScattererSoundRule` strictly requires `SmartLoop` `referenceTrackId`. |

#### Safe Rename Impact Matrix for M8

All updates below must execute atomically inside a single `StudioCore` Undo/Redo transaction:

| Operation | Existing / New | Complete M8 Reference Sites to Update |
|---|---|---|
| `rename_bus(old_id, new_id)` | Update existing | `sounds.<id>.bus_id` for `SoundKind::SmartLoop` (alongside `Leaf`/`Layered`/`Container`/`Switch`). |
| `rename_sound(old_id, new_id)` | Update existing | (1) `sounds.<id>` key + **`explicit_stem_mapping = asset_stem != new_id` guard extended to `SoundKind::SmartLoop`** (not just `Leaf`); (2) `banks.<bankId>.sounds[]`; (3) `sounds.<id>.scatterer.sync.reference_track_id`; (4) `events.<eventId>.actions[i].target` for `StartLoop`, `StopLoop`, `MusicTransition`, `PlayStinger`; (5) `events.<eventId>.actions[i].reference_track_id` for `PlayStinger`; (6) `music_fsm.states.<stateId>.sound_id`; (7) `music_fsm.global_edges[i].stinger_id` and `music_fsm.states.<stateId>.edges[i].stinger_id`. |
| `rename_bank(old_id, new_id)` | Unchanged | No new M8 references (`banks` already holds `SmartLoop` sound IDs). |
| `rename_snapshot(old_id, new_id)` | Update existing | `music_fsm.states.<stateId>.active_snapshot`. |
| `rename_event(old_id, new_id)` | Unchanged | No new M8 references. |
| `rename_rtpc(old_id, new_id)` | Update existing | (1) `sounds.<id>.smart_loop.magnets[i].condition.param`; (2) `music_fsm.global_edges[i].conditions[j].param`; (3) `music_fsm.states.<stateId>.edges[i].conditions[j].param`. |
| `rename_music_state(old_id, new_id)` | **New (Required)** | (1) `music_fsm.states` map key + `states[new_id].id = new_id`; (2) `music_fsm.initial_state`; (3) `music_fsm.global_edges[i].target_state`; (4) `music_fsm.states.<any>.edges[i].target_state`. |
| `rename_smart_loop_region(sound_id, old_region_id, new_region_id)` | **New (Recommended)** | Scoped to `sound_id`: (1) `sounds[sound_id].smart_loop.regions` map key; (2) `sounds[sound_id].smart_loop.magnets[i].region`, `.target_region`, and `.transition_region_name`; (3) `StartLoop.start_region` where `target == sound_id`; (4) `MusicTransition.target_region` and `.transition_region_name` where `target == sound_id`; (5) `music_fsm.states[s].sequencer_region` where `state.sound_id == sound_id`; (6) `music_fsm.global_edges[i].transition_region_name` and `states[s].edges[i].transition_region_name` where `states[edge.target_state].sound_id == sound_id`. |
| *(Magnets)* | **Not needed** | `IMagnetConfig[]` is an anonymous array without IDs; index-based add/update/remove/reorder suffices. |

#### Recommended Dependency-Ordered M8 Implementation Split

1. **`M8.1a` — `studio-core` SmartLoop, `QuantizeType`, `sequencer.ppqn` & `Scatterer.sync`:**
   - Model (`scenegrid/model.rs`): Add `QuantizeType`, `GridDivision`, `SmartLoopOffsetMode`, `SmartLoopRegion`, `SmartLoopMagnetConfig`, `SmartLoopConfig`, `SequencerPpqn` (`96 | 192 | 480 | 960`), upgrade `ScattererSyncConfig.quantize` from `serde_json::Value` to `QuantizeType`, add `smart_loop: Option<SmartLoopConfig>` on `SoundConfig`, add `sequencer_ppqn: Option<SequencerPpqn>` on `ExportSettings`.
   - Validation (`scenegrid/validation.rs`): Implement `QuantizeRule`, `SmartLoopRule`, `Scatterer.sync` validation, and quirk warnings (missing `bpm`, `sample_rate != 44_100`).
   - Export (`scenegrid/export.rs`): Include `SmartLoop` in WAV planning/`sound-manifest.json`/`audio-sizes.json`/`aliases.json`/1-bank checks; always emit 4-element region tuples `[start, end, preEntry, tail]`; emit `Scatterer.sync` and optional Combined-JSON `sequencer: { ppqn }`.
   - Operations & Safe Rename (`lib.rs`, `operations.rs`): Add SmartLoop/region/magnet CRUD, `rename_smart_loop_region`, and update `rename_bus`/`rename_sound`/`rename_rtpc` + unit tests.
2. **`M8.1b` — `studio-mcp` & `studio-desktop` SmartLoop, `sequencer.ppqn` & `Scatterer.sync`:**
   - `studio-mcp`: Expose SmartLoop, region/magnet, `rename_smart_loop_region`, `Scatterer.sync`, and `sequencer.ppqn` tools via `McpAdapter` -> `StudioCore`.
   - `studio-desktop`: Add SmartLoop inspector (WAV stem, bus, bank, BPM, beats/bar, crossfade, regions & magnets editors), Scatterer `sync` editor, and Export `sequencer.ppqn` selector via `DesktopController`.
3. **`M8.2a` — `studio-core` `musicFSM`, Typed Music Event Actions & Cross-Format Export:**
   - Model (`scenegrid/model.rs`): Add `MusicFsmConfig`, `MusicStateNode`, `MusicTransitionEdge`, `MusicTransitionOptions` (excluding runtime-only `grid`); replace deferred `StartLoop`/`StopLoop`/`MusicTransition`/`PlayStinger` `extra` maps with strongly typed variants (preserving backward-compatible `.studio.json` loading).
   - Validation (`scenegrid/validation.rs`): Implement `MusicFSMRule` (including unconditional `rtpcManifest` lookup) + music event action reference/region checks + quirk warnings (`hysteresis` ignored in FSM, empty `conditions`, self-retriggering `globalEdges`, multi-`SmartLoop` FSM, dead `blendMode`).
   - Export (`scenegrid/export.rs`): Emit `musicFSM` in Combined JSON, conditional `music-fsm.json` in Split JSON, and conditional `MusicFSM.ts` + `index.ts` re-export in ES/TS Barrel (leaving `SceneGridRegistry` at its exact 5 keys).
   - Operations & Safe Rename (`lib.rs`, `operations.rs`): Add `musicFSM` state/edge/globalEdge CRUD, `rename_music_state`, and update `rename_sound`/`rename_snapshot`/`rename_rtpc`/`rename_smart_loop_region`.
4. **`M8.2b` — `studio-mcp` & `studio-desktop` `musicFSM` & Music Event Actions:**
   - `studio-mcp`: Expose `musicFSM` CRUD, `rename_music_state`, and typed music event action mutations via `McpAdapter` -> `StudioCore`.
   - `studio-desktop`: Add `Music FSM` authoring panel (initial state, states, local & global edges) and typed editors for `start_loop`, `stop_loop`, `music_transition`, and `play_stinger` in Events.
5. **`M8.3` — M8 Golden/Negative Fixtures, `verify.mjs` Split Update & Pinned Compatibility Verification:**
   - Update `tools/compat-verify/verify.mjs` `assembleSplitPayload()` (`music-fsm.json` + `combinedRef.sequencer`) and `POSITIVE_FIXTURES`.
   - Add `m8-music-and-smartloop` golden fixture + negative tests; run `verify.mjs --console-dir ../scenegrid-console --fail-on-warnings` (fixtures + real exported Combined & Split `--package-dir`), `tsc --noEmit --strict` on generated TS barrels (including opt-in `SceneGridRegistry`), and sync `docs/COMPATIBILITY-VERIFICATION.md`, `docs/GETTING-STARTED.md`, and `docs/MCP-SERVER.md`.

---

## 14. M11 Audited Contract Delta — `scenegrid-console` `0.3.0` (`7dfbcb35`) → `0.4.0` (`5792402d`)

> **Audit scope:** Strictly read-only git-plumbing inspection (`tag`, `rev-parse`, `show-ref`, `log`, `diff`, `show`, `ls-tree`) of sibling `../scenegrid-console` (`rapt0p7/scenegrid-console`) comparing Studio's current pin `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5` (`@scene-grid/engine@0.3.0`) against exact release tag **`0.4.0`** (`5792402dde290faf7961af23237f1aff69117c25`), plus separate reporting of 1 post-`0.4.0` local commit on `HEAD` (`6513d35067b4624ebb23ae20c469f471ad55b861`). Also includes read-only execution of `tools/compat-verify/verify.mjs` against the already-built local checkout.

### 14.1 Release Target Identification, Ancestry & Commit Delta

**Available tags in `../scenegrid-console`:** `0.1.0`, `0.2.0`, `0.2.1`, `0.2.2`, `0.3.0` (`6552cb1d33f664f2677e2463c898464f3767ab2c`), and **`0.4.0`** (annotated tag object `cdad6cd16cb090faad499f86c6edab923d56e7cf`, tagged `2026-12-27T16:06:37+01:00`).

| Reference | Exact 40-Character Commit SHA | Timestamp | Subject & Remote State | Package Versions (`engine` / `cli` / `shared`) |
|---|---|---|---|---|
| **Tag `0.3.0`** *(historical)* | `6552cb1d33f664f2677e2463c898464f3767ab2c` | `2026-10-18` | `0.3.0` release | `0.3.0` / `0.3.0` / `0.3.0` |
| **Current Studio pin (`7dfbcb35`)** | `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5` | `2026-11-29T14:08:08Z` | `fix(config): resolve music fsm, stream loop, and bus gain contract gaps` *(post-`0.3.0` `main` commit that already contained all functional `0.4.0` contract changes)* | `0.3.0` / `0.3.0` / `0.3.0` |
| **Exact `0.4.0` release target (`tag: 0.4.0`)** | **`5792402dde290faf7961af23237f1aff69117c25`** | `2026-12-27T16:06:24+01:00` | `chore: release v0.4.0` *(matches `origin/main` and `origin/HEAD` — available to GitHub Actions CI)* | **`0.4.0` / `0.4.0` / `0.4.0`** *(all 7 workspace `package.json` files bumped to `0.4.0`)* |
| **Post-`0.4.0` local `HEAD` (`main`)** | **`6513d35067b4624ebb23ae20c469f471ad55b861`** | `2026-12-28T17:26:25+01:00` | `fix(api): adjust \`minItems\` in schema for arrays` *(1 commit ahead of `0.4.0` and `origin/main`; **local-only** at audit time — not yet pushed to GitHub)* | `0.4.0` / `0.4.0` / `0.4.0` |

**Key Ancestry Finding:** Because Studio's prior pin `7dfbcb35` (`2026-11-29`) was already on `main` *after* all functional `0.4.0` contract commits listed in `CHANGELOG.md` (`a75b9fd`, `35b7348`, `4643abd`, `55d00dd`, `7dfbcb35`), **every single commit between `7dfbcb35` and tagged release `0.4.0` (`5792402d`) is dependency/tooling/release housekeeping**, with **zero source changes** in `packages/engine/src/`, `packages/shared/src/`, `packages/cli/src/`, `packages/mcp-server/src/`, `packages/mcp-server/generated/`, `examples/audio-config/`, or `scripts/`.

**Full Commit List (`7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5..5792402dde290faf7961af23237f1aff69117c25`, 7 commits):**

| # | Commit SHA | Date | Subject | Files Touched |
|---|---|---|---|---|
| 1 | `7b465dd2750e464ee26859a483d4a6b9084e1c65` | `2026-12-05T18:30:11+01:00` | `chore(deps): update vite, release-it, remove repomix` | `package.json`, `package-lock.json`, `repomix.config.json` (deleted) |
| 2 | `26b8dcc87f55fdcc590c4175af07bc341288e400` | `2026-12-05T17:47:49Z` | `build(deps): bump hono` | `package-lock.json` |
| 3 | `431e47b209f6c29a3c1725a4df26697f884e31a6` | `2026-12-05T17:53:30Z` | `build(deps): bump the npm_and_yarn group across 1 directory with 2 updates` (`undici`, `cross-spawn`) | `package-lock.json` |
| 4 | `398a52b3a123a8b44ea0ebf0a6df1d2fd25fbb06` | `2026-12-05T19:31:44+01:00` | `chore(deps): update mcp-use to latest version` (`2.8.2 → 2.13.1`) | `packages/mcp-server/package.json`, `package-lock.json` |
| 5 | `2f007ffc8ad103c75fa23043609e1d0c9b6a1ffa` | `2026-12-27T15:29:23+01:00` | `chore(deps): update style-dictionary, vite and ts-json-schema-generator` (`ts-json-schema-generator` `2.9.0 → 2.10.0`) | `package.json`, `packages/inspector/package.json`, `package-lock.json` |
| 6 | `6dd5250bd9b9cb9a503cf2bf1a4807bd1999dc3b` | `2026-12-27T15:41:48+01:00` | `chore(deps): update vite` (`8.3.8 → 8.4.3`) | `package.json`, `package-lock.json` |
| 7 | `5792402dde290faf7961af23237f1aff69117c25` | `2026-12-27T16:06:24+01:00` | `chore: release v0.4.0` | `CHANGELOG.md`, `package-lock.json`, 7 workspace `package.json` files (`0.3.0 → 0.4.0`) |

**`git diff --stat 7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5..5792402dde290faf7961af23237f1aff69117c25`:**
```text
 CHANGELOG.md                     | 1198 ++-----
 examples/package.json            |    2 +-
 package-lock.json                | 7360 +++++++++++++++++---------------------
 package.json                     |   12 +-
 packages/cli/package.json        |    2 +-
 packages/debugger/package.json   |    2 +-
 packages/engine/package.json     |    2 +-
 packages/inspector/package.json  |    4 +-
 packages/mcp-server/package.json |    4 +-
 packages/shared/package.json     |    2 +-
 repomix.config.json              |   37 -
 11 files changed, 3481 insertions(+), 5144 deletions(-)
```

**Post-`0.4.0` Local Commit on `HEAD` (`5792402dde290faf7961af23237f1aff69117c25..6513d35067b4624ebb23ae20c469f471ad55b861`, 1 commit — NOT yet pushed to `origin/main`):**
- `6513d35067b4624ebb23ae20c469f471ad55b861` (`2026-12-28T17:26:25+01:00`) — `fix(api): adjust \`minItems\` in schema for arrays`
```text
 packages/mcp-server/generated/schema.dereferenced.json | 10 +++++-----
 packages/mcp-server/generated/schema.json              |  2 +-
 2 files changed, 6 insertions(+), 6 deletions(-)
```
- **Target-Pin Confirmation Note:** `.github/workflows/ci.yml` checks out `rapt0p7/scenegrid-console` from GitHub `origin`. Because `origin/main` is at **`5792402dde290faf7961af23237f1aff69117c25`** (`0.4.0`), CI can immediately check out `5792402d` today, whereas `6513d350` cannot be checked out by CI until pushed upstream (or released as `0.4.1`).

---

### 14.2 Axis 1 — Draft-07 `schema.json` Diff

- **`7dfbcb35` → `5792402d` (`0.4.0`):**
  - **Breaking changes:** **None (0).**
  - **Additive / relaxed / tightened changes:** **None (0).** Both `packages/mcp-server/generated/schema.json` and `packages/mcp-server/generated/schema.dereferenced.json` are **byte-identical** to `7dfbcb35` (`ts-json-schema-generator` was updated `2.9.0 → 2.10.0` in `2f007ff`, but `npm run generate-schema` was not committed until post-`0.4.0` commit `6513d350`).
  - All top-level `IAudioEngineConfig` properties (15), enum values, `SmartLoop.regions` tuple arity (`minItems: 4, maxItems: 4` at `schema.json` L544, L563), `EventAction` variants (16), `RTPCTargetProperty` (5), `MathCurveType` (4), `QuantizeType` (5), and `IMusicFSMConfig` definitions are unchanged.
- **Post-`0.4.0` (`5792402d` → `6513d350` `HEAD`, local-only):**
  - **Breaking changes:** **None (0).**
  - **Purely relaxing schema fix (1):** `ISmartLoopSoundConfig.properties.smartLoop.properties.regions.additionalProperties.minItems` changed from **`4` → `2`** (`packages/mcp-server/generated/schema.json` L544; mirrored at 5 dereferenced locations in `packages/mcp-server/generated/schema.dereferenced.json` L1775, L8550, L11010, L13440, L21255). `maxItems: 4` (`schema.json` L563) and all 4 positional tuple items (`startSample`, `endSample`, `preEntry`, `tail`) remain unchanged.
  - **Studio Compatibility Impact:** Because Studio's `SmartLoopRegion` (`crates/studio-core/src/scenegrid/model.rs` L996–1039) deserializes 2-, 3-, or 4-element numeric arrays and always serializes exact 4-element `[startSample, endSample, preEntry, tail]` tuples, Studio's exported payloads pass Ajv Draft-07 validation against **both** `5792402d` (`0.4.0`, `minItems: 4`) and `6513d350` (`minItems: 2`) with zero export changes.

---

### 14.3 Axis 2 — TypeScript Ports, `SceneGridRegistry`, Split JSON, TS Barrel & CLI Packager Diff

Verified via `git -C ../scenegrid-console diff --stat 7dfbcb35..6513d350 -- packages/engine/src packages/shared/src packages/cli/src packages/mcp-server/src examples/audio-config scripts` (**empty output — 0 files changed**):

| Surface | Status (`7dfbcb35` → `5792402d` `0.4.0` & `6513d350`) | Verified Contract Proof at `5792402d` |
|---|---|---|
| `packages/engine/src/` & `packages/shared/src/` port interfaces | **Unchanged (0 lines)** | `IAudioEngineConfig.ts` (L11–31, 15 top-level fields), `ISoundConfig.ts`, `IBuses.ts`, `IFilter.ts`, `ISnapshots.ts`, `IEventConfig.ts` (16 actions), `IRTPCManifest.ts`, `IRTPCConfig.ts`, `IMusicFSMConfig.ts`, `IBankConfig.ts`, `ISpriteSoundManifest.ts`, `Musical.ts`, `Condition.ts`, `MathCurve.ts`. |
| `SceneGridRegistry` (`packages/engine/src/Application/Ports/SceneGridRegistry.ts` L1–9) | **Unchanged — still exact 5 keys** | `SoundIds`, `EventIds`, `BankIds`, `SnapshotIds`, `GameParamIds`. Still no `BusIds`, `MusicStateIds`, or `RegionIds`. |
| Package entrypoints (`packages/{engine,shared}/package.json`) | **Unchanged** *(version bumped `0.3.0 → 0.4.0` only)* | `@scene-grid/engine`: `main: "./dist/engine.es.js"`, `types: "./dist/src/index.d.ts"`; `@scene-grid/shared`: `main: "./dist/shared.es.js"`, `types: "./dist/src/index.d.ts"`. |
| Split JSON file list & TS Barrel filenames/exports (`examples/audio-config/`) | **Unchanged (0 lines)** | 7 core Split JSON files + conditional `rtpc-manifest.json` & `music-fsm.json` (no `sequencer.json`); TS Barrel `Buses.ts`, `Snapshots.ts`, `SoundMap.ts`, `Events.ts`, `BankManifest.ts`, conditional `RTPCManifest.ts` & `MusicFSM.ts`, `sound-manifest.json`, `audio-sizes.json`, `index.ts` (no `Sequencer.ts`). |
| `@scene-grid/cli` packager & validator (`packages/cli/src/`) | **Unchanged (0 lines)** *(version bumped `0.3.0 → 0.4.0` only)* | `pipeline.ts`, `stream.ts`, `ladder.ts`, `pcm.ts`, `aliases.json` (`file`, `priority?`, `isLooping?`), single-dot stem `precalculatedSizes` keying, and self-check payload are identical to `7dfbcb35`. |
| Workspace build/dev dependencies (`package.json`) | **Tooling-only bumps** | `vite` `8.3.8 → 8.4.3`, `ts-json-schema-generator` `2.9.0 → 2.10.0`, `release-it` `21.1.1 → 21.1.3`, `style-dictionary` `5.8.0 → 5.8.1`, `mcp-use` `2.8.2 → 2.13.1`, `repomix` removed; `typescript` remains `6.0.2`, `engines.node` remains `22.23.2`. |

---

### 14.4 Axis 3 — `ConsistencyChecker` Validation Rules & Messages Diff

Verified via `git -C ../scenegrid-console ls-tree` and `git diff` across `packages/engine/src/Domain/Validation/` (**0 files changed** between `7dfbcb35` and `5792402d` / `6513d350`):

- **Top-level rule pipeline (`ConsistencyChecker.ts` L36–49):** Identical **12 top-level rules** in exact execution order: `RoutingCyclesRule`, `BusesRule`, `SoundMapRule`, `SnapshotsRule`, `GhostDuckingRule`, `OrphanManifestRule`, `MultiplicativeVetoesRule`, `RTPCManifestRule`, `BankSystemRule`, `EventsRule`, `MusicFSMRule`, `RamQuotaRule`.
- **All 22 rule files present and byte-identical:** `BankSystemRule.ts`, `BusesRule.ts`, `ContainerSoundRule.ts`, `ContainerSourcesRule.ts`, `DuckingTargetRule.ts`, `EventsRule.ts`, `GhostDuckingRule.ts`, `LayeredSoundRule.ts`, `MultiplicativeVetoesRule.ts`, `MusicFSMRule.ts`, `OrphanManifestRule.ts`, `QuantizeRule.ts`, `RTPCManifestRule.ts`, `RTPCRule.ts`, `RamQuotaRule.ts`, `RoutingCyclesRule.ts`, `ScattererSoundRule.ts`, `SmartLoopRule.ts`, `SnapshotsRule.ts`, `SoundMapRule.ts`, `SpatialSettingsRule.ts`, `SwitchSoundRule.ts`.
- **Summary:** **0 new rules, 0 removed rules, 0 modified conditions, 0 `Error ↔ Warning` reclassifications, 0 message text changes.**

---

### 14.5 Axis 4 — Status Matrix of Audited `7dfbcb35` Engine Quirks & Audio Preview Parity

Because `packages/engine/src/` and `packages/shared/src/` have **zero diff** between `7dfbcb35` and `5792402d` (`0.4.0`), **every runtime quirk audited in Sections 10–13 remains `STILL PRESENT in 0.4.0`**. The sole change across the entire history up to local `HEAD` is the **post-`0.4.0`** `schema.json` relaxation on `SmartLoop.regions` (`minItems: 4 → 2`) in `6513d350`.

| Domain / Section | Audited Quirk (Studio `DiagnosticCode` or Workaround) | Status at `0.4.0` (`5792402d`) | Exact `5792402d` Proof & Post-`0.4.0` (`6513d350`) Note |
|---|---|---|---|
| **M3 (§10.3)** | Multi-target `ducking.intensity` only applies to target index `0` (`DuckingMultiTargetIntensityQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Managers/DuckingManager.ts` L24–30 |
| **M3 (§10.4)** | `cancel_pending.stopActiveVoices` ignored at runtime (`CancelPendingStopActiveVoicesQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Orchestration/AudioEventOrchestrator.ts` (`handleCancelPendingAction`) |
| **M3 (§10.3)** | `AudioEngine.createSoundPool()` omits `soundConfigResolver` (pooling nuance) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Application/AudioEngine.ts` L551–576; `SoundPoolManager.ts` L41–48, L86 |
| **M6 (§11.1)** | `Container.volumeRange` & `pitchRange` unread at runtime (`ContainerUnusedRangeQuirk`) | **`STILL PRESENT in 0.4.0`** | `AudioRouter.ts` L275–324, `VariationResolver.ts` L11–36, `ContainerPlaybackPolicy.ts` L10–74 |
| **M6 (§11.1)** | `Container` `random_no_repeat` with 2 sources infinite loop on 3rd play (`ContainerRandomNoRepeatTwoSourcesQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Managers/ContainerPlaybackPolicy.ts` L38, L66–73 |
| **M6 (§11.1 / §11.3)** | `Container.tail` & `Switch.tail` ignored at runtime (`ContainerUnusedTailQuirk`, `SwitchUnusedTailQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Router/AudioRouter.ts` L225–233 (`getTailSoundId` resolves leaf child ID) |
| **M6 (§11.2)** | `Layered` `layer.volume` ignored at runtime (`LayeredUnusedVolumeQuirk`) | **`STILL PRESENT in 0.4.0`** | `AudioRouter.ts` L325–360; `ISoundController.ts` L11–18 (no `volume` option) |
| **M6 (§11.4)** | `Scatterer.variation` & `Scatterer.ducking` unused at runtime (`ScattererUnusedVariationQuirk`, `ScattererUnusedDuckingQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Router/AudioRouter.ts` L257–273 (`handleScatterer`) |
| **M6 (§11.5)** | `stop`/`pause`/`resume` by `SoundId` no-ops for `Container`/`Layered`/`Switch` | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Router/AudioRouter.ts` L170–205, L235–255 |
| **M7 (§12.2)** | Bus/Snapshot `rtpc.pan` & `rtpc.pitch` no-ops (`BusRtpcNoopTargetQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Infrastructure/busSystem/AudioBus.ts` L50, L293–295, L340 |
| **M7 (§12.2)** | Bus/Snapshot `rtpc.sendLevel` without non-zero static send no-ops (`BusRtpcSendLevelWithoutStaticSendQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Infrastructure/busSystem/AudioBus.ts` L281–291, L387–403 |
| **M7 (§12.2)** | Bus `rtpc.filterFrequency` additive against unseeded `20_000` Hz `logical` | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Infrastructure/busSystem/AudioBus.ts` L72, L322–337, L453–479 |
| **M7 (§12.2)** | Snapshot `forceInstantTransition()` (`duration <= 0` / init) skips `bus.bindRTPC()` | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Mixer/MixerTransitionEngine.ts` L150–161 |
| **M7 (§12.2)** | `Scatterer.rtpc` ignored at runtime (`ScattererUnusedRtpcQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Router/AudioRouter.ts` L257–273 |
| **M7 (§12.2)** | Sound `rtpc.filterFrequency` (dead) & `rtpc.sendLevel` (ignored) (`SoundRtpcUnsupportedTargetQuirk`) | **`STILL PRESENT in 0.4.0`** | `NodeChain.ts` L64–66; `InstanceRTPCBinder.ts` L35–37 |
| **M7 (§12.2)** | Sound `rtpc.pan` without `hasPanner: true` (or shadowed by `spatial`) no-ops (`SoundRtpcPanWithoutPannerQuirk`) | **`STILL PRESENT in 0.4.0`** | `SoundInstance.ts` L170; `NodeChain.ts` L37–43 |
| **M8 (§13.1)** | **`SmartLoop.regions` 4-tuple Draft-07 schema trap** (`minItems: 4, maxItems: 4` vs TS/rules 2..4) | **`STILL PRESENT in 0.4.0`** *(see post-`0.4.0` note)* | **`0.4.0` (`5792402d`):** `packages/mcp-server/generated/schema.json` L544 still has `"minItems": 4`. **Post-`0.4.0` (`6513d350`, local `HEAD` only):** **`FIXED` (`"minItems": 2`)** at `schema.json` L544 & `schema.dereferenced.json` L1775/L8550/L11010/L13440/L21255. |
| **M8 (§13.1)** | `SmartLoop` omitted `bpm` defaults to `120` vs `60` (`SmartLoopMissingBpmQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Orchestration/Sequencer.ts` L183 vs L236 |
| **M8 (§13.1)** | `SmartLoop` sample indices divided by `AudioContext.sampleRate` (`44_100`) (`SmartLoopSampleRateQuirk`) | **`STILL PRESENT in 0.4.0`** | `AudioEngine.ts` L475; `SoundController.ts` L345–347; `Sequencer.ts` L344, L555 |
| **M8 (§13.3)** | `MusicConductor` ignores `condition.hysteresis` (`MusicFsmHysteresisIgnoredQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Orchestration/MusicConductor.ts` L105–108 |
| **M8 (§13.3)** | `MusicFSM` empty `conditions: []` vacuous `true` (`MusicFsmEmptyConditionsQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Orchestration/MusicFsmEvaluator.ts` L31–42 |
| **M8 (§13.3)** | `MusicFSM` `globalEdges` self-retriggering (`MusicFsmGlobalEdgeSelfRetriggerQuirk`) | **`STILL PRESENT in 0.4.0`** | `MusicFsmEvaluator.ts` L8–28; `MusicConductor.ts` L95–102 |
| **M8 (§13.3)** | Multi-`SmartLoop` `musicFSM` silent failure (`MusicFsmMultiSmartLoopQuirk`) | **`STILL PRESENT in 0.4.0`** | `MusicConductor.ts` L110–163; `Sequencer.ts` L107–108 |
| **M8 (§13.3)** | `MusicConductor` quantized stinger & `activeSnapshot` timing race | **`STILL PRESENT in 0.4.0`** | `MusicConductor.ts` L116–160; `Sequencer.ts` L115, L174 |
| **M8 (§13.5)** | `music_transition.options.grid` runtime crash if serialized (excluded by Studio) | **`STILL PRESENT in 0.4.0`** | `schema.json` L1346–1348, L1361–1372; `Sequencer.ts` L234, L314 |
| **M8 (§13.5)** | `music_transition.options.blendMode` dead field (`MusicTransitionDeadBlendModeQuirk`) | **`STILL PRESENT in 0.4.0`** | `ISequencer.ts` L19, L35; zero runtime consumers in `Sequencer.ts` |
| **M8 (§13.5)** | `music_transition.options` without explicit `interruptable` flips default `true → false` (`MusicTransitionOptionsDefaultInterruptableQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Orchestration/Sequencer.ts` L105, L109 |
| **M8 (§13.5)** | Tagged `start_loop` `cancel_pending` inverted stop check (`StartLoopTaggedCancelPendingQuirk`) | **`STILL PRESENT in 0.4.0`** | `packages/engine/src/Domain/Orchestration/AudioEventOrchestrator.ts` L160–165 |
| **M8 (§13.5)** | Quantized `play_stinger` double-adds `currentTime` (`PlayStingerQuantizedTimingQuirk`) | **`STILL PRESENT in 0.4.0`** | `Sequencer.ts` L168; `AudioRouter.ts` L147–151 |

**Audio Engine & M10 Preview Parity (`Sequencer.ts`, `SoundController.ts`, `AutomationEngine.ts`):**
- Verified via `git diff 7dfbcb35..6513d350` — **0 lines changed** in `Sequencer.ts`, `SoundController.ts`, or `AutomationEngine.ts`.
- Therefore, Studio's M10 `crates/studio-desktop/src/audio.rs` SmartLoop crossfade / bridged-transition / `preEntry` / `tail` / `offsetMode` preview engine remains in **100% behavioral parity with `0.4.0`** and requires **zero logic changes**.
- **Newly introduced `0.4.0` quirks or schema-vs-runtime mismatches:** **None (0).**

---

### 14.6 Axis 5 — Compatibility Harness, CI & Existing 6 Golden Fixtures Impact

- **`tools/compat-verify/verify.mjs`:** Import path (`packages/engine/dist/engine.es.js`), schema path (`packages/mcp-server/generated/schema.json`), `assembleSplitPayload()` (7 core files + conditional `rtpc-manifest.json` & `music-fsm.json` + scalar forwarding), and `POSITIVE_FIXTURES` (6 fixtures) all work **without structural changes**. Only `PINNED_SCENEGRID_COMMIT` (L8) needs updating once the target pin is confirmed.
- **`tools/compat-verify/export-helper/src/main.rs`:** **Zero changes required.**
- **`.github/workflows/ci.yml`:** Build commands (`npm ci`, `--workspace=@scene-grid/shared`, `--workspace=@scene-grid/engine`), `tsconfig.registry.*.json` declaration paths (`packages/engine/dist/src/index.d.ts`, `packages/shared/dist/src/index.d.ts`), and MCP export verification require **zero structural changes** — only bumping `ref`, `expected_sha`, and job name (L129, L141, L149). **Important CI constraint:** `5792402dde290faf7961af23237f1aff69117c25` (`0.4.0`) is pushed on `origin/main` and immediately fetchable by CI, whereas `6513d350` is local-only at audit time.

**Observed Read-Only `verify.mjs` Run Against Local Built `../scenegrid-console`:**
- **Command:** `node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --allow-unpinned --fail-on-warnings`
- **Tested checkout SHA:** `6513d35067b4624ebb23ae20c469f471ad55b861` (`HEAD`, built engine identical to `5792402d` `0.4.0`, `schema.json` relaxed to `minItems: 2` on `SmartLoop.regions`)
- **Result:** **12 / 12 PASS** (exit code `0`):
  - `minimal-valid` (`combined` + `split-reassembled`): `schema=PASS consistent=true errors=0 warnings=0`
  - `multi-bus-basic` (`combined` + `split-reassembled`): `schema=PASS consistent=true errors=0 warnings=0`
  - `m3-mixing-and-events` (`combined` + `split-reassembled`): `schema=PASS consistent=true errors=0 warnings=0`
  - `m6-composite-sounds` (`combined` + `split-reassembled`): `schema=PASS consistent=true errors=0 warnings=0`
  - `m7-rtpc-and-curves` (`combined` + `split-reassembled`): `schema=PASS consistent=true errors=0 warnings=0`
  - `m8-music-and-smartloop` (`combined` + `split-reassembled`): `schema=PASS consistent=true errors=0 warnings=0`

---

### 14.7 Axis 6 — Studio Impact Matrix (`.studio.json`, `studio-core`, `studio-mcp`, `studio-desktop`)

| Layer | Required Changes for `0.4.0` (`5792402d`) | Backward Compatibility & Notes |
|---|---|---|
| **`.studio.json` format** | **Zero format changes.** | 100% lossless for all M1–M10 `.studio.json` files (`target_console_version: "0.3.0"` / `7dfbcb35` loads unchanged). New projects created via `ProjectMetadata::new()` will default to `"0.4.0"` + new pinned SHA. Exported SceneGrid runtime payloads remain byte-identical because Studio metadata never leaks into runtime outputs. |
| **`studio-core`** | Bump `PINNED_SCENEGRID_ENGINE_VERSION` (`"0.3.0" → "0.4.0"`) and `PINNED_SCENEGRID_COMMIT_SHA` (`"7dfbcb35..." → "5792402d..."`) in `crates/studio-core/src/scenegrid/model.rs` (L14–16); refresh doc/summary comments in `mod.rs` (L4, L51), `pcm.rs` (L12), and optionally quirk message labels in `validation.rs` (24 `DiagnosticCode::*Quirk` warnings — **all 24 stay active**). | **Zero** model, validator rule, Safe Rename, or exporter behavior changes. **Keep 4-element `[startSample, endSample, preEntry, tail]` serialization** in `SmartLoopRegion::serialize()` (`model.rs` L996–1020) — required for `0.4.0` (`minItems: 4`), valid for post-`0.4.0` `6513d350` (`minItems: 2`), and preserves byte-identical `m8-music-and-smartloop` golden fixtures. Update tests asserting `ProjectMetadata::new()` defaults while keeping M1–M8 `0.3.0` fixture `.studio.json` files as backward-compat load tests. |
| **`studio-mcp`** | **Zero new or modified MCP tools** (remains at **60 tools** — lockstep satisfied with zero protocol churn). Refresh example/quirk descriptions in `crates/studio-mcp/src/schema.rs` (L97, L1514, L1657) and default-metadata test expectations in `crates/studio-mcp/tests/{mcp_dispatcher,mcp_stdio_e2e,proptest_dispatcher_fuzz}.rs`. | Existing MCP tool schemas, dispatch behavior, and workspace boundary enforcement are completely unaffected. |
| **`studio-desktop`** | **Zero behavioral changes** to `crates/studio-desktop/src/audio.rs` or `controller.rs` authoring logic. Update default UI version property/placeholder (`ui/types.slint` L289, `ui/main.slint` L4340: `"0.3.0" → "0.4.0"`), refresh Console version labels in `.slint` quirk hints (`ui/main.slint`, `ui/music_fsm_editor.slint`, `ui/smart_loop_editor.slint`) and `controller.rs`/`audio.rs` comments, and update `controller.rs` tests asserting default metadata. | Audio preview parity with `Sequencer.ts` / `SoundController.ts` / `AutomationEngine.ts` is already 100% preserved. |

---

### 14.8 Axis 7 — Recommended M11 Micro-Step Plan (`M11.1`–`M11.2`)

Because `7dfbcb35` → `0.4.0` (`5792402d`) contains **zero breaking changes, zero additive schema/port/CLI/rule changes, zero fixed runtime quirks, and zero new domains**, M11 should remain ultra-lean rather than artificially fragmented:

- **Pre-`M11.1` User Confirmation Gate (Exact Target Pin):**
  - **Option A (Recommended for immediate green CI):** Pin to exact tagged release **`0.4.0`** (`5792402dde290faf7961af23237f1aff69117c25`, already on `origin/main` in `rapt0p7/scenegrid-console`).
  - **Option B (If `6513d350` is pushed/tagged upstream first):** Push `6513d35067b4624ebb23ae20c469f471ad55b861` (or tag `0.4.1`) in `rapt0p7/scenegrid-console`, then pin to that pushed SHA. *(Either pin requires identical Studio code because 4-element `SmartLoopRegion` export satisfies both `minItems: 4` and `minItems: 2`.)*
- **`M11.1` — Core Pin Upgrade, Harness, CI, MCP Metadata & Docs (`studio-core` + `studio-mcp` + `tools/compat-verify` + `.github/workflows/ci.yml` + `docs/`):**
  - Bump `PINNED_SCENEGRID_ENGINE_VERSION` (`"0.4.0"`) and `PINNED_SCENEGRID_COMMIT_SHA` (`<confirmed_sha>`) in `crates/studio-core/src/scenegrid/model.rs` (+ `mod.rs`, `pcm.rs`, and optional `7dfbcb35 → 0.4.0` label cleanup in `validation.rs` and `crates/studio-mcp/src/schema.rs`).
  - Update `tools/compat-verify/verify.mjs`, `tools/compat-verify/README.md`, `.github/workflows/ci.yml`, `README.md`, `docs/ARCHITECTURE.md`, `docs/COMPATIBILITY-VERIFICATION.md`, `docs/GETTING-STARTED.md`, and the top status banner of `docs/SCENEGRID-COMPATIBILITY.md`.
  - Update Rust tests asserting `ProjectMetadata::new()` defaults while keeping explicit `0.3.0` `.studio.json` backward-compatibility test coverage.
  - Verify with `cargo fmt`, `cargo clippy`, `cargo test --workspace`, `cargo modernize --diff`, `verify.mjs --fail-on-warnings` (golden fixtures + fresh `export-helper` Combined & Split `--package-dir`), and `tsc --noEmit --strict` (standalone + per-fixture `SceneGridRegistry` barrels).
- **`M11.2` — Desktop UI Version Defaults & Quirk Label Sync (`studio-desktop`):**
  - Update `crates/studio-desktop/ui/types.slint` (`target-console-version: "0.4.0"`), `ui/main.slint` placeholder (`"0.4.0"`), Console version strings in `.slint` quirk notes (`ui/main.slint`, `ui/music_fsm_editor.slint`, `ui/smart_loop_editor.slint`), and `controller.rs` / `audio.rs` comments & tests.
  - Verify with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo build --workspace`, and `cargo modernize --diff --format compact`.
- *(Optional collapse note: Because `M11.2` is strictly UI label/placeholder sync with zero controller or audio-engine behavior changes, `M11.1` and `M11.2` may cleanly be executed as a single atomic `M11.1` pin-upgrade step if preferred.)*
