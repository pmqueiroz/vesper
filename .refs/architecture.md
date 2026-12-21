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
- `driver-windows` — driver-side interface (`staticlib` + C ABI) for a
  future Windows virtual mic driver. Depends only on `shm`.
- `vesper` — the engine (bridge, discovery, settings) plus two binaries over
  the same `app::main`: `vesper` (CLI) and `vesper-tray` (defaults to the
  tray; GUI subsystem on Windows so no console window). See
  [tray.md](./tray.md) for the tray and autostart.

Dependency direction: `vesper → {protocol, audio}`, `audio → shm`,
`driver-macos → shm`, `driver-windows → shm`. `protocol` and `shm` depend on nothing in the workspace.

## Wire format

- One UDP datagram = one `AudioPacket` = one Opus frame. The payload has no
  length field: it is the rest of the datagram, so packets must never be
  concatenated or sent over a stream transport without adding framing.
- All header integers are big-endian (network order).
- The `VS` magic + version byte lead every packet so stray datagrams on the
  port are dropped cheaply. Any header layout change must bump `VERSION`;
  peers on different versions reject each other's packets outright.
- `Packet<'a>` is the borrowed form the hot path uses (`parse` /
  `encode_into` with a reused buffer, no allocation); `AudioPacket` is the
  owned convenience form and delegates to it.
- `stream_id` stays a raw `u8` in `AudioPacket` so a newer peer's unknown
  streams still decode; callers map it with `AudioPacket::stream` and skip
  `UnknownStream`. `System` carries the sender's system audio, `Mic` its
  microphone.
- `Announce` (`VA` magic, same `VERSION`) shares the audio port: id, the id
  it is paired with (0 = none), its listening port and a name (≤ 64 bytes,
  cut on a char boundary). The listening port is carried explicitly because
  a probe's source port is ephemeral.
- `Ping` (`VP` magic, same `VERSION`) is a fixed 12-byte request/reply
  carrying a token the sender reads back (its nanoseconds since the bridge
  started). Adding a magic needs no `VERSION` bump: existing layouts are
  unchanged and older peers drop it as `BadMagic`, so latency just shows as
  unknown against them.

## Shared-memory ring (`shm::ring`)

- Region layout: one 64-byte line of metadata (magic, version, capacity),
  then the write and read indices on separate cache lines (no false sharing
  between producer and consumer), then `capacity` interleaved `f32` samples.
  `HEADER_LEN` is pinned to 192 by a test because the macOS driver and the
  daemon are separate binaries that must agree on it.
- Indices are monotonic `u64` sample counts masked by `capacity - 1`, so
  capacity must be a power of two and full/empty never alias.
- `init` stores the magic last with `Release`; `attach` loads it with
  `Acquire`. A region whose magic is unset reads as `BadMagic`, never as a
  half-initialized ring.
- `push` writes what fits and drops the rest (newest samples lose); `pop`
  returns what is available. Neither blocks, allocates, or locks, so both are
  safe on a real-time audio thread.
- `Consumer::discard_excess` is the latency bound: the consumer drops the
  oldest samples when the two sides' clocks drift and the backlog grows.
- **Safety contract of `Producer::attach` / `Consumer::attach`:** the region
  must stay mapped for the handle's lifetime, and there must be at most one
  producer and one consumer per region across all processes. Nothing enforces
  the single-role rule; breaking it is a data race.
- `shm::local` builds the same ring over an aligned heap allocation for
  in-process real-time handoff (e.g. an OS audio callback ↔ a blocking
  stream). Producer and consumer hold `'static` borrows of the region, so
  **the returned `Arc<LocalRegion>` must outlive both handles**; keep it in
  the struct that owns them.
- `clippy::missing_safety_doc` is allowed workspace-wide because the
  no-comments rule moves those contracts here.

## Shared-memory mapping (`shm::mapping`)

