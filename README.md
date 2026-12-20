# vesper

A cross-platform (macOS, Windows, Linux), full-duplex, low-latency LAN audio
bridge. Two machines on the same network exchange **system audio** and
**microphone** in both directions over UDP. No third-party virtual audio
drivers (BlackHole, VB-Cable, …) are required.

Typical use: play music or a game on one machine and hear it on the other,
while each side's microphone shows up as an input on the other machine.

> **Status: early (0.1).** The protocol, codec, jitter buffer and bridge are
> tested end to end, but the OS audio backends have not yet been exercised on
> real hardware. Expect rough edges and please report what you find.

## Install

macOS installs the `vesper` CLI and the `Vesper.driver` audio plug-in, then
restarts `coreaudiod`. It asks for your password.

```sh
brew install --cask pmqueiroz/tap/vesper
```

Windows:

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

Run the same command on both machines, each pointing at the other:

```sh
# on machine A (192.168.1.10)
vesper --peer 192.168.1.20:47000

# on machine B (192.168.1.20)
vesper --peer 192.168.1.10:47000
```

| Option | Default | Meaning |
|---|---|---|
| `--peer <host:port>` | required | the other vesper instance |
| `--bind <port\|ip:port>` | `47000` | local UDP port or address |
| `--jitter <frames>` | `3` | playout buffer in 20 ms frames (1-32); raise it on Wi-Fi |
| `--no-system` | | don't send this machine's system audio |
| `--no-mic` | | don't send this machine's microphone |

Stop with `Ctrl-C`. UDP port 47000 must be allowed through the firewall on
both machines.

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
- The mic is your default recording device; received audio plays on your
  default output.
- **There is no virtual microphone on Windows yet.** The peer's mic stream is
  skipped until a driver exists (`crates/driver-windows` is the interface one
  will plug into).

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
- **Linux:** not guarded yet. Don't make Vesper Speaker your default output
  while vesper is running.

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
peer when it is the default recording device.

## Building

```sh
cargo build --release -p vesper           # the CLI, any OS
scripts/package-macos.sh                  # macOS: universal CLI + Vesper.driver tarball
scripts/package-macos-driver.sh           # macOS: Vesper.driver only
sudo cp -R target/Vesper.driver /Library/Audio/Plug-Ins/HAL/ && sudo killall coreaudiod
```

The workspace has no system dependencies on any OS; the only third-party
crate is the pure-Rust Opus codec.

| Crate | Role |
|---|---|
| `crates/protocol` | UDP packet framing and encode/decode |
| `crates/shm` | lock-free SPSC ring buffer over (shared) memory, plus the driver contract |
| `crates/audio` | `AudioBackend` trait and the macOS / Windows / Linux backends |
| `crates/driver-macos` | the `Vesper.driver` CoreAudio plug-in |
| `crates/driver-windows` | interface for a future Windows virtual-mic driver |
| `crates/vesper` | the CLI: codec, jitter buffer, UDP bridge |

Design notes, invariants and known gaps live in [`.refs/`](./.refs/architecture.md).

## Known limitations

- No virtual microphone on Windows yet.
- The macOS driver is ad-hoc signed, not notarized. The Homebrew cask clears
  the quarantine flag on install.
- macOS sandboxes plug-ins inside `coreaudiod`. If that sandbox blocks the
  driver's shared memory, the Vesper devices appear but stay silent.
- No encryption or authentication: use it on networks you trust.

## License

MIT
