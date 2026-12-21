use audio::memory::{MemoryBackend, MemoryHandle};
use audio::{CHANNELS, FRAME_DURATION, FRAME_LEN, FRAME_SAMPLES, SAMPLE_RATE, Sink, Source};
use std::net::UdpSocket;
use std::time::{Duration, Instant};
use vesper::bridge::{Bridge, Options, Peer};

fn tone(frequency: f32, index: usize) -> Box<[f32; FRAME_LEN]> {
    let mut frame = Box::new([0.0; FRAME_LEN]);
    for (i, pair) in frame.as_chunks_mut::<CHANNELS>().0.iter_mut().enumerate() {
        let t = (index * FRAME_SAMPLES + i) as f32 / SAMPLE_RATE as f32;
        pair.fill(0.4 * (2.0 * std::f32::consts::PI * frequency * t).sin());
    }
    frame
}

fn energy(frame: &[f32]) -> f32 {
    frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32
}

fn feed(handle: &mut MemoryHandle, source: Source, frequency: f32, frames: usize) -> std::thread::JoinHandle<()> {
    let tx = handle.feeds.remove(&source).unwrap();
    std::thread::spawn(move || {
        let start = Instant::now();
        for index in 0..frames {
            if tx.send(tone(frequency, index)).is_err() {
                return;
            }
            let due = start + FRAME_DURATION * (index as u32 + 1);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        }
    })
}

fn audible_frames(handle: &MemoryHandle, sink: Sink) -> usize {
    handle.played[&sink]
        .try_iter()
        .filter(|frame| energy(&frame[..]) > 0.01)
        .count()
}

#[test]
fn streams_audio_both_ways_over_udp() {
    let socket_a = UdpSocket::bind("127.0.0.1:0").unwrap();
    let socket_b = UdpSocket::bind("127.0.0.1:0").unwrap();
    let options = |send_system, send_mic| Options {
        jitter_frames: 3,
        send_system,
        send_mic,
    };
    let peer_a = Peer::new(Some(socket_b.local_addr().unwrap()));
    let peer_b = Peer::new(Some(socket_a.local_addr().unwrap()));

    let (mut backend_a, mut handle_a) = MemoryBackend::new();
    let (mut backend_b, mut handle_b) = MemoryBackend::new();
    let bridge_a = Bridge::start(
        socket_a,
        options(true, false),
        peer_a,
        Box::new(|_, _| {}),
        &mut backend_a,
    )
    .unwrap();
    let bridge_b = Bridge::start(
        socket_b,
        options(false, true),
        peer_b,
        Box::new(|_, _| {}),
        &mut backend_b,
    )
    .unwrap();

    let feeders = [
        feed(&mut handle_a, Source::System, 440.0, 40),
        feed(&mut handle_b, Source::Mic, 880.0, 40),
    ];
    for feeder in feeders {
        feeder.join().unwrap();
    }
    std::thread::sleep(Duration::from_millis(200));

    assert!(
        audible_frames(&handle_b, Sink::Speaker) >= 30,
        "system audio did not reach peer B"
    );
    assert!(
        audible_frames(&handle_a, Sink::VirtualMic) >= 30,
        "mic did not reach peer A"
    );
    assert_eq!(audible_frames(&handle_a, Sink::Speaker), 0);
    assert_eq!(audible_frames(&handle_b, Sink::VirtualMic), 0);

    drop((handle_a, handle_b));
    bridge_a.stop();
    bridge_b.stop();
}

#[test]
fn delivers_announces_to_the_callback() {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let target = socket.local_addr().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let (mut backend, _handle) = MemoryBackend::new();
    let options = Options {
        jitter_frames: 3,
        send_system: false,
        send_mic: false,
    };
    let bridge = Bridge::start(
        socket,
        options,
        Peer::new(None),
        Box::new(move |announce, from| tx.send((announce, from)).unwrap()),
        &mut backend,
    )
    .unwrap();
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    let announce = protocol::Announce {
        id: 7,
        peer: None,
        port: 1234,
        name: "other".into(),
    };
    sender.send_to(&announce.encode(), target).unwrap();
    let (received, from) = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(received, announce);
    assert_eq!(from, sender.local_addr().unwrap());
    bridge.stop();
}

#[test]
fn measures_latency_and_levels_between_peers() {
    let socket_a = UdpSocket::bind("127.0.0.1:0").unwrap();
    let socket_b = UdpSocket::bind("127.0.0.1:0").unwrap();
    let peer_a = Peer::new(Some(socket_b.local_addr().unwrap()));
    let peer_b = Peer::new(Some(socket_a.local_addr().unwrap()));
    let (mut backend_a, mut handle_a) = MemoryBackend::new();
    let (mut backend_b, handle_b) = MemoryBackend::new();
    let options = |send_system| Options {
        jitter_frames: 3,
        send_system,
        send_mic: false,
    };
    let bridge_a = Bridge::start(socket_a, options(true), peer_a, Box::new(|_, _| {}), &mut backend_a).unwrap();
    let bridge_b = Bridge::start(socket_b, options(false), peer_b, Box::new(|_, _| {}), &mut backend_b).unwrap();
    let (metrics_a, metrics_b) = (bridge_a.metrics(), bridge_b.metrics());
    assert_eq!(metrics_a.latency(), None);

    let feeder = feed(&mut handle_a, Source::System, 440.0, 60);
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut heard = 0.0f32;
    while Instant::now() < deadline && (metrics_a.latency().is_none() || heard < 0.1) {
        heard = heard.max(metrics_b.levels().input);
        std::thread::sleep(Duration::from_millis(20));
    }
    feeder.join().unwrap();

    let latency = metrics_a.latency().expect("no pong from peer B");
    assert!(latency < Duration::from_millis(100), "loopback latency {latency:?}");
    assert!(metrics_a.levels().out > 0.3, "sent level {:?}", metrics_a.levels());
    assert!(heard >= 0.1, "peer B never heard audio (peak {heard})");
    drop((handle_a, handle_b));
    bridge_a.stop();
    bridge_b.stop();
}
