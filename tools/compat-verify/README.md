# External SceneGrid Compatibility Verification Harness

Standalone Node verification script and temporary export helper that validate SceneGrid Studio Milestone 1 exported JSON fixtures and real exported WAV packages (`--package-dir`) directly against upstream `rapt0p7/scenegrid-console` (pinned to commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`).

Keeping this harness outside the root `Cargo.toml` workspace ensures pure-Rust builds and `cargo test` require no Node.js runtime or network access.

## Usage

See [docs/COMPATIBILITY-VERIFICATION.md](../../docs/COMPATIBILITY-VERIFICATION.md) for full manual, TypeScript barrel check, and CI instructions.

```sh
# 1. Validate golden fixtures (uses ajv from --console-dir/node_modules if installed via `npm ci`,
#    or run `npm --prefix tools/compat-verify install --no-package-lock` locally)
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings

# 2. Generate temporary Combined, Split, and ES/TypeScript Barrel exports using studio-core
cargo run --manifest-path tools/compat-verify/export-helper/Cargo.toml --locked -- /tmp/compat-exports

# 3. Validate a real exported Combined JSON or Split JSON package
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir /tmp/compat-exports/multi-bus-basic/combined
```

Use `--allow-unpinned` only when intentionally testing against a different SceneGrid Console revision.
