# vesper

Cross-platform (Windows, macOS, Linux), full-duplex, low-latency LAN audio
bridge: bidirectional system audio and microphone over UDP (48 kHz, 20 ms
Opus frames), without third-party virtual audio drivers.

Each peer sends its **system audio** and **microphone**. The other peer
plays the system audio on its speakers and exposes the microphone as a
virtual input device that apps can select.

## Install

macOS (installs the `vesper` CLI and the `Vesper.driver` audio plug-in, then
restarts `coreaudiod`; asks for your password):

```
brew install --cask pmqueiroz/tap/vesper
```

Windows:

```
scoop bucket add pmqueiroz https://github.com/pmqueiroz/scoop-bucket
scoop install pmqueiroz/vesper
```

From source (any OS): `cargo install --path crates/vesper`; on macOS also
build and install the driver as described below.

## Usage

Run the same command on both machines, each pointing at the other:

```
vesper --peer <other-host>:47000 [--bind 47000] [--jitter 3] [--no-system] [--no-mic]
```

## Platform setup

| OS | System audio source | Virtual mic | Needs |
|---|---|---|---|
| Linux | `Vesper Speaker` sink (route apps to it) | `Vesper Microphone` source | PulseAudio or PipeWire (`pipewire-pulse`) |
| macOS | `Vesper Speaker` output device | `Vesper Microphone` input device | `Vesper.driver` installed |
| Windows | everything playing, except vesper itself (Windows 10 2004+) | not yet (driver interface only) | nothing |

macOS driver from source:

```
scripts/package-macos-driver.sh
sudo cp -R target/Vesper.driver /Library/Audio/Plug-Ins/HAL/ && sudo killall coreaudiod
```

Linux creates and removes its virtual nodes itself while vesper runs.

See [AGENTS.md](./AGENTS.md) and [.refs/](./.refs/architecture.md) for how
it is built.
