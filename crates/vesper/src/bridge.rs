use crate::codec::{Decoder, Encoder, MAX_PACKET};
use crate::jitter::{JitterBuffer, Playout};
use audio::{AudioBackend, CaptureStream, FRAME_LEN, FRAME_SAMPLES, PlaybackStream, Sink, Source};
use protocol::{Announce, HEADER_LEN, Packet, Ping, StreamId};
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const RECV_TIMEOUT: Duration = Duration::from_millis(100);
const STOP_GRACE: Duration = Duration::from_secs(2);
const PING_INTERVAL: Duration = Duration::from_secs(1);
const LATENCY_EXPIRY: Duration = Duration::from_secs(5);
const RTT_SMOOTHING: f64 = 0.25;
const NO_PONG: u64 = u64::MAX;

fn source_stream(source: Source) -> StreamId {
    match source {
        Source::System => StreamId::System,
        Source::Mic => StreamId::Mic,
    }
}

fn stream_sink(stream: StreamId) -> Sink {
    match stream {
        StreamId::System => Sink::Speaker,
        StreamId::Mic => Sink::VirtualMic,
    }
}

type SharedJitter = Arc<Mutex<JitterBuffer>>;

pub type OnAnnounce = Box<dyn FnMut(Announce, SocketAddr) + Send>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub jitter_frames: usize,
    pub send_system: bool,
    pub send_mic: bool,
}

#[derive(Clone, Default)]
pub struct Peer(Arc<Mutex<Option<SocketAddr>>>);

impl Peer {
    pub fn new(addr: Option<SocketAddr>) -> Self {
        Self(Arc::new(Mutex::new(addr)))
    }

    pub fn get(&self) -> Option<SocketAddr> {
        *self.0.lock().unwrap()
    }

    pub fn set(&self, addr: Option<SocketAddr>) {
        *self.0.lock().unwrap() = addr;
    }
}

fn peak(frame: &[f32]) -> f32 {
    frame
        .iter()
        .fold(0.0f32, |loudest, sample| loudest.max(sample.abs()))
        .min(1.0)
}

pub struct Metrics {
    base: Instant,
    sent: [AtomicU32; 2],
    received: [AtomicU32; 2],
    rtt_nanos: AtomicU64,
    pong_at: AtomicU64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Levels {
    pub out: f32,
    pub input: f32,
}

impl Metrics {
    fn new() -> Self {
        Self {
            base: Instant::now(),
            sent: Default::default(),
            received: Default::default(),
            rtt_nanos: AtomicU64::new(0),
            pong_at: AtomicU64::new(NO_PONG),
        }
    }

    fn now(&self) -> u64 {
        self.base.elapsed().as_nanos() as u64
    }

    fn store(slot: &AtomicU32, frame: &[f32]) {
        slot.store(peak(frame).to_bits(), Ordering::Relaxed);
    }

    fn loudest(slots: &[AtomicU32; 2]) -> f32 {
        slots
            .iter()
            .map(|slot| f32::from_bits(slot.load(Ordering::Relaxed)))
            .fold(0.0, f32::max)
    }

    pub fn levels(&self) -> Levels {
        Levels {
            out: Self::loudest(&self.sent),
            input: Self::loudest(&self.received),
        }
    }

    fn record_pong(&self, token: u64) {
        let now = self.now();
        if token > now {
            return;
        }
        let sample = (now - token) as f64;
        let previous = self.rtt_nanos.load(Ordering::Relaxed);
        let smoothed = if self.pong_at.load(Ordering::Relaxed) == NO_PONG {
            sample
        } else {
            previous as f64 + (sample - previous as f64) * RTT_SMOOTHING
        };
        self.rtt_nanos.store(smoothed as u64, Ordering::Relaxed);
        self.pong_at.store(now, Ordering::Relaxed);
    }

