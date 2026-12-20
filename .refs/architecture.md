# Architecture

Vesper is a symmetric, full-duplex LAN audio bridge: each peer captures system
audio and mic, encodes 48 kHz / 20 ms Opus frames, and streams them over UDP to
the other peer, which plays them out through native virtual devices. No
third-party virtual audio drivers (BlackHole, VB-Cable) are used or required.

Code is the truth. This file explains the *why* behind the shape it takes.

## Layout

Cargo workspace, one crate per concern under `crates/`:

- `protocol` — UDP packet framing and binary encode/decode. No I/O.
- `shm` — lock-free SPSC ring buffer over shared memory; the only IPC channel
  between a native virtual-device backend (e.g. the macOS driver) and the
  daemon. Must stay allocation-free on the hot path.
- `audio` — the `AudioBackend` trait plus per-OS implementations selected by
  `cfg(target_os)`.
- `driver-macos` — CoreAudio `AudioServerPlugIn`, built as a `cdylib`
  (`vesper_driver`) and packaged as `Vesper.driver`. Runs inside `coreaudiod`,
  so it depends only on `shm`, never on the daemon.
- `vesper` — the CLI binary: wires `audio` + Opus + `protocol` + UDP.

Dependency direction: `vesper → {protocol, audio}`, `audio → shm`,
`driver-macos → shm`. `protocol` and `shm` depend on nothing in the workspace.

## Wire format

- One UDP datagram = one `AudioPacket` = one Opus frame. The payload has no
  length field: it is the rest of the datagram, so packets must never be
  concatenated or sent over a stream transport without adding framing.
- All header integers are big-endian (network order).
- The `VS` magic + version byte lead every packet so stray datagrams on the
  port are dropped cheaply. Any header layout change must bump `VERSION`;
  peers on different versions reject each other's packets outright.
- `stream_id` stays a raw `u8` in `AudioPacket` so a newer peer's unknown
  streams still decode; callers map it with `AudioPacket::stream` and skip
  `UnknownStream`. `System` carries the sender's system audio, `Mic` its
  microphone.

## Known gaps

- `shm`, `audio`, `driver-macos` and `vesper` are empty scaffolds.
- `driver-windows` (future virtual-mic driver interface) is not in the
  workspace yet.
