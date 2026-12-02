# External SceneGrid Compatibility Verification Harness

Standalone Node verification script that validates SceneGrid Studio Milestone 1 exported JSON fixtures and real exported WAV packages (`--package-dir`) directly against upstream `rapt0p7/scenegrid-console` (pinned to commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`).

Keeping this harness outside `Cargo.toml` ensures pure-Rust builds and `cargo test` require no Node.js runtime or network access.

## Usage

See [docs/COMPATIBILITY-VERIFICATION.md](../../docs/COMPATIBILITY-VERIFICATION.md) for full manual, TypeScript barrel check, and CI instructions.

```sh
# Install Ajv without creating or modifying a lockfile
cd tools/compat-verify
npm install --no-package-lock
cd ../..

# Validate golden fixtures
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings

# Validate golden fixtures + a real exported Combined JSON or Split JSON package
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir path/to/export_out
```

Use `--allow-unpinned` only when intentionally testing against a different SceneGrid Console revision.