    pub fn latency(&self) -> Option<Duration> {
        let pong_at = self.pong_at.load(Ordering::Relaxed);
        if pong_at == NO_PONG || self.now().saturating_sub(pong_at) > LATENCY_EXPIRY.as_nanos() as u64 {
            return None;
        }
        Some(Duration::from_nanos(self.rtt_nanos.load(Ordering::Relaxed) / 2))
    }
}

pub struct Bridge {
    metrics: Arc<Metrics>,
    shutdown: Arc<AtomicBool>,
    threads: Vec<(String, JoinHandle<()>)>,
}

impl Bridge {
    pub fn start(
        socket: UdpSocket,
        options: Options,
        peer: Peer,
        on_announce: OnAnnounce,
        backend: &mut dyn AudioBackend,
    ) -> io::Result<Self> {
        socket.set_read_timeout(Some(RECV_TIMEOUT))?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let metrics = Arc::new(Metrics::new());
        let mut bridge = Self {
            metrics: metrics.clone(),
            shutdown: shutdown.clone(),
            threads: Vec::new(),
        };

        let sources = [(Source::System, options.send_system), (Source::Mic, options.send_mic)];
        for source in sources
            .into_iter()
            .filter(|(_, enabled)| *enabled)
            .map(|(source, _)| source)
        {
            match backend.open_capture(source) {
                Ok(capture) => {
                    let stream = source_stream(source);
                    let sender = Sender::new(capture, socket.try_clone()?, peer.clone(), stream, metrics.clone())?;
                    bridge.spawn(format!("send-{source:?}"), move |stop| sender.run(stop))?;
                }
                Err(err) => eprintln!("vesper: not sending {source:?}: {err}"),
            }
        }

        let mut jitters: [Option<SharedJitter>; 2] = [None, None];
        for stream in StreamId::ALL {
            let sink = stream_sink(stream);
            match backend.open_playback(sink) {
                Ok(playback) => {
                    let jitter = Arc::new(Mutex::new(JitterBuffer::new(
                        options.jitter_frames,
                        options.jitter_frames * 4,
                    )));
                    jitters[stream as usize] = Some(jitter.clone());
                    let decoder = Decoder::new()?;
                    let metrics = metrics.clone();
                    bridge.spawn(format!("play-{sink:?}"), move |stop| {
                        playout(playback, decoder, jitter, &metrics.received[stream as usize], stop)
                    })?;
                }
                Err(err) => eprintln!("vesper: not playing {sink:?}: {err}"),
            }
        }

        bridge.spawn("recv".into(), move |stop| {
            receive(socket, peer, on_announce, jitters, &metrics, stop)
        })?;
        Ok(bridge)
    }

    fn spawn(
        &mut self,
        name: String,
        body: impl FnOnce(&AtomicBool) -> io::Result<()> + Send + 'static,
    ) -> io::Result<()> {
        let stop = self.shutdown.clone();
        let label = name.clone();
        let handle = std::thread::Builder::new().name(name.clone()).spawn(move || {
            if let Err(err) = body(&stop) {
                eprintln!("vesper: {label} stopped: {err}");
            }
        })?;
        self.threads.push((name, handle));
        Ok(())
    }

    pub fn metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }

    pub fn shutdown_flag(&self) -> Arc<AtomicBool> {
        self.shutdown.clone()
    }

    pub fn wait(self) {
        for (name, handle) in self.threads {
            if handle.join().is_err() {
                eprintln!("vesper: {name} panicked");
            }
        }
    }

    pub fn stop(mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        let deadline = Instant::now() + STOP_GRACE;
        while Instant::now() < deadline && !self.threads.iter().all(|(_, handle)| handle.is_finished()) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let (finished, stuck): (Vec<_>, Vec<_>) = self.threads.drain(..).partition(|(_, handle)| handle.is_finished());
        for (name, _) in &stuck {
            eprintln!("vesper: {name} did not stop, abandoning it");
        }
        self.threads = finished;
        self.wait();
    }
}

struct Sender {
    capture: Box<dyn CaptureStream>,
    socket: UdpSocket,
    peer: Peer,
    stream: StreamId,
    encoder: Encoder,
    metrics: Arc<Metrics>,
}

impl Sender {
    fn new(
        capture: Box<dyn CaptureStream>,
        socket: UdpSocket,
        peer: Peer,
        stream: StreamId,
        metrics: Arc<Metrics>,
    ) -> io::Result<Self> {
        Ok(Self {
            capture,
            socket,
            peer,
            stream,
            encoder: Encoder::new(stream)?,
            metrics,
        })
    }

