# Getting Started with SceneGrid Studio (Milestone 1 MVP)

SceneGrid Studio is a local Rust + Slint authoring companion for **SceneGrid Console**. Milestone 1 implements end-to-end project authoring, on-disk PCM WAV inspection, structured preflight diagnostics, transactional WAV package export, and external schema/consistency verification against the pinned SceneGrid Console contract (`@scene-grid/engine@0.4.0`, commit `5792402dde290faf7961af23237f1aff69117c25`).

## 1. Prerequisites

- **Rust toolchain** (Rust 1.100.1+, Edition 2024 support, `cargo`)
- **Slint 1.19 desktop build environment** (Windows MSVC or standard Linux/macOS GUI libraries)
- **Optional (for external compatibility verification):**
  - **Node.js 20+**
  - Sibling checkout of `rapt0p7/scenegrid-console` at `../scenegrid-console` checked out to `5792402dde290faf7961af23237f1aff69117c25` (with built workspace packages and `ajv` installed in `tools/compat-verify`)

## 2. Build, Test, and Launch

From the `scenegrid-studio` repository root:

```powershell
# Run core, controller, WAV export, and workflow tests
cargo test --workspace

# Build all workspace crates
cargo build --workspace

# Launch the Slint desktop application
cargo run -p scenegrid-studio
```

On Windows, the compiled debug executable is written to `target\debug\scenegrid-studio.exe`.

## 3. Create, Save, and Edit a Minimal Project

1. **Save the `.studio.json` project file first:**
   - Set **Project Name**, **Target Console** version (default `0.4.0`), and optional **Source WAV Dir** (type a folder path such as `raw` and click **Apply Metadata**, or click **Browse...** to choose an existing folder).
   - Click **Save As**, choose a project folder (for example `my-audio/dungeon.studio.json`), and save.
   - Saving `.studio.json` establishes the base directory so relative WAV paths (such as `raw/ping.wav`) remain portable across machines and reopenings.
2. **Unsaved-changes protection:**
   - Any project edit shows an **Unsaved** badge in the toolbar and `*` in the window title.
   - Clicking **New**, **Browse...**, **Open .studio.json**, or closing the window with unsaved changes opens a prompt with **Save**, **Discard**, and **Cancel**.
3. **Create Buses (Buses tab):**
   - Enter a Bus ID (for example `master`), explicit numeric gain (`1.0`), and optional send target + gain (`sfx` -> `master` at `0.6`), then click **Save Bus**.
   - SceneGrid Studio always exports an explicit numeric `gain` on every bus and enforces an acyclic send graph.
   - To delete a send without removing the bus, select the bus and click **Remove Send**.
4. **Add a Leaf Sound & WAV Source (Sounds tab):**
   - Enter a Sound ID (`ping`), target Bus ID (`master`), and Bank ID (`core`), then choose a `.wav` file with **Browse...** (or type a relative path like `raw/ping.wav`).
   - When a file inside the project directory is picked via **Browse...**, Studio automatically stores its relative path.
   - Click **Save Leaf Sound**.
5. **Add Snapshots and Events (Snapshots / Events tabs):**
   - Add snapshot bus gain overrides (e.g., `pause` reducing `sfx` gain to `0.35`).
   - Add event actions (`play` or `stop` targeting a sound ID, with optional `allowTail` and `fadeOut` on `stop`).

## 4. WAV Format Rules & Single-Dot Stems

Before planning or exporting, Studio inspects every source `.wav` file directly on disk:

- **Supported encoding:** Uncompressed integer PCM (`WAVE_FORMAT_PCM` tag `0x0001`, or `WAVE_FORMAT_EXTENSIBLE` `0xFFFE` with integer PCM subformat GUID).
- **Supported bit depths:** `8`-bit unsigned PCM, `16`-bit, `24`-bit, or `32`-bit little-endian integer PCM, mono or multi-channel, non-zero frames, matching `block_align` and `byte_rate`.
- **Rejected formats:** Compressed/non-PCM encodings (IEEE float, ADPCM, A-law, mu-law), missing/unreadable paths, corrupt headers, or truncated `data` chunks.
- **Single-dot filename stem rule:** SceneGrid Console maps `precalculatedSizes` by filename stem before the first dot. In Milestone 1, sound IDs, asset stems, and exported filenames (`assets/<stem>.wav`) must use single-dot stems containing only `[A-Za-z0-9_-]` (no extra dots such as `kick.v1.wav`).
- **PCM RAM size calculation:** `audio-sizes.json` / `precalculatedSizes` uses SceneGrid Engine's decoded Web Audio 32-bit float PCM footprint `(sample_frames * channels * 4) / 1_048_576` MiB rather than raw WAV file size on disk.

