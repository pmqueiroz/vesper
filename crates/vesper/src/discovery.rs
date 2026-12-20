use protocol::Announce;
use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const INTERVAL: Duration = Duration::from_secs(1);
pub const EXPIRY: Duration = Duration::from_secs(5);
pub const PROBE_PORT: u16 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub id: u64,
    pub name: String,
    pub addr: SocketAddr,
    pub paired_with: Option<u64>,
    pub last_seen: Instant,
}

#[derive(Clone, Default)]
pub struct Peers(Arc<Mutex<HashMap<u64, Seen>>>);

impl Peers {
    pub fn record(&self, announce: &Announce, from: SocketAddr) -> Seen {
        let seen = Seen {
            id: announce.id,
            name: announce.name.clone(),
            addr: SocketAddr::new(from.ip(), announce.port),
            paired_with: announce.peer,
            last_seen: Instant::now(),
        };
        self.0.lock().unwrap().insert(announce.id, seen.clone());
        seen
    }

    pub fn list(&self) -> Vec<Seen> {
        let mut peers = self.0.lock().unwrap();
        peers.retain(|_, seen| seen.last_seen.elapsed() < EXPIRY);
        let mut list: Vec<_> = peers.values().cloned().collect();
        list.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        list
    }
}

pub fn is_probe(announce: &Announce) -> bool {
    announce.port == PROBE_PORT
}

pub fn broadcast(port: u16) -> SocketAddr {
    SocketAddr::new(Ipv4Addr::BROADCAST.into(), port)
}

pub struct Announcer {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Announcer {
    pub fn start(
        socket: UdpSocket,
        message: impl Fn() -> (Announce, Vec<SocketAddr>) + Send + 'static,
    ) -> io::Result<Self> {
        socket.set_broadcast(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::Builder::new().name("announce".into()).spawn(move || {
            let mut warned = false;
            while !flag.load(Ordering::Relaxed) {
                let (announce, targets) = message();
                let bytes = announce.encode();
                for target in targets {
                    if let Err(err) = socket.send_to(&bytes, target)
                        && !std::mem::replace(&mut warned, true)
                    {
                        eprintln!("vesper: announce to {target} failed: {err}");
                    }
                }
                let wake = Instant::now() + INTERVAL;
                while !flag.load(Ordering::Relaxed) && Instant::now() < wake {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Announcer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub fn probe(targets: &[SocketAddr], own_id: u64, wait: Duration) -> io::Result<Vec<Seen>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    socket.set_read_timeout(Some(Duration::from_millis(100)))?;
    let request = Announce {
        id: own_id ^ 1,
        peer: None,
        port: PROBE_PORT,
        name: String::new(),
    }
    .encode();
    for target in targets {
        socket.send_to(&request, target)?;
    }
    let peers = Peers::default();
    let deadline = Instant::now() + wait;
    let mut buf = [0u8; 512];
    while Instant::now() < deadline {
        let Ok((len, from)) = socket.recv_from(&mut buf) else {
            continue;
        };
        if let Ok(announce) = Announce::parse(&buf[..len])
            && !is_probe(&announce)
        {
            peers.record(&announce, from);
        }
    }
    Ok(peers.list())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn announce(id: u64, name: &str, port: u16) -> Announce {
        Announce {
            id,
            peer: None,
            port,
            name: name.into(),
        }
    }

    #[test]
    fn records_announced_port_not_source_port() {
        let peers = Peers::default();
        let seen = peers.record(&announce(1, "a", 47000), "10.0.0.5:51234".parse().unwrap());
        assert_eq!(seen.addr, "10.0.0.5:47000".parse().unwrap());
    }

    #[test]
    fn lists_by_name_and_replaces_by_id() {
        let peers = Peers::default();
        let from = "10.0.0.5:1".parse().unwrap();
        peers.record(&announce(2, "zeta", 1), from);
        peers.record(&announce(1, "alpha", 1), from);
        peers.record(&announce(2, "beta", 1), from);
        let names: Vec<_> = peers.list().into_iter().map(|seen| seen.name).collect();
        assert_eq!(names, ["alpha", "beta"]);
    }

    #[test]
    fn announcer_sends_periodically_and_stops_on_drop() {
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        listener.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let target = listener.local_addr().unwrap();
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let announcer = Announcer::start(socket, move || (announce(9, "me", 47000), vec![target])).unwrap();
        let mut buf = [0u8; 512];
        let (len, _) = listener.recv_from(&mut buf).unwrap();
        assert_eq!(Announce::parse(&buf[..len]).unwrap().id, 9);
        let started = Instant::now();
        drop(announcer);
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn probe_collects_replies() {
        let responder = UdpSocket::bind("127.0.0.1:0").unwrap();
        let target = responder.local_addr().unwrap();
        let reply = std::thread::spawn(move || {
            let mut buf = [0u8; 512];
            let (len, from) = responder.recv_from(&mut buf).unwrap();
            assert!(is_probe(&Announce::parse(&buf[..len]).unwrap()));
            responder.send_to(&announce(5, "desk", 47000).encode(), from).unwrap();
        });
        let found = probe(&[target], 1, Duration::from_millis(400)).unwrap();
        reply.join().unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "desk");
        assert_eq!(found[0].addr, "127.0.0.1:47000".parse().unwrap());
    }
}
