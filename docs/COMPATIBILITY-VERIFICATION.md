# External SceneGrid Compatibility Verification

SceneGrid Studio keeps pure-Rust builds and `cargo test` free of JavaScript/Node.js dependencies. Upstream compatibility against [`rapt0p7/scenegrid-console`](https://github.com/rapt0p7/scenegrid-console) is verified via the separate external harness in [`tools/compat-verify/`](../tools/compat-verify/verify.mjs), pinned to commit:

- **Pinned commit SHA:** `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`
- **Target `@scene-grid/engine` version:** `0.3.0`

## What the External Harness Checks

For each Milestone 1 positive fixture (`minimal-valid` and `multi-bus-basic`, in both **Combined JSON** and **reassembled Split JSON** forms):

1. Verifies the `--console-dir` checkout is at commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5` (unless `--allow-unpinned` is passed).
2. Validates the payload against the upstream Draft-07 JSON Schema at `<console-dir>/packages/mcp-server/generated/schema.json` via `ajv`.
3. Executes `@scene-grid/engine`'s `ConsistencyChecker.validate(payload, { isReturnWithReport: true })`.
4. Reports schema pass/fail, error count, and warning count, exiting non-zero on schema failures, engine validation errors, or (with `--fail-on-warnings`) any warnings.
5. When `--package-dir <path>` is provided, additionally validates a real exported **Combined JSON** (`scenegrid.config.json`) or **Split JSON** package on disk and checks that every asset file referenced in `manifest[*].url` exists under that directory.

## Running Locally (Manual)

Prerequisites:
- Node.js 20+ and npm
- A read-only clone of `rapt0p7/scenegrid-console` checked out at `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`

Steps:

```sh
# 1. Prepare upstream SceneGrid Console at the pinned SHA (read-only)
git clone https://github.com/rapt0p7/scenegrid-console.git ../scenegrid-console
git -C ../scenegrid-console checkout 7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5
npm --prefix ../scenegrid-console ci
npm --prefix ../scenegrid-console run build --workspace=@scene-grid/shared
npm --prefix ../scenegrid-console run build --workspace=@scene-grid/engine

# 2. Install harness dependencies in SceneGrid Studio without creating a lockfile
cd tools/compat-verify
npm install --no-package-lock
cd ../..

# 3. Validate golden fixtures (treat any unexpected warnings as failures)
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings

# 4. Validate a real exported Combined JSON or Split JSON WAV package directory
node tools/compat-verify/verify.mjs --console-dir ../scenegrid-console --fail-on-warnings --package-dir path/to/export_out
```

*(Or set `SCENEGRID_CONSOLE_DIR=../scenegrid-console` instead of passing `--console-dir`.)*

### Type-Checking Generated ES / TypeScript Barrel Exports

Use SceneGrid Console's TypeScript compiler to type-check either the golden fixture barrel or a real exported `ES / TypeScript Barrel` package:

```powershell
# Golden fixture barrels
& "..\scenegrid-console\node_modules\.bin\tsc.cmd" --noEmit --strict --target ES2022 --module ESNext --moduleResolution bundler --resolveJsonModule --skipLibCheck crates/studio-core/tests/fixtures/minimal-valid/expected/ts-barrel/index.ts
& "..\scenegrid-console\node_modules\.bin\tsc.cmd" --noEmit --strict --target ES2022 --module ESNext --moduleResolution bundler --resolveJsonModule --skipLibCheck crates/studio-core/tests/fixtures/multi-bus-basic/expected/ts-barrel/index.ts

# Real exported ES / TypeScript Barrel package
& "..\scenegrid-console\node_modules\.bin\tsc.cmd" --noEmit --strict --target ES2022 --module ESNext --moduleResolution bundler --resolveJsonModule --skipLibCheck path/to/ts-barrel/index.ts
```

## Running in CI

Keep Rust checks (`cargo test --workspace`) independent of upstream builds, and add a dedicated compatibility job:

```yaml
compat-verify:
  runs-on: ubuntu-latest
  steps:
    - name: Checkout scenegrid-studio
      uses: actions/checkout@v4

    - name: Checkout pinned scenegrid-console
      uses: actions/checkout@v4
      with:
        repository: rapt0p7/scenegrid-console
        ref: 7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5
        path: .compat-upstream

    - name: Setup Node.js
      uses: actions/setup-node@v4
      with:
        node-version: "22"

    - name: Build @scene-grid/engine
      working-directory: .compat-upstream
      run: |
        npm ci
        npm run build --workspace=@scene-grid/shared
        npm run build --workspace=@scene-grid/engine

    - name: Run Studio external compatibility check
      run: |
        npm --prefix tools/compat-verify install
        node tools/compat-verify/verify.mjs --console-dir .compat-upstream --fail-on-warnings
```