## 5. Preflight, Dry-Run Plan, and Export

1. **Run Preflight:** Click **Run Preflight** at any time to validate buses, sounds, banks, snapshots, events, and source WAV files. Missing or invalid WAV files surface actionable errors (such as `asset_source_missing` or `unsupported_wav_format`) with entity ID and `assets.<stem>.source_path`.
2. **Plan Export (Dry Run):** Open the **Export** tab, set the destination folder (click **Browse...** to choose an existing folder or type a path), packaging mode, and `assetBaseUrl` (default `assets`), optionally enable **Emit CLI hand-off (`aliases.json`)**, and click **Plan Export**. No files are written on disk; the preview lists all planned files, copied WAV paths, decoded MiB values, and `manifest` / alias entries.
3. **Export Package:** Click **Export Package**. Studio exports atomically via a temporary staging directory so failed validations leave zero partial artifacts:
   - **Combined JSON:** `scenegrid.config.json`, `sound-manifest.json`, `audio-sizes.json`, `assets/<stem>.wav` (+ optional `aliases.json`)
   - **Split JSON:** `buses.json`, `snapshots.json`, `sound-map.json`, `events.json`, `banks.json`, `sound-manifest.json`, `audio-sizes.json`, `assets/<stem>.wav` (+ optional `aliases.json`)
   - **ES / TypeScript Barrel:** `index.ts`, `Buses.ts`, `Snapshots.ts`, `SoundMap.ts`, `Events.ts`, `BankManifest.ts`, `sound-manifest.json`, `audio-sizes.json`, `assets/<stem>.wav` (+ optional `aliases.json`)

When **Emit CLI hand-off (`aliases.json`)** is enabled, Studio writes `aliases.json` alongside `assets/<stem>.wav` without duplicating WAV files into a `raw-assets/` directory; invoke `@scene-grid/cli` with `scenegrid --input <export-dir>/assets --aliases <export-dir>/aliases.json`.

Optional runtime export settings (**RAM Quota (MiB)** `ram_quota_mb`, **Voice Limit** `global_voice_limit`, and **PRNG Seed** `seed`) are saved in `.studio.json` and emitted into `scenegrid.config.json` in **Combined JSON** mode (`ram_quota_mb` also governs Studio preflight RAM-quota checks across all modes). **Split JSON** and **ES / TypeScript Barrel** omit those top-level scalars by contract, so host applications using those formats must pass them directly to `new AudioEngine(config)`.

Studio metadata (`studio_format_version`, `target_console_version`, `target_console_commit`, local paths) is stored exclusively in `.studio.json` and is never written into SceneGrid runtime outputs.

## 6. External Compatibility Verification

After exporting a Combined JSON, Split JSON, or ES/TypeScript Barrel package, validate it against the sibling `../scenegrid-console` checkout using the steps in [docs/COMPATIBILITY-VERIFICATION.md](COMPATIBILITY-VERIFICATION.md) and [tools/compat-verify/README.md](../tools/compat-verify/README.md):

```powershell
# Install harness Ajv dependency if not already present (without creating a lockfile)
cd tools\compat-verify
npm install --no-package-lock
cd ..\..

# Validate fixtures + a real exported Combined JSON or Split JSON package directory
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir path/to/export_out

# Type-check a real exported ES / TypeScript Barrel directory
& "..\scenegrid-console\node_modules\.bin\tsc.cmd" --noEmit --strict --target ES2022 --module ESNext --moduleResolution bundler --resolveJsonModule --skipLibCheck path/to/ts-barrel/index.ts
```

## 7. Milestone 1 Scope Boundaries

Milestone 1 intentionally covers only:
- Buses, leaf sounds (`asset_stem` without unsupported `src`), single-bank sound membership, snapshots, events, and PCM `.wav` assets.

Deferred to later milestones:
- Container sounds (layered, smart-loop, switch, scatterer)
- RTPC curves and mappings
- Music FSM and quantization rules
- Chunked `.ogg` streaming and FFmpeg codec ladders
- Live audio playback and MCP server transport
