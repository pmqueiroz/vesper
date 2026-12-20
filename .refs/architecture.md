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

## Known gaps

- Every crate is an empty scaffold; nothing is implemented yet.
- `driver-windows` (future virtual-mic driver interface) is not in the
  workspace yet.