    fn run(mut self, stop: &AtomicBool) -> io::Result<()> {
        let mut frame = [0.0f32; FRAME_LEN];
        let mut datagram = Vec::with_capacity(HEADER_LEN + MAX_PACKET);
        let mut seq = 0u32;
        while !stop.load(Ordering::Relaxed) {
            self.capture.read_frame(&mut frame)?;
            Metrics::store(&self.metrics.sent[self.stream as usize], &frame);
            let Some(peer) = self.peer.get() else { continue };
            let payload = self.encoder.encode(&frame)?;
            datagram.clear();
            let timestamp = seq as u64 * FRAME_SAMPLES as u64;
            Packet {
                seq,
                timestamp,
                stream_id: self.stream.into(),
                payload,
            }
            .encode_into(&mut datagram);
            if let Err(err) = self.socket.send_to(&datagram, peer)
                && !is_transient(&err)
            {
                return Err(err);
            }
            seq = seq.wrapping_add(1);
        }
        Ok(())
    }
}

fn is_transient(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::WouldBlock
            | io::ErrorKind::TimedOut
            | io::ErrorKind::Interrupted
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::HostUnreachable
            | io::ErrorKind::NetworkUnreachable
    )
}

fn receive(
    socket: UdpSocket,
    peer: Peer,
    mut on_announce: OnAnnounce,
    jitters: [Option<SharedJitter>; 2],
    metrics: &Metrics,
    stop: &AtomicBool,
) -> io::Result<()> {
    let mut buf = [0u8; 2048];
    let mut heard = [false; 2];
    let mut last_ping: Option<Instant> = None;
    while !stop.load(Ordering::Relaxed) {
        if let Some(target) = peer.get()
            && last_ping.is_none_or(|at| at.elapsed() >= PING_INTERVAL)
        {
            last_ping = Some(Instant::now());
            let _ = socket.send_to(&Ping::Request(metrics.now()).encode(), target);
        }
        let (len, from) = match socket.recv_from(&mut buf) {
            Ok(received) => received,
            Err(err) if is_transient(&err) => continue,
            Err(err) => return Err(err),
        };
        if let Ok(announce) = Announce::parse(&buf[..len]) {
            on_announce(announce, from);
            continue;
        }
        let from_peer = peer.get().map(|addr| addr.ip()) == Some(from.ip());
        if let Ok(ping) = Ping::parse(&buf[..len]) {
            match ping.reply() {
                Some(reply) => {
                    let _ = socket.send_to(&reply.encode(), from);
                }
                None if from_peer => {
                    if let Ping::Reply(token) = ping {
                        metrics.record_pong(token);
                    }
                }
                None => {}
            }
            continue;
        }
        if !from_peer {
            continue;
        }
        let Ok(packet) = Packet::parse(&buf[..len]) else {
            continue;
        };
        let Ok(stream) = packet.stream() else { continue };
        if !std::mem::replace(&mut heard[stream as usize], true) {
            eprintln!("vesper: receiving {stream:?} from {from}");
        }
        if let Some(jitter) = &jitters[stream as usize] {
            jitter.lock().unwrap().push(packet.seq, packet.payload);
        }
    }
    Ok(())
}

fn playout(
    mut playback: Box<dyn PlaybackStream>,
    mut decoder: Decoder,
    jitter: SharedJitter,
    level: &AtomicU32,
    stop: &AtomicBool,
) -> io::Result<()> {
    let mut frame = [0.0f32; FRAME_LEN];
    while !stop.load(Ordering::Relaxed) {
        {
            let mut jitter = jitter.lock().unwrap();
            match jitter.pop() {
                Playout::Frame(packet) => decoder.decode(Some(packet), &mut frame),
                Playout::Lost => decoder.decode(None, &mut frame),
                Playout::Idle => frame.fill(0.0),
            }
        }
        Metrics::store(level, &frame);
        playback.write_frame(&frame)?;
    }
    Ok(())
}
