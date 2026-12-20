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
- **`macos-package`** — runs `scripts/package-macos.sh`, the exact release
  packaging, and keeps the tarball for 14 days. Needs `test`.

## Release (`.github/workflows/release.yml`)

Push a `vX.Y.Z` tag. **The tag must equal the workspace version** in
`Cargo.toml` (the `version` job fails otherwise), so bump the version, merge,
then tag.

- `package-macos`: `scripts/package-macos.sh` builds one universal tarball
  holding the `vesper` CLI, `Vesper.app` (the tray, `vesper-tray` inside)
  and `Vesper.driver`, so a single cask installs all three. The cask's
  `uninstall` quits the app and unloads the `dev.vesper` LaunchAgent.
- `package-windows`: zip of `vesper.exe` and `vesper-tray.exe`; scoop puts
  only `vesper` on PATH and adds a "Vesper" Start menu shortcut to the tray.
  `.cargo/config.toml` links the MSVC CRT statically, so it runs without the
  VC++ redistributable.
- `package-linux`: tarball of both binaries on `ubuntu-22.04`, for an older
  glibc baseline.
- `release`: one GitHub release with every archive plus a `.sha256` each.
- `publish-homebrew` rewrites `Casks/vesper.rb` in `pmqueiroz/homebrew-tap`;
  `publish-scoop` rewrites `vesper.json` in `pmqueiroz/scoop-bucket`. Each
  pushes over SSH with a write-enabled **deploy key** scoped to that one repo
  (secrets `HOMEBREW_TAP_DEPLOY_KEY`, `SCOOP_BUCKET_DEPLOY_KEY`; public
  halves titled "vesper release" in each repo's deploy keys). Deploy keys
  instead of PATs: least privilege, no expiry, and creatable from the CLI.
  To rotate, generate a new ed25519 pair, `gh repo deploy-key add
  --allow-write` the public key, `gh secret set` the private key, and delete
  the old deploy key.
- **It is a cask, not a formula**, because the driver must land in
  `/Library/Audio/Plug-Ins/HAL` and `coreaudiod` must restart, and only
  casks can do privileged installs. Casks quarantine downloads, and an
  unnotarized, quarantined driver/binary is blocked by Gatekeeper; the
  `postflight` strips `com.apple.quarantine`. Notarization would remove the
  need for that.

## Not set up yet

- No test touches a real audio device or server: runners have no PulseAudio/
  PipeWire, the HAL plug-in is never loaded into coreaudiod, and WASAPI never
  opens an endpoint. Audio paths are verified only by layout, loading and
  error-path tests plus the in-memory end-to-end bridge test.
- No Developer ID signing or notarization: artifacts are ad-hoc signed
  (`VESPER_SIGNING_IDENTITY` is the hook for a real identity).
- No Linux package-manager publishing and no Windows ARM64 build.
