# Getting Started with SceneGrid Studio (`0.1.0`)

SceneGrid Studio is a local Rust + Slint authoring workstation and MCP server for **SceneGrid Console**, targeting **`@scene-grid/engine@0.4.0`** (pinned commit `5792402dde290faf7961af23237f1aff69117c25`).

## 1. Install or Build

### Option A — Extract a `0.1.0` Release Archive

1. Download your platform archive and `SHA256SUMS.txt` from GitHub Releases:
   - Windows (x64): `scenegrid-studio-v0.1.0-x86_64-pc-windows-msvc.zip`
   - Linux (x64): `scenegrid-studio-v0.1.0-x86_64-unknown-linux-gnu.tar.gz`
   - macOS (Apple Silicon): `scenegrid-studio-v0.1.0-aarch64-apple-darwin.tar.gz`
2. Verify the SHA-256 checksum against `SHA256SUMS.txt`:
   ```powershell
   # Windows (PowerShell)
   (Get-FileHash .\scenegrid-studio-v0.1.0-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash.ToLowerInvariant()
   Get-Content .\SHA256SUMS.txt
   ```
   ```sh
   # Linux / macOS
   sha256sum -c --ignore-missing SHA256SUMS.txt
   # macOS fallback: shasum -a 256 -c SHA256SUMS.txt
   ```
3. Extract the archive and **keep `scenegrid-studio` and `studio-mcp` side-by-side** in the same directory so **MCP Client Config** (`Ctrl+7`) automatically finds the sibling `studio-mcp` binary.
4. Launch `scenegrid-studio` (or `scenegrid-studio.exe`). Each archive also bundles `README.md`, `CHANGELOG.md`, `LICENSE`, and `THIRD-PARTY-LICENSES/Medeo-OFL.txt`.

### Option B — Build from Source

Prerequisites:
- **Rust >= `1.100.1`** (Edition `2024`, Cargo resolver `3`)
- **Linux system packages** (required for Slint 1.19 + `cpal`):
  ```sh
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends \
    pkg-config libasound2-dev libfontconfig1-dev libx11-dev libx11-xcb-dev
  ```
- **Windows:** standard MSVC toolchain; **macOS:** Xcode Command Line Tools.
- **Optional (external compatibility verification):** Node.js 20+ and a read-only sibling checkout of `../scenegrid-console` pinned to `5792402dde290faf7961af23237f1aff69117c25`.

```powershell
# Run tests and build workspace
cargo test --workspace --locked
cargo build --workspace --locked

# Launch the desktop application
cargo run -p scenegrid-studio
```

Optimized release binaries are written to `target/release/` (`target\release\scenegrid-studio.exe` and `target\release\studio-mcp.exe` on Windows).

## 2. First Project Walkthrough

1. **Create and save `.studio.json` first (`Ctrl+7`):**
   - Set **Project Name**, **Target Console** version (default `0.4.0`), and optional **Source WAV Dir** (for example `raw`).
   - Click **Save As** (`Ctrl+Shift+S`) to establish the project root so relative WAV paths stay portable.
   - Any unsaved edit displays an **Unsaved** badge and prompts **Save / Discard / Cancel** before **New**, **Open**, **Reload from Disk** (`Ctrl+R`), or closing the window.
2. **Mix visually with Buses & Live Snapshot Preview (`Ctrl+1`, `Ctrl+M`):**
   - Press `Ctrl+M` to switch between the **Visual Mixer Console** (vertical channel strips, interactive faders `[0.0, 2.0]`, dB/linear readouts, double-click unity reset, `FX`/`SC`/`OVR`/`RTPC` badges) and the **Bus Editor**.
   - Select a snapshot in the Mixer header to preview and edit snapshot bus overrides live.
   - Use **Snapshots** (`Ctrl+4`) to configure `gain`, `filter` (`Inherit`/`Clear`/`Set`), `sends` (`Set`/`Remove`), and inline `rtpc` overrides.