- `SharedRegion::open_or_create` is the only entry point: whichever process
  wins the exclusive create owns `init` (`open_ring` does this); everyone else
  attaches. Names are portable `[A-Za-z0-9._-]{1,30}` and get the platform
  prefix (`/` POSIX, `Local\` Windows); 30 keeps macOS under its 31-char
  `PSHMNAMLEN`.
- POSIX FFI is hand-declared to stay dependency-free. **macOS declares
  `shm_open` variadic and Linux does not**; on arm64 macOS a non-variadic
  declaration passes `mode` in the wrong place. `O_CREAT`/`O_EXCL` values and
  the `st_size` offset inside `struct stat` (48 Linux, 96 macOS) also differ
  per OS; `fstat` reads into an oversized byte buffer instead of a declared
  struct.
- **An existing region smaller than requested is rejected**, because mapping
  past a POSIX shm object's end turns the first access into `SIGBUS`. This
  also catches a creator that has not reached `ftruncate` yet; callers retry.
- Created regions are made `0666` so a daemon running as the user and the
  macOS driver running as `_coreaudiod` can both open them regardless of
  umask. Linux uses `fchmod`. **macOS shm objects reject `fchmod` with
  `EINVAL`**, so there the creating `shm_open` runs with `umask(0)` and the
  previous mask is restored right after. `umask` is process-wide, so a
  file created by another thread in that window also skips the mask.
- Windows mappings are pagefile-backed and vanish with the last handle, so
  `unlink` only validates the name there. POSIX regions persist until
  `unlink`, which is what lets the macOS driver outlive daemon restarts.

## Audio backends (`audio`)

- Four endpoints per peer: capture `Source::System` (what local apps play)
  and `Source::Mic` (physical mic) are sent out; received system audio plays
  on `Sink::Speaker` (physical output) and the received mic plays into
  `Sink::VirtualMic`, which local apps select as an input device.
- Fixed format everywhere: 48 kHz, interleaved stereo `f32`, 20 ms frames
  (`FRAME_LEN` samples). Backends convert at the OS boundary; nothing above
  `audio` resamples.
- **Timing contract:** `read_frame` blocks until a full frame is captured and
  `write_frame` blocks until the device can take one. The device clocks pace
  the send and playout loops, so the daemon never runs its own audio timer
  and cannot drift against the hardware.
- Any `open_*` error (e.g. no driver installed for a virtual endpoint) makes
  the bridge skip that one stream with a log line instead of failing.
- `memory::MemoryBackend` is the test double: capture is fed through
  channels, playback is paced at the frame rate like real hardware.
- Device choice is state on the backend (`select(Selection)`), applied on
  the next `open_*`, so the trait's open signatures stay device-agnostic.
  Ids are each OS's stable handle: Pulse sink/source names, WASAPI endpoint
  id strings, CoreAudio device UIDs. `None` means the OS default.
- `mic_output` set means `Sink::VirtualMic` plays on that *output device*
  instead of the virtual mic. This is how Windows gets a usable peer mic
  today, through a virtual cable such as a Voicemeeter input.
- `list_devices` is a free function, not a backend method, because building
  a backend has side effects: on Linux it loads the virtual-device modules
  and unloads any it finds, which would break an already running instance.
  Listings leave out vesper's own devices.

## Codec (`vesper::codec`)

- Opus comes from `rusty-opus`, a pure-Rust implementation: no C toolchain,
  CMake or system `libopus` on any OS, which is what keeps the build
  dependency-free and cross-compilable. It interoperates with `libopus`.
- Per-stream tuning lives in `Encoder::new`: system audio is `Audio` at
  128 kb/s (music fidelity), mic is `Voip` at 64 kb/s. Both enable in-band
  FEC so a single loss can be recovered by the next packet.
- `Decoder::decode(None, …)` is packet-loss concealment. A packet that fails
  to decode is concealed too, so a corrupt datagram never stalls playout.
- `vesper` is a library plus a thin `main.rs` so modules are testable from
  `tests/` and not flagged as dead code before the binary wires them up.

## Jitter buffer (`vesper::jitter`)

- Fixed slot array indexed by `seq % capacity`, each slot a `MAX_PACKET`
  byte array: `push`/`pop` never allocate. Sequence comparisons are wrapping
  (`ahead`), so `u32` rollover is a non-event.
- `pop` is driven by the playback device clock (one call per `write_frame`),
  not by arrivals. Outcomes: `Frame` (decode it), `Lost` (run PLC), `Idle`
  (not primed: play silence without touching the decoder).
- Priming waits for `target` packets, which is the added latency
  (`target × 20 ms`). Late packets (behind the playout point) are dropped.
- Two self-healing rules: a backlog of `2 × target` or more skips the oldest
  frames, which bounds latency when the sender's clock runs fast; a jump of
  `capacity` or more, or `capacity` consecutive misses, resets to unprimed so
  a restarted peer is picked up cleanly instead of being treated as loss.

## CLI (`vesper::cli`, `vesper::app`)

- Hand-rolled over `std::env::args`: a few subcommands don't justify an
  argument-parsing dependency. `USAGE` is the single source of help text;
  keep it in step with `parse`.
- A bare invocation or leading flags mean `run`, so the original
  `vesper --peer … --bind …` form still works. **Any run flag makes the run
  non-persistent:** overrides apply in memory and the settings file is never
  written, so a one-off test can't clobber the paired setup.
- IPv4 only: the engine binds `0.0.0.0:<port>` and `resolve` picks an IPv4
  address, because discovery is broadcast. `--bind` takes a port; an
  `ip:port` is accepted but only its port is used.
- `--jitter` is capped at 32 frames (640 ms); beyond that the bridge stops
  being low-latency and the jitter capacity would grow unbounded.
- `peers`/`pair` don't bind the service port (a running instance owns it):
  they send a probe from an ephemeral port and collect the unicast replies
  (see Discovery). `pair <host>` with no responder stores just `peer_addr`;
  the engine adopts the id when that host first announces.

## Settings (`vesper::settings`)

- One `key = value` file per user (`settings::path`; `VESPER_CONFIG`
  overrides it). It is the only channel between the CLI, the tray and a
  running engine. Unknown keys and bad values are skipped with a warning, so
  a hand edit can't stop vesper from starting.
- `id` is random on first load and never user-settable: peers recognize each
  other by id, so a renamed machine or new IP stays paired.
- Saves go to a temp file and are renamed into place, so a reloading engine
  never reads a half-written file.

## Discovery and pairing (`vesper::discovery`, `vesper::engine`)

- Every engine announces once per second on the bound socket to
  `255.255.255.255:<own port>`, and also unicast to the current peer
  address, which reaches peers across subnets or VPNs where broadcast doesn't.
  Discovery therefore assumes both sides use the same port.
- A probe is an announce with port 0; engines answer it unicast to its source.
  That lets the CLI query a LAN while another process holds the port.
- Announces arrive on the bridge's `recv` thread (`OnAnnounce`); the engine
  only queues them and applies changes in `poll` on its owning thread, so all
  settings writes happen in one place.
- Pairing is one-sided by design: an unpaired engine adopts any peer that
  announces it is paired with *its* id, so picking a peer on one machine pairs
  both. A paired engine follows its peer's address and name from announces
  and persists them, which survives DHCP changes.
- Peers not heard for `EXPIRY` (5 s) drop out of the list; "online" in the
  status is exactly "the paired id is in that list".
- **Pairing codes** (`vesper::code`) are the id modulo 10⁶, shown as six
  digits (`482 913`) because people type them. They are neither unique nor
  secret: a code only resolves against peers discovery can currently see
  (`Engine::pair_code`, `vesper pair <code>`), and pairing by code is exactly
  picking that peer. Two machines on one LAN sharing a code is a one-in-a-
  million collision; `pair` then reports several matches.

## Engine (`vesper::engine`)

- Owns socket, backend, bridge and announcer; `poll` (every 200 ms from the
  CLI loop or a tray timer) drains discovery events and reloads the settings
  file when its mtime changes.
- **The socket is bound before the backend is built** (`start` takes a
  factory). A second instance fails on the port before the Linux backend
  would unload the first instance's virtual devices.
- `apply` restarts the bridge only when streams, jitter or devices change;
  peer changes just update the shared `Peer`. Changing `port` is refused
  while running.
- The backend is not `Send` (Pulse context, COM objects), so the engine
  lives on one thread and the tray drives it from its UI thread.

## Bridge (`vesper::bridge`)

- Thread per endpoint, not an event loop: one sender per enabled capture
  (`read_frame` → encode → `send_to`), one `recv` thread demuxing by
  `stream_id` into a per-stream jitter buffer, one playout thread per sink
  (`pop` → decode/PLC/silence → `write_frame`). Each thread blocks on exactly
  one thing, so device clocks (see the timing contract above) set the pace.
- One `UdpSocket` is cloned across threads; the send and receive paths share
  the bound port, which is what makes both peers' commands symmetric.
- `seq` and `timestamp` are per stream; `timestamp` counts samples per
  channel at 48 kHz.
- The peer address is a shared `Peer` slot the engine can change at any time;
  senders skip frames while it is empty. Audio from any IP other than the
  current peer is dropped, and announces from anyone are passed to the
  engine. The source port is not checked, so a peer bound to a different
  port than advertised still works.
- **Socket errors from ICMP unreachable are transient** (`is_transient`):
  Windows reports `WSAECONNRESET` on `recv_from` of an *unconnected* UDP
  socket when the peer isn't up yet. Treating it as fatal kills the receive
  thread before the other side starts.
- A sink the backend cannot open (`Unsupported`) has no jitter buffer, so its
  stream is silently discarded on receipt.
- `RECV_TIMEOUT` bounds how long `stop` waits for the receive thread. Capture
  threads only notice `stop` after their next frame (≤ 20 ms on real
  devices).
- **`stop` waits at most `STOP_GRACE` (2 s)**, then names and abandons any
  thread still running. A device that stops delivering (e.g. a stalled
  AudioQueue) would otherwise block `read_frame`/`write_frame` forever and
  hang Ctrl-C, which happened on macOS. Abandoned threads die with the
  process when `main` returns.
- `Metrics` (one per bridge, so a restart resets it) carries what the
  popover shows: each sender and playout thread stores its frame's peak per
  stream, and the UI takes the loudest of each direction. The `recv` thread
  pings the peer once a second and keeps an exponentially smoothed RTT;
  latency is RTT/2 and reads as unknown after 5 s without a pong. Pings are
  answered for anyone (same-size reply, nothing to amplify), but pongs only
  count from the peer's IP.
- Thread errors print when they happen, not at join, so a dead stream is
  visible while the bridge keeps running. The first datagram of each stream
  prints `receiving <stream> from <addr>`: the quickest check that the
  network path and firewall are open.

## Linux backend (`audio::linux`)

- **Feedback guard:** `VirtualDevices::create` records the server's default
  sink and source *before* loading the modules, and `Speaker`/`Mic` open
  the selected device or those defaults by name, never `None`; a selected
  device passes the same refusal check (`physical`). PipeWire promotes a fresh null sink to
  default whenever nothing better exists, and received system audio played
  there is captured from its monitor and echoed back (seen live: the peer
  heard every sound twice). Refused as "physical": our own devices, any
  `.monitor` source (a monitor is never a mic), and `auto_null`, PipeWire's
  dummy sink, which disappears once our sinks exist; a stream aimed at a
  missing sink silently falls back to the default, i.e. the loop. With
  nothing physical left, that stream is skipped with an error.

- Talks to PulseAudio, or PipeWire through `pipewire-pulse`, which every
  mainstream desktop ships. One API covers both servers; no kernel module.
- **`libpulse-simple.so.0` is `dlopen`ed, not linked** (`linux::dl`). The
  build needs no `-dev` package or `pkg-config`, the binary starts on
  machines without Pulse and reports a clean error, and the crate stays
  dependency-free. `dlopen`/`dlsym` come from glibc's libc, which `std`
  already links. Symbols are resolved once into a `'static` `SimpleApi`.
- Buffer attributes: `fragsize` = one frame so `pa_simple_read` returns per
  20 ms; `tlength` = two frames so `pa_simple_write` blocks once 40 ms is
  queued. That blocking is the playback side of the timing contract.
- Virtual nodes (`linux::modules`) are server modules loaded through
  `libpulse.so.0`'s context API, not by shelling out to `pactl` (often not
  installed alongside PipeWire):
  - `vesper_speaker`, a null sink apps play into. Its `.monitor` is the
    `Source::System` capture.
  - `vesper_mic_feed`, a null sink the received mic plays into, remapped by
    `module-remap-source` into `vesper_mic`. **Apps hide `.monitor` sources
    from input pickers**; the remap is what makes the mic selectable.
