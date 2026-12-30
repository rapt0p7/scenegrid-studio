## Summary

Describe what this PR changes and why.

## Type of Change

- [ ] `feat` (new feature)
- [ ] `fix` (bug fix)
- [ ] `docs` (documentation only)
- [ ] `refactor` (no behavior change)
- [ ] `test` (tests only)
- [ ] `chore` / `ci` / `release`

## Checklist

- [ ] PR title and commits follow Conventional Commits (`<type>(<scope>): <summary>`)
- [ ] `cargo fmt --all -- --check` passes (if Rust code changed)
- [ ] `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` passes (if Rust code changed)
- [ ] `cargo test --workspace --locked` passes (if Rust code changed)
- [ ] `slint-viewer --check` passes and no hardcoded hex colors were added outside `crates/studio-desktop/ui/theme.slint` (if `.slint` UI changed)
- [ ] Lockstep `studio-mcp` parity updated in `schema/` and `dispatcher/` (if `studio-core` operations, schemas, or diagnostics changed)
- [ ] Studio-only metadata remains strictly inside `.studio.json` (no leaks into Console runtime exports)
- [ ] Affected documentation updated in the same PR (if behavior, schemas, or CLI changed)

## Verification Notes

List exact commands run and observed results (and note any manual GUI or external `compat-verify` checks still pending).