3. **Author Sounds & Import WAVs (`Ctrl+2`, `Ctrl+6`):**
   - Create any of the 6 sound kinds on `+ New Sound`: `Leaf`, `Container`, `Layered`, `Switch`, `Scatterer` (including `sync`), or `SmartLoop`.
   - Use **Batch Import WAVs** (`Assets (WAV)`, `Ctrl+6`) to import multiple `.wav` files at once and optionally create leaf sounds.
   - Assign loadable sounds (`Leaf`, `Layered`, `SmartLoop`) to a single **Bank** (`Ctrl+3`). `Container`, `Switch`, and `Scatterer` are bank-exempt.
4. **Add RTPC Parameters & Inline Curves (`Ctrl+8`):**
   - Define global parameters in **RTPC Params** (`default_value`, `attack`, `release`), then add inline `rtpc` bindings on Buses, Snapshots, or Sounds (`Leaf`/`Container`/`Switch`/`Scatterer`).
   - Switch between **Preset** (`linear`, `logarithmic`, `exponential`, `s-curve`) and custom **Points** (`Point2D[]`) modes with the live HiDPI anti-aliased curve preview and hover probe.
5. **Edit SmartLoop Regions, Beat Grid & Audition Locally (`Ctrl+2`, `Space`):**
   - On a `SmartLoop` sound, bind a PCM `.wav`, set `bpm` / `beatsPerBar` / `crossfade`, and define named regions and magnets in the **Visual Region Timeline Strip**.
   - Mark bridge segments with the **`TRN`** transition-region checkbox (Studio-only metadata in `.studio.json`, never leaked to runtime exports).
   - Press `Space` or use the top transport bar to audition WAVs and `SmartLoop`s locally with `cpal` equal-power quantized crossfading, beat-grid lines, live playhead, and `Q` quantization markers.
6. **Build a Visual Music FSM (`Ctrl+9`) & Events (`Ctrl+5`):**
   - Switch between the interactive **Graph** view (pan by dragging, zoom with controls/`Fit` or scroll-wheel zoom-to-cursor) and **Cards** view in **Music FSM**.
   - Author ordered multi-action **Events** using all 16 `EventAction` variants (including `set_rtpc`, `start_loop`, `stop_loop`, `music_transition`, and `play_stinger`) plus `delay`, `probability`, `tags`, and `condition`.
7. **Inspect Issues with Diagnostics Spotlight:**
   - Click any entry in the bottom **Diagnostics** dock to navigate directly across all `116` `DiagnosticCode`s, auto-scroll to the target field, and highlight it with a dismissible callout pill (`FIX`/`CHECK`/`INFO`).
8. **Use Safe Rename & Undo/Redo:**
   - Existing IDs are locked read-only; use the **Rename** strip in any editor to atomically update all cross-references across the project in a single Undo/Redo step (`Ctrl+Z` / `Ctrl+Y` or `Ctrl+Shift+Z`).

## 3. WAV Format Rules & Single-Dot Stems

Before planning or exporting, Studio inspects every source `.wav` file directly on disk:

- **Supported encoding:** Uncompressed integer PCM (`WAVE_FORMAT_PCM` tag `0x0001`, or `WAVE_FORMAT_EXTENSIBLE` `0xFFFE` with integer PCM subformat GUID).
- **Supported bit depths:** `8`-bit unsigned PCM, `16`-bit, `24`-bit, or `32`-bit little-endian integer PCM, mono or multi-channel, non-zero frames, matching `block_align` and `byte_rate`.
- **Rejected formats for export:** Compressed/non-PCM encodings (IEEE float, ADPCM, A-law, mu-law), missing/unreadable paths, corrupt headers, or truncated `data` chunks.
- **Single-dot filename stem rule:** Sound IDs, asset stems, and exported filenames (`assets/<stem>.wav`) must use single-dot stems containing only `[A-Za-z0-9_-]` (no extra dots such as `kick.v1.wav`).
- **PCM RAM size calculation:** `audio-sizes.json` / `precalculatedSizes` uses SceneGrid Engine's decoded Web Audio 32-bit float PCM footprint `(sample_frames * channels * 4) / 1_048_576` MiB.

## 4. Preflight, Dry-Run Plan, and Export (`Ctrl+7`)

