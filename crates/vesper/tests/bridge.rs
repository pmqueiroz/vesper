use audio::memory::{MemoryBackend, MemoryHandle};
use audio::{CHANNELS, FRAME_DURATION, FRAME_LEN, FRAME_SAMPLES, SAMPLE_RATE, Sink, Source};
use std::net::UdpSocket;
use std::time::{Duration, Instant};
use vesper::bridge::Bridge;
use vesper::cli::Config;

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
    let config = |peer: &UdpSocket, send_system, send_mic| Config {
        peer: peer.local_addr().unwrap(),
        bind: "127.0.0.1:0".parse().unwrap(),
        jitter_frames: 3,
        send_system,
        send_mic,
    };
    let config_a = config(&socket_b, true, false);
    let config_b = config(&socket_a, false, true);

    let (mut backend_a, mut handle_a) = MemoryBackend::new();
    let (mut backend_b, mut handle_b) = MemoryBackend::new();
    let bridge_a = Bridge::start(socket_a, &config_a, &mut backend_a).unwrap();
    let bridge_b = Bridge::start(socket_b, &config_b, &mut backend_b).unwrap();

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
