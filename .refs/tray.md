# Tray and autostart

The tray is a thin UI over the engine (see
[architecture.md](./architecture.md#engine-vesperengine)): it builds a menu,
maps clicks to settings changes, and drives `Engine::poll` from a UI timer.

## Shared model (`vesper::tray`)

- `Tray::menu` rebuilds the whole menu from live state on every open (peers,
  devices, toggles) and records one `Action` per clickable item; item ids are
  indexes into that list, so **an id is only valid against the menu that
  produced it**. Each platform rebuilds before showing and dispatches the id
  the OS returns.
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
- Quit exits the process after stopping the engine: `[NSApp run]` never
  returns normally.
- `Vesper.app` (built by `scripts/package-macos.sh`) has `LSUIElement` (no
  Dock icon) and `NSMicrophoneUsageDescription`. Without that key, macOS
  kills the app the first time it opens the mic.

## Linux (`tray::linux`)

- StatusNotifierItem plus `com.canonical.dbusmenu` over `libdbus-1`, loaded
  with `dlopen` (`audio::linux::dl`), consistent with the no-dependency
  rule. GTK/AppIndicator would drag in a toolkit.
- Messages go through one connection filter instead of registered object
  paths: everything is dispatched by (path, interface, member) in `handle`.
- `ItemIsMenu = true`: hosts open the menu on any click.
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
  `GetLayout`, click `Event`s, quit, `IconPixmap` without a portal); never
  shown by a real tray host yet.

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