- Modules outlive the client that loaded them. `VirtualDevices` unloads its
  own on drop, and on startup first unloads any module whose
  `sink_name`/`source_name` is one of ours, which clears leftovers from a
  crashed run without touching anything else.
- `ModuleInfo` declares only the leading fields of `pa_module_info`; it is
  only read through a pointer, never constructed, so the prefix is enough.
- `PA_CONTEXT_NOAUTOSPAWN`: vesper must never start a PulseAudio daemon on a
  PipeWire system.
- `PA_SAMPLE_FLOAT32NE` is picked per endianness; the `#[repr(C)]` FFI
  structs have their C sizes pinned by tests.

## Windows backend (`audio::windows`)

- WASAPI through hand-declared COM vtables (`windows::com`) instead of the
  `windows` crate: only the handful of methods vesper calls are typed;
  unused vtable slots are `usize` placeholders. **Slot order is the ABI.**
  Never remove or reorder a placeholder.
- Shared mode with `AUTOCONVERTPCM | SRC_DEFAULT_QUALITY`: the stream is
  always 48 kHz stereo `f32` and Windows resamples to the device mix
  format, so the backend never has to handle the device's native rate.
- COM runs in the MTA. Every backend entry point calls `com::initialize`,
  because the engine may list devices or reopen streams from a different
  thread than the one that built it. Worker threads that use the streams
  join the process MTA implicitly. `RPC_E_CHANGED_MODE` (an STA host) is
  tolerated.
