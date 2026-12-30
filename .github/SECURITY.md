# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| `0.1.x` | :white_check_mark: |
| `< 0.1.0` | :x: |

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Instead, report them privately via GitHub Security Advisories:

- **https://github.com/rapt0p7/scenegrid-studio/security/advisories/new**

Please include as much detail as possible to help reproduce and assess the issue:

- Affected component (`studio-core`, `studio-mcp`, `studio-desktop`, or `compat-verify`)
- Version or commit SHA
- Minimal reproduction steps, `.studio.json` snippet, or malformed input file
- Expected vs. actual behavior and potential security impact

## Security-Relevant Surfaces

The following areas are especially important to report if you spot unexpected behavior:

- **`studio-mcp` `WorkspaceBoundary` path containment:** Any way to read, write, stage, export, or traverse outside the configured `--workspace` directory (including symlinks, Windows drive/UNC paths, or normalization edge cases).
- **WAV parser input hardening (`studio-core::scenegrid::wav` and `studio-desktop::audio::decoder`):** Crashes, panics, integer overflows, excessive memory allocation, or out-of-bounds reads when inspecting or decoding malformed or untrusted `.wav` files.
- **Export staging & overwrite safety (`studio-core::scenegrid::export`):** Unintended file deletion or writes outside the target export directory during atomic staging and commit.