1. **Run Preflight:** Validate all buses, sounds, banks, snapshots, events, RTPC params/curves, `SmartLoop`s, `musicFSM`, and WAV files.
2. **Plan Export (Dry Run):** Set destination folder, packaging mode, and `assetBaseUrl` (default `assets`), then click **Plan Export**. Zero files are written; the preview lists all planned outputs, copied WAVs, and decoded MiB values.
3. **Export Package:** Studio stages files in a temporary directory and commits atomically:
   - **Combined JSON:** `scenegrid.config.json`, `sound-manifest.json`, `audio-sizes.json`, `assets/<stem>.wav` (+ optional `aliases.json`)
   - **Split JSON:** `buses.json`, `snapshots.json`, `sound-map.json`, `events.json`, `banks.json`, `sound-manifest.json`, `audio-sizes.json`, conditional `rtpc-manifest.json` & `music-fsm.json`, `assets/<stem>.wav` (+ optional `aliases.json`)
   - **ES / TypeScript Barrel:** `index.ts`, `Buses.ts`, `Snapshots.ts`, `SoundMap.ts`, `Events.ts`, `BankManifest.ts`, conditional `RTPCManifest.ts` & `MusicFSM.ts`, `sound-manifest.json`, `audio-sizes.json`, `assets/<stem>.wav` (+ optional `aliases.json`, plus opt-in 5-key `SceneGridRegistry` module augmentation)

Optional runtime settings (**RAM Quota (MiB)** `ram_quota_mb`, **Voice Limit** `global_voice_limit`, **PRNG Seed** `seed`, and **`sequencer.ppqn`**) are saved in `.studio.json` and emitted in **Combined JSON** (`ram_quota_mb` is checked during preflight across all modes). **Split JSON** and **ES / TypeScript Barrel** omit those top-level scalars by Console contract.

Studio metadata (`studio_format_version`, `target_console_version`, `target_console_commit`, local paths, `transition_regions`) stays exclusively in `.studio.json` and is never written to SceneGrid runtime outputs. Legacy `0.3.0` `.studio.json` files load, validate, and export losslessly.

## 5. Connect an AI Client via MCP (`Ctrl+7`)

1. Open **Project & Export** (`Ctrl+7`) and find the **MCP Client Config (studio-mcp)** panel.
2. When `scenegrid-studio` and `studio-mcp` sit side-by-side (as in every `0.1.0` release archive or after building both targets), the badge reads **`BINARY FOUND`** with the full path pre-populated.
3. Click **Copy JSON** and paste it into your MCP client configuration (Claude Desktop, Cursor, VS Code, etc.).
4. After an MCP client edits `.studio.json` on disk, press **`Ctrl+R`** (**Reload**) in SceneGrid Studio to refresh the UI.

See [docs/MCP-SERVER.md](./MCP-SERVER.md) for full CLI flags, protocol framing, `WorkspaceBoundary` guarantees, and the 60-tool catalog.

## 6. External Compatibility Verification

Validate exported Combined JSON, Split JSON, or ES/TypeScript Barrel packages against the sibling `../scenegrid-console` checkout using [docs/COMPATIBILITY-VERIFICATION.md](./COMPATIBILITY-VERIFICATION.md) and [tools/compat-verify/README.md](../tools/compat-verify/README.md):

```powershell
# Validate fixtures + a real exported Combined JSON or Split JSON package directory
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir path/to/export_out

# Type-check a real exported ES / TypeScript Barrel directory
& "..\scenegrid-console\node_modules\.bin\tsc.cmd" --noEmit --strict --target ES2022 --module ESNext --moduleResolution bundler --resolveJsonModule --skipLibCheck path/to/ts-barrel/index.ts
```

## 7. `0.1.0` Scope & Limitations

- **Post-`0.1.0` items:** Stage 2 Live Preview Bridge to `@scene-grid/engine` and chunked `.ogg` streaming / FFmpeg codec ladders are deferred beyond `0.1.0`.
- **Platform verification:** Windows interactive GUI, native dialogs, and audible auditioning were verified manually. Linux and macOS automated builds and headless tests pass in CI, while interactive GUI, native-dialog, and audible verification on Linux and macOS remain manual/accepted limitations.