- Polling, not event callbacks: render waits until a whole frame fits in
  the 40 ms buffer, which gives the blocking `write_frame`. Capture drains
  packets into a staging `Vec` and hands out whole frames.
- **System audio is process loopback excluding vesper's own process tree**
  (`windows::activate`, Windows 10 2004+). Plain endpoint loopback would
  record the peer's audio that vesper plays on the same output and send it
  straight back, an endless echo between peers. On older Windows it falls
  back to endpoint loopback with a warning.
- Process-loopback activation is asynchronous and needs a COM completion
  handler; `Handler` is a hand-built COM object that **must answer
  `IAgileObject` in `QueryInterface`**, or activation fails. It is
  refcounted and frees itself on the last `Release`.
- `mmdevapi` is linked as `raw-dylib` because MinGW does not reliably ship an
  import library for `ActivateAudioInterfaceAsync`.
- Loopback delivers no packets while nothing plays, so loopback capture
  synthesizes silent frames after 40 ms of nothing. This keeps the sender
  and the peer's jitter buffer ticking instead of stalling.
- `WaveFormatEx` is `packed(2)` to match the 18-byte C `WAVEFORMATEX`,
  which a test pins.

## Driver rings (`shm::devices`, `audio::ring`)

- `shm::devices` is the single contract between the daemon and native
  drivers: ring names, capacity and the macOS device UIDs. Drivers and daemon must be built from the
  same contract; there is no negotiation beyond the ring header's version.
