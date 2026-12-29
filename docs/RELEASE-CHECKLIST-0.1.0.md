# SceneGrid Studio `0.1.0` Release Checklist

Concise runbook for tagging, building, verifying, and publishing `v0.1.0` via [`.github/workflows/release.yml`](../.github/workflows/release.yml).

---

## 1. Pre-Tag Checks

- [ ] Confirm `Cargo.toml` `[workspace.package].version` is `"0.1.0"` and `Cargo.lock` is committed cleanly.
- [ ] Confirm `CHANGELOG.md` has the finalized `## [0.1.0] - 2026-12-29` section.
- [ ] Confirm `main` CI (`.github/workflows/ci.yml`) is green for the release commit:
  - `Format`
  - `Build & Test` (`ubuntu-latest`, `macos-latest`, `windows-latest`)
  - `MSRV (1.100.1)`
  - `SceneGrid Compatibility (0.4.0 / 5792402d)`
- [ ] Verify local workspace sanity on the release commit:
  ```sh
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
  cargo test --workspace --locked
  ```
- [ ] (Optional) Trigger `.github/workflows/release.yml` manually via **Actions → Release → Run workflow** with `dry_run: true` to confirm all 3 release matrix targets build, pass `studio-mcp --version`/`--help` smoke checks, and upload workflow artifacts without publishing a GitHub Release.

## 2. Tag & Push (Manual Release Step)

Run only after all pre-tag checks pass on the target commit on `main`:

```sh
git tag -a v0.1.0 -m "Release v0.1.0"
git push origin v0.1.0
```

> Pushing `v0.1.0` triggers `.github/workflows/release.yml`, validates that `v0.1.0` matches `Cargo.toml` (`0.1.0`), builds all 3 targets, verifies combined `SHA256SUMS.txt`, extracts release notes from `CHANGELOG.md`, and publishes the GitHub Release.

## 3. GitHub Actions `release.yml` Verification

- [ ] `prepare` job succeeds (`cargo_version=0.1.0`, `release_tag=v0.1.0`).
- [ ] All 3 `build` matrix jobs succeed:
  - `x86_64-pc-windows-msvc` → `scenegrid-studio-v0.1.0-x86_64-pc-windows-msvc.zip`
  - `x86_64-unknown-linux-gnu` → `scenegrid-studio-v0.1.0-x86_64-unknown-linux-gnu.tar.gz`
  - `aarch64-apple-darwin` → `scenegrid-studio-v0.1.0-aarch64-apple-darwin.tar.gz`
- [ ] `publish-release` job succeeds (`sha256sum -c SHA256SUMS.txt` passes).
- [ ] GitHub Release `v0.1.0` shows all 4 assets (`3` archives + `SHA256SUMS.txt`) and release notes extracted from `CHANGELOG.md`.

## 4. Post-Release Windows Downloaded-Archive Smoke Test

Download `scenegrid-studio-v0.1.0-x86_64-pc-windows-msvc.zip` and `SHA256SUMS.txt` from the published GitHub Release:

- [ ] Verify archive checksum matches `SHA256SUMS.txt`:
  ```powershell
  (Get-FileHash .\scenegrid-studio-v0.1.0-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash.ToLowerInvariant()
  Get-Content .\SHA256SUMS.txt
  ```
- [ ] Extract archive to a clean directory (outside the repo) and verify layout:
  - `scenegrid-studio.exe`
  - `studio-mcp.exe` (side-by-side with `scenegrid-studio.exe`)
  - `README.md`
  - `CHANGELOG.md`
  - `LICENSE`
  - `THIRD-PARTY-LICENSES/Medeo-OFL.txt`
- [ ] Run CLI smoke checks:
  ```powershell
  .\studio-mcp.exe --version   # expects: scenegrid-studio-mcp 0.1.0
  .\studio-mcp.exe --help      # expects exit code 0
  ```
- [ ] Launch `scenegrid-studio.exe`:
  - Open **Project & Export** (`Ctrl+7`) and verify **MCP Client Config** displays `BINARY FOUND` pointing to the extracted sibling `studio-mcp.exe`.
  - Open a sample project with WAV / `SmartLoop` assets, confirm local audio auditioning (`Space`), check **Diagnostics**, and verify clean exit with no lingering errors or crashes.

## 5. Platform Verification Note & Post-Release Closure

- **Windows:** Interactive GUI, native dialogs, and audible auditioning verified manually.
- **Linux / macOS:** Automated release builds and CI headless tests run on GitHub-hosted runners; interactive GUI, native-dialog, and audible verification on Linux and macOS remain a **manual / accepted limitation** for `0.1.0`.
- [ ] After verifying the published `v0.1.0` release, update [`ROADMAP.md`](../ROADMAP.md) to mark Milestone 14 complete.
