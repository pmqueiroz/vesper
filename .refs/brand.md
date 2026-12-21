# Brand assets

Sources came from an external design kit; only what the project ships or
links lives in the repo. The tray glyph is code, not a file: see
[tray.md](./tray.md#glyph-trayicon).

## Where things live

- `assets/icon/`: master app icon (`vesper.svg` full-bleed for Windows and
  Linux, `vesper-macos.svg` squircle with Apple's margins, PNG renders) and
  `Vesper.icns`.
- `assets/readme/`: README header, light and dark, at 2x for retina; the
  README switches them with `<picture>` and `prefers-color-scheme`.
- `assets/social/vesper-og.png`: 1280×640 GitHub social preview. GitHub has
  no API for it; upload it in the repo's Settings.
- `crates/vesper/assets/vesper.ico`: the Windows exe icon. It lives inside
  the crate because `build.rs` reads it relative to the crate root.

## App icon

- Below 48 px the art switches to a simplified version (no glow, ripples or
  reflection). The 16 px renders are further cleaned by hand: the half-pixel
  horizon blend and the reflection dot turned to mud at that size.
- `.ico` and `.icns` hold PNG entries (Vista+ / macOS 10.7+). There is no
  generator in the repo; rebuild them from PNGs with any packer, keeping
  each entry 32-bit RGBA (palette PNGs are not safe in icon resources).
- `scripts/package-macos.sh` copies `Vesper.icns` into `Vesper.app` and sets
  `CFBundleIconFile`; the app still has no Dock icon (`LSUIElement`), the
  icon shows in Finder, Launchpad and permission prompts.

## Windows exe icon (`crates/vesper/build.rs`)

- Writes a `.res` file (icon images plus one group, id 1, which Explorer
  uses as the exe icon) and passes it to the linker with
  `rustc-link-arg-bins`. `link.exe` accepts `.res` input directly, so no
  `rc.exe`, SDK lookup or `embed-resource` dependency is needed.
- MSVC only: GNU `ld` can't read `.res` (it needs `windres` to make a COFF
  object), so `windows-gnu` builds (the CI cross-clippy) get no icon.
- Both binaries get it, so the scoop Start menu shortcut to `vesper-tray`
  shows the icon.

## Gaps

- The Linux release tarball ships no icon or `.desktop` file; packagers can
  take `assets/icon/vesper.svg`.
- The `.res` layout was checked by parsing it; the first real MSVC link is
  the Windows CI `test` job, which builds the bins.
