use crate::bridge::{Bridge, Levels, Options, Peer};
use crate::discovery::{self, Announcer, Peers, Seen};
use crate::settings::Settings;
use audio::{AudioBackend, Device, DeviceKind, Selection};
use protocol::Announce;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub peer_name: Option<String>,
    pub peer_addr: Option<SocketAddr>,
    pub online: bool,
    pub latency: Option<Duration>,
    pub levels: Levels,
}

pub struct Engine {
    settings: Settings,
    persist: bool,
    loaded: Option<SystemTime>,
    backend: Box<dyn AudioBackend>,
    socket: UdpSocket,
    peer: Peer,
    peers: Peers,
    identity: Arc<Mutex<Announce>>,
    events: Receiver<Seen>,
    events_tx: Sender<Seen>,
    bridge: Option<Bridge>,
    _announcer: Announcer,
}

fn identity(settings: &Settings) -> Announce {
    Announce {
        id: settings.id,
        peer: settings.peer_id,
        port: settings.port,
        name: settings.name.clone(),
    }
}

fn options(settings: &Settings) -> Options {
    Options {
        jitter_frames: settings.jitter_frames,
        send_system: settings.send_system,
        send_mic: settings.send_mic,
    }
}

fn selection(settings: &Settings) -> Selection {
    Selection {
        output: settings.output.clone(),
        input: settings.input.clone(),
        mic_output: settings.mic_output.clone(),
    }
}

fn modified() -> Option<SystemTime> {
    std::fs::metadata(crate::settings::path().ok()?).ok()?.modified().ok()
}

impl Engine {
    pub fn start(
        settings: Settings,
        persist: bool,
        backend: impl FnOnce() -> io::Result<Box<dyn AudioBackend>>,
    ) -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, settings.port)).map_err(|err| {
            io::Error::new(
                err.kind(),
                format!(
                    "cannot bind UDP port {} (is vesper already running?): {err}",
                    settings.port
                ),
            )
        })?;
        let backend = backend()?;
        let identity = Arc::new(Mutex::new(identity(&settings)));
        let peer = Peer::new(settings.peer_addr);
        let announcer = {
            let identity = identity.clone();
            let peer = peer.clone();
            Announcer::start(socket.try_clone()?, move || {
                let announce = identity.lock().unwrap().clone();
                let mut targets = vec![discovery::broadcast(announce.port)];
                targets.extend(peer.get());
                (announce, targets)
            })?
        };
        let (events_tx, events) = channel();
        let mut engine = Self {
            loaded: persist.then(modified).flatten(),
            settings,
            persist,
            backend,
            socket,
            peer,
            peers: Peers::default(),
            identity,
            events,
            events_tx,
            bridge: None,
            _announcer: announcer,
        };
        engine.start_bridge()?;
        Ok(engine)
    }

    fn start_bridge(&mut self) -> io::Result<()> {
        self.backend.select(selection(&self.settings));
        let on_announce = {
            let socket = self.socket.try_clone()?;
            let identity = self.identity.clone();
            let peers = self.peers.clone();
            let events = self.events_tx.clone();
            Box::new(move |announce: Announce, from: SocketAddr| {
                let own = identity.lock().unwrap().clone();
                if discovery::is_probe(&announce) {
                    let _ = socket.send_to(&own.encode(), from);
                } else if announce.id != own.id {
                    let _ = events.send(peers.record(&announce, from));
                }
            })
        };
        self.bridge = Some(Bridge::start(
            self.socket.try_clone()?,
            options(&self.settings),
            self.peer.clone(),
            on_announce,
            self.backend.as_mut(),
        )?);
        Ok(())
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn peers(&self) -> Vec<Seen> {
        self.peers.list()
    }

    pub fn devices(&mut self, kind: DeviceKind) -> io::Result<Vec<Device>> {
        self.backend.devices(kind)
    }

    pub fn status(&self) -> Status {
        let online = self
            .settings
            .peer_id
            .is_some_and(|id| self.peers.list().iter().any(|seen| seen.id == id));
        let metrics = self.bridge.as_ref().map(Bridge::metrics);
        Status {
            peer_name: self.settings.peer_name.clone(),
            peer_addr: self.peer.get(),
            online,
            latency: metrics.as_ref().and_then(|metrics| metrics.latency()),
            levels: metrics.map(|metrics| metrics.levels()).unwrap_or_default(),
        }
    }

    pub fn code(&self) -> String {
        crate::code::of(self.settings.id)
    }

    pub fn pair_code(&mut self, input: &str) -> io::Result<()> {
        let code = crate::code::normalize(input)
            .ok_or_else(|| io::Error::other(format!("'{input}' is not a {}-character code", crate::code::LEN)))?;
        let seen = self
            .peers()
            .into_iter()
            .find(|seen| crate::code::of(seen.id) == code)
            .ok_or_else(|| io::Error::other(format!("no vesper with code {code} on this network")))?;
        self.pair(&seen)
    }

    pub fn update(&mut self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut next = self.settings.clone();
        change(&mut next);
        self.apply(next)
    }

    pub fn pair(&mut self, seen: &Seen) -> io::Result<()> {
        let seen = seen.clone();
        self.update(move |settings| {
            settings.peer_id = Some(seen.id);
            settings.peer_name = Some(seen.name);
            settings.peer_addr = Some(seen.addr);
        })
    }

    pub fn unpair(&mut self) -> io::Result<()> {
        self.update(|settings| {
            settings.peer_id = None;
            settings.peer_name = None;
            settings.peer_addr = None;
        })
    }

    fn apply(&mut self, next: Settings) -> io::Result<()> {
        if next == self.settings {
            return Ok(());
        }
        if next.port != self.settings.port {
            return Err(io::Error::other("changing the port needs a restart of vesper"));
        }
        let restart = options(&next) != options(&self.settings) || selection(&next) != selection(&self.settings);
        *self.identity.lock().unwrap() = identity(&next);
        self.peer.set(next.peer_addr);
        self.settings = next;
        if self.persist {
            self.settings.save()?;
            self.loaded = modified();
        }
        if restart {
            if let Some(bridge) = self.bridge.take() {
                bridge.stop();
            }
            self.start_bridge()?;
        }
        Ok(())
    }

    pub fn poll(&mut self) -> io::Result<()> {
        if self.persist && modified() != self.loaded {
            self.loaded = modified();
            let mut reloaded = Settings::load()?;
            reloaded.port = self.settings.port;
            self.apply(reloaded)?;
        }
        while let Ok(seen) = self.events.try_recv() {
            let own = self.settings.id;
            match self.settings.peer_id {
                Some(id) if id == seen.id => {
                    if self.settings.peer_addr != Some(seen.addr)
                        || self.settings.peer_name.as_ref() != Some(&seen.name)
                    {
                        eprintln!("vesper: peer {} is at {}", seen.name, seen.addr);
                        self.pair(&seen)?;
                    }
                }
                None if self.settings.peer_addr.is_some_and(|addr| addr.ip() == seen.addr.ip()) => {
                    eprintln!("vesper: {} at {} identified itself", seen.name, seen.addr);
                    self.pair(&seen)?;
                }
                None if seen.paired_with == Some(own) => {
                    eprintln!("vesper: paired with {} ({}) at its request", seen.name, seen.addr);
                    self.pair(&seen)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn stop(mut self) {
        if let Some(bridge) = self.bridge.take() {
            bridge.stop();
        }
    }
}