- **The driver owns its rings.** The daemon only attaches
  (`attach_driver_ring`); if its open *created* the ring, no driver is
  installed, so it unlinks what it created and reports `NotFound` instead of
  streaming into a ring nobody reads.
- `RingCapture` (driver → daemon) keeps at most three frames of backlog
  (`discard_excess`), which bounds latency when the driver's clock runs
  ahead. When the producer goes quiet (macOS stops IO when no app plays), it
  emits paced silence after 40 ms, like Windows loopback.
- `RingPlayback` (daemon → driver) is paced by the wall clock and never
  blocks on ring space: a missing or stalled driver must not stall the
  daemon. Bounding latency on that side is the driver's job (its consumer
  calls `discard_excess`).

## macOS backend (`audio::macos`)

- System audio and the virtual mic are the driver's rings: `Source::System`
  consumes `SPEAKER_RING`, `Sink::VirtualMic` produces into `MIC_RING`.
  Both need `Vesper.driver` installed.
- The physical mic and speaker use AudioQueue: a callback API with no
  dependency beyond system frameworks. Each queue is bridged to the blocking
  stream API with a `shm::local` ring; the callback side never blocks or
  allocates. Three 10 ms queue buffers; playback blocks once two frames are
  queued in the ring, which bounds output latency.
