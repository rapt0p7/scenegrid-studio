# External SceneGrid Compatibility Verification Harness

Standalone Node verification script that validates SceneGrid Studio Milestone 1 exported JSON fixtures directly against upstream `rapt0p7/scenegrid-console` (pinned to commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`).

Keeping this harness outside `Cargo.toml` ensures pure-Rust builds and `cargo test` require no Node.js runtime or network access.

## Usage

See [docs/COMPATIBILITY-VERIFICATION.md](../../docs/COMPATIBILITY-VERIFICATION.md) for full manual and CI instructions.

```sh
cd tools/compat-verify
npm ci
node verify.mjs --console-dir /path/to/scenegrid-console --fail-on-warnings
```
