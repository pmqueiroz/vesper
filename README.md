<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/vesper-header-dark.png">
  <img alt="Vesper: full-duplex, low-latency LAN audio between your machines." src="assets/readme/vesper-header-light.png">
</picture>

# vesper

A cross-platform (macOS, Windows, Linux), full-duplex, low-latency LAN audio
bridge. Two machines on the same network exchange **system audio** and
**microphone** in both directions over UDP. No third-party virtual audio
drivers (BlackHole, VB-Cable, …) are required.

Typical use: play music or a game on one machine and hear it on the other,
while each side's microphone shows up as an input on the other machine.

## Install

macOS installs the Vesper menu-bar app, the `vesper` CLI and the
`Vesper.driver` audio plug-in, then restarts `coreaudiod`. It asks for your
password.

```sh
brew install --cask pmqueiroz/tap/vesper
```

Windows (installs `vesper` plus a "Vesper" Start menu shortcut for the tray):

```powershell
scoop bucket add pmqueiroz https://github.com/pmqueiroz/scoop-bucket
scoop install pmqueiroz/vesper
```

Linux, or building from source on any OS:

```sh
cargo install --git https://github.com/pmqueiroz/vesper vesper
```

Prebuilt archives for all three platforms are attached to every
[release](https://github.com/pmqueiroz/vesper/releases).

## Usage

### Tray app

Start **Vesper** (Applications on macOS, the Start menu on Windows, or
`vesper tray` / `vesper-tray` on Linux) on both machines. A tray / menu-bar
icon appears: an outlined star over a broken horizon until a peer connects,
then a solid star over an unbroken one. Click it to open the Vesper panel:

- **Status card**: while waiting, this machine's six-digit pairing code (with
  a copy button); once connected, the peer, its address, latency and live
  OUT/IN level meters.
- **Peer**: every vesper found on the network, with its code. Pick one once;
  the other side pairs back automatically, and the pairing survives restarts
  and IP changes. **Enter code…** pairs by typing the code shown on the other
  machine.
- **Send**: System audio and Microphone switches, and which input is sent as
  your mic.
- **Receive**: where the other machine's system audio plays, and where its
  mic goes (the Vesper Microphone by default or any output device, see
  Voicemeeter below).
- **Start at login** and **Quit**.

The panel works from the keyboard (arrows or Tab, Enter or Space, Esc to
close). Right-click the icon for a small menu with Open Vesper and Quit.

On Linux the icon uses the StatusNotifierItem protocol (KDE, XFCE, Cinnamon,
and GNOME with the AppIndicator extension). Without a tray host, vesper keeps
running and says so. The panel needs X11 (XWayland is fine); without it the
icon falls back to a plain menu with the same settings.

### Command line

The same engine runs without a tray, which suits servers and scripting:

```sh
vesper peers                 # who is on the network, with their pairing codes
vesper pair studio-pc        # by name, pairing code, id prefix or host address
vesper pair 482913           # the code shown in the other machine's panel
vesper devices               # device ids for output / input / mic_output
vesper set output alsa_output.usb-headset   # an empty value resets to default
vesper run                   # run in the foreground (also: plain `vesper`)
vesper autostart on --headless   # start the bare bridge at login (systemd on Linux)
```

Settings live in one file that both the tray and the CLI use, and a running
vesper picks up changes to it within a second (`vesper config` shows its
path; `VESPER_CONFIG` overrides it). Keys: `name`, `port`, `jitter`,
`send_system`, `send_mic`, `peer_id`, `peer_name`, `peer_addr`, `output`,
`input`, `mic_output`.

The original one-shot form still works and does not touch the settings file:

```sh
vesper --peer 192.168.1.20:47000 [--bind 47000] [--jitter 3] [--no-system] [--no-mic]
```

`--jitter` is the playout buffer in 20 ms frames (1-32); raise it on Wi-Fi.

### Troubleshooting

- **The machines don't find each other.** UDP port 47000 must be allowed
  through the firewall on both machines, and discovery uses LAN broadcast on
  that port, so both must be on the same subnet. Across a VPN or subnets,
  pair by address instead (`vesper pair 192.168.1.20`).
