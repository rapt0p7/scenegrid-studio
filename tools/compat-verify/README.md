# External SceneGrid Compatibility Verification Harness

Standalone Node verification script and temporary export helper that validate SceneGrid Studio exported JSON fixtures (`minimal-valid`, `multi-bus-basic`, `m3-mixing-and-events`, `m6-composite-sounds`, `m7-rtpc-and-curves`, `m8-music-and-smartloop`) and real exported WAV packages (`--package-dir`) directly against upstream `rapt0p7/scenegrid-console` (pinned to `0.4.0` commit `5792402dde290faf7961af23237f1aff69117c25`).

Keeping this harness outside the root `Cargo.toml` workspace ensures pure-Rust builds and `cargo test` require no Node.js runtime or network access.

## Usage

See [docs/COMPATIBILITY-VERIFICATION.md](../../docs/COMPATIBILITY-VERIFICATION.md) for full manual, TypeScript barrel check (including opt-in `SceneGridRegistry` augmentation), and CI instructions.

```sh
# 1. Validate golden fixtures (uses ajv from --console-dir/node_modules if installed via `npm ci`,
#    or run `npm --prefix tools/compat-verify install --no-package-lock` locally)
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings

# 2. Generate temporary Combined, Split, standalone TS Barrel, and SceneGridRegistry TS Barrel (`ts-barrel-registry`) packages using studio-core
cargo run --manifest-path tools/compat-verify/export-helper/Cargo.toml --locked -- /tmp/compat-exports

# 3. Validate a real exported Combined JSON or Split JSON package
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m3-mixing-and-events/combined
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m6-composite-sounds/combined
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m7-rtpc-and-curves/combined
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m7-rtpc-and-curves/split
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m8-music-and-smartloop/combined
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/m8-music-and-smartloop/split

# 4. Type-check opt-in SceneGridRegistry augmentation (`ts-barrel-registry`) via separate per-fixture tsconfigs mapping `@scene-grid/engine` and `@scene-grid/shared`
../scenegrid-console/node_modules/.bin/tsc -p /tmp/compat-exports/tsconfig.registry.m3-mixing-and-events.json
../scenegrid-console/node_modules/.bin/tsc -p /tmp/compat-exports/tsconfig.registry.m6-composite-sounds.json
../scenegrid-console/node_modules/.bin/tsc -p /tmp/compat-exports/tsconfig.registry.m7-rtpc-and-curves.json
../scenegrid-console/node_modules/.bin/tsc -p /tmp/compat-exports/tsconfig.registry.m8-music-and-smartloop.json
```

Use `--allow-unpinned` only when intentionally testing against a different SceneGrid Console revision.
