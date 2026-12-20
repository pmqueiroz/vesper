use audio::memory::MemoryBackend;
use std::net::UdpSocket;
use std::time::{Duration, Instant};
use vesper::engine::Engine;
use vesper::settings::Settings;

fn free_port() -> u16 {
    UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn settings(name: &str) -> Settings {
    Settings {
        name: name.into(),
        port: free_port(),
        send_system: false,
        send_mic: false,
        ..Default::default()
    }
}

#[test]
fn pairing_on_one_side_pairs_the_other() {
    let b_settings = settings("b");
    let a_settings = Settings {
        peer_id: Some(b_settings.id),
        peer_addr: Some(format!("127.0.0.1:{}", b_settings.port).parse().unwrap()),
        ..settings("a")
    };
    let (backend_a, _handle_a) = MemoryBackend::new();
    let (backend_b, _handle_b) = MemoryBackend::new();
    let mut a = Engine::start(a_settings.clone(), false, || Ok(Box::new(backend_a))).unwrap();
    let mut b = Engine::start(b_settings, false, || Ok(Box::new(backend_b))).unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    while b.settings().peer_id.is_none() && Instant::now() < deadline {
        a.poll().unwrap();
        b.poll().unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(b.settings().peer_id, Some(a_settings.id));
    assert_eq!(b.settings().peer_name.as_deref(), Some("a"));
    assert_eq!(
        b.status().peer_addr,
        Some(format!("127.0.0.1:{}", a_settings.port).parse().unwrap())
    );

    while a.settings().peer_name.is_none() && Instant::now() < deadline {
        a.poll().unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(a.settings().peer_name.as_deref(), Some("b"));
    assert!(a.status().online);

    a.unpair().unwrap();
    assert_eq!(a.status().peer_addr, None);
    a.stop();
    b.stop();
}

#[test]
fn changing_streams_restarts_the_bridge() {
    let (backend, _handle) = MemoryBackend::new();
    let mut engine = Engine::start(settings("solo"), false, || Ok(Box::new(backend))).unwrap();
    engine.update(|s| s.jitter_frames = 5).unwrap();
    assert_eq!(engine.settings().jitter_frames, 5);
    assert!(engine.update(|s| s.port += 1).is_err());
    engine.stop();
}