- **macOS: found from Terminal but not from the app.** The Vesper app needs
  **Local Network** access (System Settings, Privacy & Security, Local
  Network). If `vesper peers` in Terminal sees the other machine but the app
  doesn't, turn Vesper's switch there off and on again: after an update macOS
  can keep showing it on for the previous build.
- **No sound.** When the first packet of each stream arrives, vesper logs
  `receiving <stream> from <addr>` (run `vesper run` in a terminal to see
  it). If that line never appears, packets aren't getting through.

## How it works

```
        machine A                                        machine B
┌──────────────────────────┐                     ┌──────────────────────────┐
│ apps ──▶ system capture ─┼── Opus/UDP "system" ─▶ jitter ─▶ speakers      │
│ mic  ──▶ mic capture ────┼── Opus/UDP "mic" ────▶ jitter ─▶ virtual mic ──▶ apps
│                          │                     │                          │
│ speakers ◀─ jitter ◀─────┼── "system" ─────────┼── system capture ◀── apps│
│ apps ◀─ virtual mic ◀────┼── "mic" ────────────┼── mic capture ◀──── mic  │
└──────────────────────────┘                     └──────────────────────────┘
```

Each peer runs four independent streams:

1. **Capture system audio** (what local apps play) and send it as the
   `system` stream.
2. **Capture the physical microphone** and send it as the `mic` stream.
3. **Play the peer's `system` stream** on the local speakers.
4. **Play the peer's `mic` stream into a virtual microphone** that local apps
   (Discord, Zoom, OBS, …) can select as an input.

### The pipeline

- **Format.** All audio inside vesper is 48 kHz stereo 32-bit float, cut into
  20 ms frames (960 samples per channel). Each OS backend converts at its
  boundary; nothing else resamples.
- **Codec.** Every frame is Opus-encoded. System audio uses the music profile
  at 128 kb/s, the mic uses the voice profile at 64 kb/s. Both carry in-band
  FEC, so a single lost packet can be rebuilt from the next one. The codec is
  a pure-Rust Opus implementation, so no C library or toolchain is needed.
- **Transport.** One UDP datagram carries one frame: a 16-byte header
  (`VS` magic, protocol version, sequence number, sample timestamp, stream
  id) followed by the Opus payload. Both peers send and receive on the same
  port, which is why the command is symmetric. Datagrams from anyone but the
  configured peer are ignored.
- **Jitter buffer.** Packets are reordered by sequence number and played out
  `--jitter` frames behind real time (60 ms by default). A missing packet is
  concealed by the decoder (packet-loss concealment) instead of producing a
  click. If the backlog grows because the sender's clock runs fast, the
  oldest frames are dropped to keep latency bounded. If the peer restarts,
  the buffer resynchronizes on its own.
- **Clocking.** Nothing in vesper runs its own audio timer. Capture blocks
  until the device has a full frame, and playback blocks until the device can
  take one, so the sound cards' clocks pace everything. Each stream runs on
  its own thread.

### Per-platform backends

**macOS**: `Vesper.driver` is a CoreAudio `AudioServerPlugIn` (the same
mechanism BlackHole uses, written in Rust) that adds two devices:

- **Vesper Speaker**, an output device. Send an app's audio (or the whole
  system) here and vesper streams it to the peer.
- **Vesper Microphone**, an input device. It carries the peer's mic.

The driver runs inside `coreaudiod` and exchanges audio with the `vesper`
process through lock-free ring buffers in shared memory. The physical mic
and speakers are reached through AudioQueue.

**Windows**: uses WASAPI directly.

- System audio is captured with *process loopback*: everything playing on the
  machine **except vesper itself**, so the peer's audio is never sent back.
  This needs Windows 10 2004 or newer; older versions fall back to plain
  loopback with a warning that echo will occur.
