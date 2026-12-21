# Tray and autostart

The tray is a thin UI over the engine (see
[architecture.md](./architecture.md#engine-vesperengine)): a glyph, a custom
popover opened by a left click, a minimal native menu (Open Vesper, Quit) on
right click, and `Engine::poll` driven from a UI timer.

## Shared model (`vesper::tray`)

- `Tray::fallback_menu` (and `Tray::menu`, the full native menu kept only for
  Linux without X11) records one `Action` per clickable item; item ids are
  indexes into that list, so **an id is only valid against the menu that
  produced it**. Each platform rebuilds before showing and dispatches the id
  the OS returns; `Action::Open` opens the popover instead of applying.
- `Tray::snapshot` / `Tray::handle` are the popover's only contact with the
  engine: the popover emits `Effect`s, `handle` applies them through the
  same `apply` the menus use and returns what the platform must do
  (`Request::Close`, `Copy`, `Quit`).
- `checked: None` marks plain commands (Unpair, Quit); hosts that draw empty
  checkboxes for unchecked toggles would otherwise put one next to them.
- The engine lives in a `thread_local` on the UI thread (the backend is not
  `Send`), and platform callbacks reach it through `tray::with`.
- On Windows `tray::run` shows startup errors in a message box:
  `vesper-tray` has no console, so stderr goes nowhere.

## Glyph (`tray::icon`)

- One rasterizer draws the tray glyph for all three OSes: a four-point star
  over a horizon bar. Idle is an outlined star over a broken horizon,
  connected a solid star over an unbroken one; the states differ by shape,
  not color, so they read on monochrome template images too.
- `HINTED` holds hand-tuned layouts for 16 to 24 px (the kit's pixel-hinted
  SVGs); other sizes scale the nearest smaller one and round the horizon to
  whole pixels. Retune a size there, not by scaling.
- `Ink` picks the color: `Template` (black, macOS tints it), `OnLight`
  (brand Ink, for light panels) and `OnDark` (white). Variants are cfg-gated
  per OS so `-D warnings` doesn't flag the unused ones.

## Popover (`vesper::popover`)

The design handoff is the "Vesper tray popover" canvas (Popover and Handoff
artboards); sizes, tokens and copy come from there.

- Platform-free core: `model` (state, input → `Effect`), `layout` (builds a
  `Scene` at the fixed 340×565 logical size), `scene` (display list + hit
  regions), `theme` (dark/light glass tokens). Backends only paint a `Scene`
  and translate native events into `Input`, so layout and behavior are
  tested once (`popover::layout` tests) and look the same everywhere.
- `Measure` is the one thing layout needs from a backend: text widths come
  from the real font stack, so truncation (middle ellipsis for device names)
  matches what is drawn.
- Rows keep fixed heights so the panel never resizes; drill-downs replace the
  content in place and long device lists scroll inside a clip.
- Switches update the snapshot optimistically, then `handle` re-reads the
  engine, so a failed apply snaps back on the next frame.
- Frames: ~60 fps only while something animates, ~15 fps while connected on
  the main view (meters), none otherwise. Meters use a fast attack and an
  0.82-per-frame release on top of the bridge's raw peaks.
- Fonts are the system UI face and the system monospace (SF Mono, Cascadia
  Mono/Consolas, JetBrains Mono if installed on Linux) rather than a bundled
  JetBrains Mono: registering a bundled font for DirectWrite needs a custom
  font-collection loader.
- `VESPER_SNAPSHOTS=<dir> cargo test -p vesper --lib renders_snapshots --
  --ignored` renders every state through the real pango/cairo painter to
  PNGs, without an X server: the way to check layout changes by eye.

## Windows (`tray::windows`)

- A hidden top-level window owns the `Shell_NotifyIcon` icon. A message-only
  window can't take the foreground, and `TrackPopupMenu` needs that or the
  menu won't close on an outside click. The `WM_NULL` post after it is the
  documented workaround for the same quirk.
- Legacy notify-icon version (no `NIM_SETVERSION`), so the callback's
  `lParam` is the raw mouse message.
- Re-adds the icon on the `TaskbarCreated` broadcast, which fires when
  Explorer restarts.
- The icon is drawn by `tray::icon` at `SM_CXSMICON` size, so it is crisp at
  any DPI; `&` in labels is doubled (menu mnemonics).
- The glyph is monochrome, so its ink follows the taskbar, not the app
  theme: `SystemUsesLightTheme` (missing on older Windows means dark). It is
  re-read on `WM_SETTINGCHANGE`, which only reaches top-level windows,
  another reason the owner window isn't message-only.
- `NotifyIconData` and `WndClassEx` layouts are pinned by tests (Windows CI
  only).
- The process opts into per-monitor DPI v2 at start so the popover and glyph
  render at physical resolution; this needs Windows 10 1703+.
- Popover (`popover::win32`, `popover::direct2d`): a `WS_POPUP` tool window
  with an acrylic accent, painted by Direct2D/DirectWrite
  through hand-indexed COM vtables (no crate). **Vtable indices are the
  declaration order in `d2d1.h`/`dwrite.h`**; a wrong one crashes, so change
  them only against the headers. Methods that return structs are avoided:
  MSVC member functions return those through a hidden pointer, unlike C.
- Glass is the undocumented `SetWindowCompositionAttribute` acrylic accent
  (looked up with `GetProcAddress`), not `DWMWA_SYSTEMBACKDROP_TYPE`: the
  system backdrop drew the panel as a grey fill on this borderless popup.
  **The accent carries the tint** (the theme's panel colour at
  `ACRYLIC_TINT` alpha) and the scene's panel fill is dropped to 0
  (`Theme::over_material(0.0)`). A near-zero accent tint renders the
  acrylic as solid black on current Windows 11, and any panel fill drawn
  over the accent flattens it to an opaque panel.
- The accent fills the whole window and DWM clips it to its 8 px rounding,
  so on Windows the panel's radius is 8 px (`Theme::with_radius`), 0 where
  rounding isn't available (Windows 10). DWM's border is turned off
  (`DWMWA_BORDER_COLOR` none); the scene draws its own. "Transparency
  effects" off gets the solid fill.
- Placement: `Shell_NotifyIconGetRect` plus the taskbar edge, 12 px off the
  taskbar. Deactivation closes it; a click on the icon right after that
  (`REOPEN_GUARD`) is the same click and doesn't reopen it.
- Letter tracking is ignored (it needs `IDWriteTextLayout1`), and there is no
  open fade.

## macOS (`tray::macos`)

- Raw Objective-C runtime: every `objc_msgSend` is transmuted to the exact
  argument types (`msg!`). It must never be called variadically: arm64
  passes variadic arguments on the stack.
- A runtime-registered `VesperTrayHandler` class is the menu delegate
  (`menuNeedsUpdate:` rebuilds), the item target (`activate:` reads the
  tag) and the timer target (`tick:`).
- The timer is added in `NSRunLoopCommonModes` so the engine keeps polling
  while a menu is open (tracking mode).
- The icon is a template `NSImage` built from `tray::icon` bitmaps at 1x and
  2x of 18 pt, so macOS tints it for light and dark menu bars. Each
  `NSBitmapImageRep` needs `setSize:` in points or the 2x rep draws twice as
  large. A text title is used if the image can't be built.
- Quit exits the process after stopping the engine (`tray::exit`): `[NSApp
  run]` never returns normally.
- The status button sends its action on left and right mouse up; right (or
  control) click pops the fallback menu, left toggles the popover.
- Popover (`popover::appkit`, `popover::quartz`): a non-activating `NSPanel`
  subclass that can become key, an `NSVisualEffectView` (full-screen UI material)
  under a flipped `NSView` drawing the scene with CoreGraphics + CoreText.
  The effect view is rounded with a stretchable `maskImage`, not a layer
  corner radius with `masksToBounds`, which loses the behind-window blur.
  The popover material frosts too heavily to see the background, so the
  lighter full-screen UI material is used and the panel tint drops to
  `MATERIAL_TINT` (`Theme::over_material`). It closes on `windowDidResignKey:`, so the
  panel is **autoreleased, not released**, because that callback runs on the
  panel itself.
- `objc::rect` uses `objc_msgSend_stret` on x86_64: rects (32 bytes) come
  back through memory there, and the release is a universal binary.
- Reduce Motion and Reduce Transparency come from `NSWorkspace`; appearance
  from the app's effective appearance.
- `Vesper.app` (built by `scripts/package-macos.sh`) has `LSUIElement` (no
  Dock icon) and `NSMicrophoneUsageDescription`. Without that key, macOS
  kills the app the first time it opens the mic.
- **Local Network privacy gates every LAN datagram of `Vesper.app`**: without
  it the app binds its port but sends and receives nothing, with no error in
  the UI, while the same engine run from Terminal (`vesper run`) works on
  Terminal's grant. `NSLocalNetworkUsageDescription` is the prompt's text.
  The grant belongs to one build of the ad-hoc signed app, so after an update
  the Settings toggle can read on while the new build is still blocked:
  toggling it off and on applies it again.

## Linux (`tray::linux`)

- StatusNotifierItem plus `com.canonical.dbusmenu` over `libdbus-1`, loaded
  with `dlopen` (`audio::linux::dl`), consistent with the no-dependency
  rule. GTK/AppIndicator would drag in a toolkit.
- Messages go through one connection filter instead of registered object
  paths: everything is dispatched by (path, interface, member) in `handle`.
- With the popover available, `ItemIsMenu = false`: `Activate(x, y)` toggles
  it and the dbusmenu carries only the fallback. Without X11 (no `DISPLAY`,
  or libX11/cairo/pango missing) `ItemIsMenu = true` and the full native
  menu stays, so Wayland-only sessions without XWayland keep working.
- Popover (`popover::x11`, `popover::cairo`): an override-redirect ARGB
  window at the click point (SNI gives no icon geometry; hosts that send
  0,0 get the pointer position), with pointer and keyboard grabs, because
  override-redirect windows never get focus; a click outside the grab
  closes it. Drawing is double-buffered through an image surface. Blur is
  requested only on KDE (`_KDE_NET_WM_BLUR_BEHIND_REGION`); other
  compositors get the tint at 0.92 alpha, and no compositor the solid fill.
- The clipboard is served by a hidden owner window that outlives the
  popover, so a copied code stays pasteable after it closes.
- While open, the D-Bus dispatch timeout drops to the frame interval; the
  engine still ticks every 200 ms.
- Scale comes from `GDK_SCALE`, else `Xft.dpi`.
- Menu nodes are numbered by position in the flattened tree; the layout
  `revision` bumps and `LayoutUpdated` fires only when the rebuilt tree
  differs. Rebuilds happen on `AboutToShow`, after clicks, and every 2 s.
  Some hosts never call `AboutToShow`, so peers appearing must reach them.
- dbusmenu treats `_` as a mnemonic, so labels double it.
- `IconPixmap` is raw pixels the host can't recolor, so the ink is chosen
  here: dark only when the portal's `color-scheme` says prefer-light
  (`ReadOne`, falling back to the older `Read`) and the desktop isn't GNOME,
  whose top bar stays dark in light mode. Anything else, including no portal,
  gets white, since most panels are dark. `SettingChanged` updates it live.
  The portal call blocks for at most 500 ms at startup.
- Without a `StatusNotifierWatcher` (plain GNOME, headless) the engine keeps
  running and the item registers again when a watcher appears
  (`NameOwnerChanged` match).
- Verified with `busctl` against a real session bus (properties,
  `GetLayout`, click `Event`s, quit, `IconPixmap` without a portal, the
  no-X11 fallback); never shown by a real tray host yet.

## Autostart (`vesper::autostart`)

- Starts the sibling `vesper-tray` when it exists (no console window on
  Windows), else the current exe, with an explicit `tray` or `run` argument.
- Windows: an HKCU `Run` value, through `vesper::registry` (the one place
  declaring the advapi32 calls; the tray's theme lookup uses it too, and two
  `extern` declarations of one symbol with different types trip
  `clashing_extern_declarations`). macOS: a `dev.vesper` LaunchAgent; headless
  mode adds `KeepAlive` on failure. The file takes effect at next login, so
  nothing calls `launchctl`.
- Linux: tray mode writes an XDG autostart `.desktop`. Headless writes a
  systemd user unit and runs `enable --now`, because a headless box has no
  graphical session to autostart from. `disable` removes both, so switching
  modes never leaves two instances fighting over the port.
- On a box without a logged-in user, the systemd user manager only runs at
  boot with `loginctl enable-linger`; vesper doesn't set that (it needs root
  policy).

## Gaps

- The Linux popover window has never run on a real desktop, only through
  PNG snapshots of the painter. macOS and Windows ran from 0.3.0 on, but
  their glass only on whatever OS versions were tried.
- No accessibility roles or tooltips for truncated names; keyboard
  navigation and focus rings are drawn by the popover itself.
- macOS gets no `mouseExited:` (no tracking area), so hover clears on the
  next move or on close.
