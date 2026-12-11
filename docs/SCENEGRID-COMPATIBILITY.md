# SceneGrid Compatibility Contract Audit

> **Status:** Upstream contract audited at `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5` (`@scene-grid/engine@0.3.0`).
> - **Implemented locally:** Milestone 1 `studio-core::scenegrid` model (`LocalPreflightOnly`), 41-code preflight validator, PCM WAV parser, transactional WAV package exporter (Combined JSON, Split JSON, ES/TypeScript Barrel + optional `aliases.json`), and Slint `1.19` desktop MVP (including snapshot bus-override removal and multi-action event data-loss protection; full multi-action event authoring remains deferred).
> - **Tested locally:** Pure-Rust unit, integration, WAV export, controller, and MCP-adapter tests (`cargo test --workspace`) plus workspace compilation (`cargo build --workspace`).
> - **Pinned Console verification:** Validated separately via [`tools/compat-verify/verify.mjs`](../tools/compat-verify/verify.mjs) (including `--package-dir` for real exported Combined/Split packages) and `tsc --noEmit` against the exact pinned Console commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5` (never inferred from Rust tests, compilation, or unpinned runs).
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