- The mic and the output are your defaults unless you pick devices.
- **There is no virtual microphone driver on Windows yet.** Point "Peer mic
  plays on" at a virtual cable such as a Voicemeeter input instead;
  otherwise the peer's mic stream is skipped (`crates/driver-windows` is the
  interface a future driver will plug into).

**Linux**: talks to PulseAudio, or PipeWire via `pipewire-pulse`. While
vesper runs it creates:

- **Vesper Speaker**, a virtual sink. Route apps to it to stream them.
- **Vesper Microphone**, a virtual source carrying the peer's mic.

They are removed on exit, and leftovers from a crash are cleaned up on the
next start. `libpulse` is loaded at runtime, so there are no build-time
dependencies.

## Routing tips and feedback loops

Any setup where received audio can be captured again creates an echo between
the two machines. vesper guards against the common cases:

- **macOS:** if Vesper Speaker is your default output, received audio plays
  on the *system alert* device instead (the driver can never be that
  device). vesper refuses to send the mic if Vesper Microphone is your
  default input.
- **Windows:** process loopback excludes vesper's own playback.
- **Linux:** received audio and the mic always use the physical devices that
  were default *before* vesper created its own (or the ones you picked).
  Vesper devices, monitors and PipeWire's dummy output are refused. A machine
  with no real output or input simply skips that stream.

Note that sending all of your Mac's audio to the peer means setting Vesper
Speaker as the default output, and then that Mac plays nothing locally.

### Voicemeeter (Windows)

vesper works alongside Voicemeeter, with two routing rules:

- **Set Voicemeeter's A1 output to WDM or KS, not MME.** With MME,
  Voicemeeter's own output mix (which includes the peer's audio) is captured
  as an ordinary app and echoes back to the peer.
- **Don't route the strip that receives vesper's playback to the bus vesper
  records as its mic.** For example, if "Voicemeeter Out B1" is your default
  recording device, keep B1 off on the Voicemeeter Input strip. Otherwise the
  peer hears its own audio inside your mic.

Your processed Voicemeeter mic (for example B1) is what vesper sends to the
peer when it is the default recording device (or pick it under Microphone,
"from").

To use the **peer's mic in Windows apps**, set "Peer mic plays on" to a
Voicemeeter input (for example "Voicemeeter AUX Input"), route that strip to
a bus such as B2, and select "Voicemeeter Out B2" as the microphone in your
app.

## Building

```sh
cargo build --release -p vesper           # the CLI and the tray app, any OS
scripts/package-macos.sh                  # macOS: universal CLI + Vesper.app + Vesper.driver tarball
scripts/package-macos-driver.sh           # macOS: Vesper.driver only
sudo cp -R target/Vesper.driver /Library/Audio/Plug-Ins/HAL/ && sudo killall coreaudiod
```

The workspace has no build-time system dependencies on any OS; the only
third-party crate is the pure-Rust Opus codec. On Linux, `libpulse`,
`libdbus-1` and (for the panel) libX11, cairo and pango are loaded at
runtime when present.

| Crate | Role |
|---|---|
| `crates/protocol` | UDP packet framing and encode/decode |
| `crates/shm` | lock-free SPSC ring buffer over (shared) memory, plus the driver contract |
| `crates/audio` | `AudioBackend` trait and the macOS / Windows / Linux backends |
| `crates/driver-macos` | the `Vesper.driver` CoreAudio plug-in |
| `crates/driver-windows` | interface for a future Windows virtual-mic driver |
| `crates/vesper` | the CLI and tray app: engine, discovery and pairing, codec, jitter buffer, UDP bridge, tray panel |

Design notes, invariants and known gaps live in [`.refs/`](./.refs/architecture.md).

## Known limitations

- No virtual microphone driver on Windows yet (route to a virtual cable).
- IPv4 only, and discovery uses LAN broadcast. Over a VPN or across subnets,
  pair by address (`vesper pair 10.0.0.5`).
- An unpaired instance accepts the first peer that pairs with it.
- The macOS app and driver are ad-hoc signed, not notarized. The Homebrew
  cask clears the quarantine flag on install.
- No encryption or authentication: use it on networks you trust.

## License

MIT