- The queue's `user_data` points into a `Box` held by the stream, and the
  queue field is declared first, so it is disposed (synchronously) before
  the ring end it calls into is freed. **Keep that field order.**
- **Loop guards:** received system audio plays on the default output unless
  that is Vesper Speaker, in which case it uses the default *system* output.
  The driver refuses to be the system output, so this can never be Vesper.
  Mic capture refuses to run when the default input is Vesper Microphone,
  since there is no equivalent fallback.

## Windows virtual mic interface (`driver-windows`)

- No Windows virtual mic driver exists yet; this crate is the seam one plugs
  into. `MicFeed` is the driver side of `shm::devices::MIC_RING`: it creates
  the ring (the driver owns it, see above), reads interleaved stereo and
  zero-pads underruns. It also drops backlog beyond three frames, the
  driver-side latency bound `RingPlayback` relies on.
- Exposed as a C ABI (`vesper_mic_open` / `_read` / `_close`) in a
  `staticlib`, since Windows audio drivers are typically C/C++ (SysVAD-style).
  It needs `std` and named shared memory, so it fits a user-mode component
  (UMDF/APO-side helper), not a kernel-mode miniport.
- Ring names use the `Local\` namespace. A driver host in another session
  (e.g. session 0) needs `Global\`, which needs `SeCreateGlobalPrivilege`;
  decide that when the real driver exists.

## macOS driver (`driver-macos`)

- Two devices rather than one duplex device: `Vesper Speaker` (output only)
  and `Vesper Microphone` (input only), so each shows up once in the
  matching picker. Object IDs are fixed constants in `objects`; there is no
  dynamic object creation.
- **Platform-neutral core, thin macOS shell.** `objects` (property tree and
  value encoding) has no CoreAudio/CoreFoundation dependency and is
  unit-tested on any OS. Only the C vtable and CF glue are
  `cfg(target_os = "macos")`. Strings are the one value needing CF, so
  `Value::write` takes a `make_string` callback that the shell backs with
  `CFStringCreateWithCString`.
- Fixed format, 48 kHz stereo packed float, matching `audio`: the HAL
  converts for clients, so no sample-rate property is settable.
- `CanBeDefaultSystemDevice` is 0 so alert sounds never route to a peer.
- List-valued properties write as many items as fit in the caller's buffer
  (the HAL probes with short buffers); scalar ones fail with `!siz`.
- The crate is `cdylib` (the bundle binary) plus `rlib` so its tests link.
- `plugin` is the CFPlugIn shell: `VesperDriverFactory` returns a static
  driver ref (pointer to a pointer to `VTABLE`) only for the
  `AudioServerPlugIn` type UUID. **`DriverVtbl` field order is the
  `AudioServerPlugInDriverInterface` ABI**; the leading `reserved` slot is
  part of it. `QueryInterface` receives the IID as 16 bytes by value
  (`REFIID` is `CFUUIDBytes` on macOS), not by pointer.
- The driver is a process-lifetime singleton, so `AddRef`/`Release` only
  count; nothing is ever freed.
- String properties are returned as new `CFString`s (+1); the HAL owns and
  releases them.
- Nothing is settable and devices cannot be created or destroyed by clients;
  every such call returns `unop`.
- `io` is also platform-neutral: only `host::now`/`ticks_per_second` switch
  between `mach_absolute_time` and an `Instant` stand-in, so the clock and
  the ring transfer are tested off macOS.
- Timing is the HAL's standard "zero timestamp" model: each device has its own
  `Clock` anchored at the first `StartIO`. It reports one timestamp per
  `ZERO_TIMESTAMP_PERIOD` frames of host time, and the HAL interpolates
  between them. **`ZERO_TIMESTAMP_PERIOD` must match the `ring` property**,
  which reports the same constant. The seed is always 1 because the clock
  never jumps.
- **Selector constants live in `objects::selector` and must never share a
  name with a value constant.** `property` glob-imports `selector::*`, which
  shadows module items: when the selector was also called
  `ZERO_TIMESTAMP_PERIOD`, the device reported the period as `'ring'`
  (~1.9 billion frames), and coreaudiod segfaulted in `HALS_IOEngine2::_StartIO`
  whenever a client started IO on Vesper Speaker (the device picker spun,
  apps stalled). A test now pins the reported period to 16384.
- **IO operation IDs are the HAL's codes**: write mix is `'rite'` and read
  input is `'read'` (pinned by a test). With a wrong code `WillDoIOOperation`
  declines the only operation that carries audio, so playback runs and
  Vesper Speaker silently delivers nothing.
- On macOS 26 the plug-in runs in a separate driver service process as
  `_coreaudiod`; its sandbox allows the POSIX `shm_open` rings (verified on
  a GitHub runner: a tone played into Vesper Speaker reached the daemon).
- The speaker device is the producer of `SPEAKER_RING` (`WriteMix`); the mic
  device is the consumer of `MIC_RING` (`ReadInput`), dropping backlog beyond
  three frames and zero-filling underruns. Each ring end is touched only by
  its device's IO thread, which is why `Rings` can hand out `&mut` through
  `UnsafeCell`.
- Packaging: `scripts/package-macos-driver.sh` (macOS only) builds both
  Apple targets, `lipo`s them into `Vesper.driver/Contents/MacOS/Vesper`,
  stamps the workspace version into `bundle/Info.plist` and signs ad hoc
  unless `VESPER_SIGNING_IDENTITY` is set. Install by copying into
  `/Library/Audio/Plug-Ins/HAL/` and restarting `coreaudiod`.
- **`Info.plist`, the exported `VesperDriverFactory` symbol and the type UUID
  bytes must agree**, or coreaudiod silently skips the bundle. `bundle`
  holds all three and its tests pin the plist to them.
- **If the rings cannot be opened at `Initialize` (e.g. a sandbox denial),
  the devices still appear** and stream silence, instead of failing
  coreaudiod's plug-in load.

## Binary lifecycle (`vesper::app`)

- `audio::platform_backend` is the one `cfg` switch choosing the OS backend;
  in `vesper` only `signal`, `settings` paths, `autostart` and `tray` are
  platform-specific.
- Order matters: socket, then backend (Linux loads modules, Windows
  initializes COM), then announcer and bridge. **`Engine::stop` stops the
  bridge before the backend drops**, so streams close before Linux unloads
  the modules they are connected to.
- `signal` sets a flag from SIGINT/SIGTERM (`signal(2)`) or the Windows
  console control handler; `main` polls it every 100 ms. The handlers only
  touch an atomic, which is all that is async-signal-safe; a second signal
  calls `_exit`/`ExitProcess` directly (also safe) to force a stuck exit.

## Known gaps

- Windows has no virtual mic driver; without `mic_output`,
  `Sink::VirtualMic` reports `NotFound` until one creates `MIC_RING`.
- Only the Linux backend (PipeWire) has run against a real server and a real
  Windows peer, on a headless box without sound hardware. Windows and macOS
  audio paths are exercised only in user trials; the end-to-end test runs on
  `MemoryBackend`.
- No authentication: on the LAN, an unpaired instance pairs with whoever
  claims it, and any host can spoof a paired peer's announce to redirect it.
