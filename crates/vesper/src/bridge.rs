use crate::codec::{Decoder, Encoder, MAX_PACKET};
use crate::jitter::{JitterBuffer, Playout};
use audio::{AudioBackend, CaptureStream, FRAME_LEN, FRAME_SAMPLES, PlaybackStream, Sink, Source};
use protocol::{Announce, HEADER_LEN, Packet, StreamId};
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const RECV_TIMEOUT: Duration = Duration::from_millis(100);
const STOP_GRACE: Duration = Duration::from_secs(2);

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

pub struct Bridge {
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
        let mut bridge = Self {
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
                    let sender = Sender::new(capture, socket.try_clone()?, peer.clone(), source_stream(source))?;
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
                    bridge.spawn(format!("play-{sink:?}"), move |stop| {
                        playout(playback, decoder, jitter, stop)
                    })?;
                }
                Err(err) => eprintln!("vesper: not playing {sink:?}: {err}"),
            }
        }

        bridge.spawn("recv".into(), move |stop| {
            receive(socket, peer, on_announce, jitters, stop)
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
}

impl Sender {
    fn new(capture: Box<dyn CaptureStream>, socket: UdpSocket, peer: Peer, stream: StreamId) -> io::Result<Self> {
        Ok(Self {
            capture,
            socket,
            peer,
            stream,
            encoder: Encoder::new(stream)?,
        })
    }

    fn run(mut self, stop: &AtomicBool) -> io::Result<()> {
        let mut frame = [0.0f32; FRAME_LEN];
        let mut datagram = Vec::with_capacity(HEADER_LEN + MAX_PACKET);
        let mut seq = 0u32;
        while !stop.load(Ordering::Relaxed) {
            self.capture.read_frame(&mut frame)?;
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
    stop: &AtomicBool,
) -> io::Result<()> {
    let mut buf = [0u8; 2048];
    let mut heard = [false; 2];
    while !stop.load(Ordering::Relaxed) {
        let (len, from) = match socket.recv_from(&mut buf) {
            Ok(received) => received,
            Err(err) if is_transient(&err) => continue,
            Err(err) => return Err(err),
        };
        if let Ok(announce) = Announce::parse(&buf[..len]) {
            on_announce(announce, from);
            continue;
        }
        if peer.get().map(|addr| addr.ip()) != Some(from.ip()) {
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
        playback.write_frame(&frame)?;
    }
    Ok(())
}
