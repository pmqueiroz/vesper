# CI/CD

GitHub Actions, `.github/workflows/ci.yml`. Runs on push to `main`, every PR
into `main` and manual dispatch; a newer run on the same ref cancels the
older one.

Toolchain is pinned in `rust-toolchain.toml` (version, `rustfmt`/`clippy`,
and the Apple and Windows cross targets); each job installs it with
`rustup toolchain install`. Bump the file when the local toolchain moves.
`RUSTFLAGS=-D warnings` makes every warning fatal in CI.

## Jobs

- **`checks`** (Linux) — `cargo fmt --check`, then clippy for the host,
  `aarch64-apple-darwin` and `x86_64-pc-windows-gnu`. The cross-target
  clippy runs are the only compile gate the macOS/Windows FFI gets before
  the matrix, and they need no SDK because `check`/`clippy` never link.
- **`test`** (Linux, macOS, Windows) — `cargo test --workspace` natively,
  which is what exercises the per-OS shared-memory code (`shm_open` layout
  differences, Win32 file mappings) and the per-OS FFI layout tests. Needs
  `checks`.
- **`macos-driver`** — builds the universal `Vesper.driver` with
  `scripts/package-macos-driver.sh` (ad-hoc signed) and uploads it as an
  artifact for 14 days. Needs `test`.

## Not set up yet

- No test touches a real audio device or server: runners have no PulseAudio/
  PipeWire, the HAL plug-in is never loaded into coreaudiod, and WASAPI never
  opens an endpoint. Audio paths are verified only by layout, loading and
  error-path tests plus the in-memory end-to-end bridge test.
- No release pipeline: no Developer ID signing or notarization for
  `Vesper.driver` (required to install it outside development machines), no
  binary releases of `vesper`.
