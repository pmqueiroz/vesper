mod icon;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use crate::cli::Overrides;
use crate::engine::Engine;
use crate::popover::model::{Devices, PeerEntry};
use crate::popover::{Effect, Popover, Snapshot};
use audio::DeviceKind;
use std::cell::RefCell;
use std::io;
use std::time::Duration;
use std::time::Instant;

pub const TICK: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Label(String),
    Action {
        label: String,
        checked: Option<bool>,
        id: usize,
    },
    Submenu {
        label: String,
        items: Vec<Item>,
    },
    Separator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Pair(u64),
    Unpair,
    Output(Option<String>),
    Input(Option<String>),
    MicOutput(Option<String>),
    SendSystem(bool),
    SendMic(bool),
    Autostart(bool),
    Open,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Close,
    Quit,
    Copy(String),
}

pub struct Tray {
    engine: Engine,
    actions: Vec<Action>,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

pub fn with<R>(body: impl FnOnce(&mut Tray) -> R) -> Option<R> {
    TRAY.with(|tray| tray.borrow_mut().as_mut().map(body))
}

impl Tray {
    pub fn new(engine: Engine) -> Self {
        Self {
            engine,
            actions: Vec::new(),
        }
    }

    fn action(&mut self, label: impl Into<String>, checked: Option<bool>, action: Action) -> Item {
        self.actions.push(action);
        Item::Action {
            label: label.into(),
            checked,
            id: self.actions.len(),
        }
    }

    fn device_menu(
        &mut self,
        label: &str,
        kind: DeviceKind,
        default_label: &str,
        chosen: Option<String>,
        make: fn(Option<String>) -> Action,
    ) -> Item {
        let mut items = vec![self.action(default_label, Some(chosen.is_none()), make(None))];
        match self.engine.devices(kind) {
            Ok(devices) => {
                for device in devices {
                    let checked = chosen.as_deref() == Some(device.id.as_str());
                    items.push(self.action(device.name, Some(checked), make(Some(device.id))));
                }
            }
            Err(err) => items.push(Item::Label(format!("unavailable: {err}"))),
        }
        Item::Submenu {
            label: label.into(),
            items,
        }
    }

    pub fn tooltip(&self) -> String {
        let status = self.engine.status();
        match status.peer_name.or(status.peer_addr.map(|addr| addr.to_string())) {
            Some(peer) if status.online => format!("Vesper: connected to {peer}"),
            Some(peer) => format!("Vesper: waiting for {peer}"),
            None => "Vesper: not paired".into(),
        }
    }

    pub fn online(&self) -> bool {
        self.engine.status().online
    }

    pub fn menu(&mut self) -> Vec<Item> {
        self.actions.clear();
        let settings = self.engine.settings().clone();
        let mut peers = Vec::new();
        for seen in self.engine.peers() {
            let checked = settings.peer_id == Some(seen.id);
            let label = format!("{} ({})", seen.name, seen.addr.ip());
            peers.push(self.action(label, Some(checked), Action::Pair(seen.id)));
        }
        if peers.is_empty() {
            peers.push(Item::Label("No vesper found on this network".into()));
        }
        if settings.peer_id.is_some() || settings.peer_addr.is_some() {
            peers.push(Item::Separator);
            peers.push(self.action("Unpair", None, Action::Unpair));
        }
        let mut items = vec![
            Item::Label(self.tooltip()),
            Item::Separator,
            Item::Submenu {
                label: "Peer".into(),
                items: peers,
            },
            self.device_menu(
                "Play peer audio on",
                DeviceKind::Output,
                "System default output",
                settings.output.clone(),
                Action::Output,
            ),
            self.device_menu(
                "Send microphone from",
                DeviceKind::Input,
                "System default input",
                settings.input.clone(),
                Action::Input,
            ),
            self.device_menu(
                "Play peer microphone on",
                DeviceKind::Output,
                "Vesper Microphone",
                settings.mic_output.clone(),
                Action::MicOutput,
            ),
            Item::Separator,
        ];
        items.push(self.action(
            "Send system audio",
            Some(settings.send_system),
            Action::SendSystem(!settings.send_system),
        ));
        items.push(self.action(
            "Send microphone",
            Some(settings.send_mic),
            Action::SendMic(!settings.send_mic),
        ));
        items.push(Item::Separator);
        let autostart = crate::autostart::is_enabled();
        items.push(self.action("Start at login", Some(autostart), Action::Autostart(!autostart)));
        items.push(self.action("Quit Vesper", None, Action::Quit));
        items
    }

    pub fn fallback_menu(&mut self) -> Vec<Item> {
        self.actions.clear();
        vec![
            self.action("Open Vesper", None, Action::Open),
            Item::Separator,
            self.action("Quit Vesper", None, Action::Quit),
        ]
    }

    pub fn chosen(&self, id: usize) -> Option<Action> {
        id.checked_sub(1).and_then(|index| self.actions.get(index)).cloned()
    }

    pub fn snapshot(&self) -> Snapshot {
        let status = self.engine.status();
        let settings = self.engine.settings();
        Snapshot {
            own_code: self.engine.code(),
            online: status.online,
            paired: settings.peer_id.is_some() || settings.peer_addr.is_some(),
            paired_id: settings.peer_id,
            peer_name: status.peer_name,
            peer_addr: status.peer_addr.map(|addr| addr.to_string()),
            latency: status.latency,
            levels: status.levels,
            send_system: settings.send_system,
            send_mic: settings.send_mic,
            autostart: crate::autostart::is_enabled(),
            output: settings.output.clone(),
            input: settings.input.clone(),
            mic_output: settings.mic_output.clone(),
            peers: self
                .engine
                .peers()
                .into_iter()
                .map(|seen| PeerEntry {
                    id: seen.id,
                    code: crate::code::of(seen.id),
                    name: seen.name,
                    addr: seen.addr.ip().to_string(),
                })
                .collect(),
        }
    }

    pub fn devices(&mut self) -> Devices {
        Devices {
            outputs: self.engine.devices(DeviceKind::Output).unwrap_or_default(),
            inputs: self.engine.devices(DeviceKind::Input).unwrap_or_default(),
        }
    }

    pub fn handle(&mut self, popover: &mut Popover, effects: Vec<Effect>, now: Instant) -> Vec<Request> {
        let mut requests = Vec::new();
        for effect in effects {
            match effect {
                Effect::Apply(action) => {
                    if self.apply(action) {
                        requests.push(Request::Quit);
                    }
                }
                Effect::PairCode(code) => match self.engine.pair_code(&code) {
                    Ok(()) => popover.code_paired(now),
                    Err(err) => popover.code_failed(err.to_string()),
                },
                Effect::LoadDevices => popover.devices = self.devices(),
                Effect::Copy(text) => requests.push(Request::Copy(text)),
                Effect::Close => requests.push(Request::Close),
                Effect::Quit => requests.push(Request::Quit),
            }
        }
        popover.update(self.snapshot(), now);
        requests
    }

    pub fn activate(&mut self, id: usize) -> bool {
        match self.chosen(id) {
            Some(action) => self.apply(action),
            None => false,
        }
    }

    pub fn apply(&mut self, action: Action) -> bool {
        let result = match action {
            Action::Quit => return true,
            Action::Open => return false,
            Action::Pair(id) => match self.engine.peers().into_iter().find(|seen| seen.id == id) {
                Some(seen) => self.engine.pair(&seen),
                None => Err(io::Error::other("that peer is no longer on the network")),
            },
            Action::Unpair => self.engine.unpair(),
            Action::Output(device) => self.engine.update(|s| s.output = device),
            Action::Input(device) => self.engine.update(|s| s.input = device),
            Action::MicOutput(device) => self.engine.update(|s| s.mic_output = device),
            Action::SendSystem(on) => self.engine.update(|s| s.send_system = on),
            Action::SendMic(on) => self.engine.update(|s| s.send_mic = on),
            Action::Autostart(on) => crate::autostart::set(on, false),
        };
        if let Err(err) = result {
            eprintln!("vesper: {err}");
        }
        false
    }

    pub fn tick(&mut self) {
        if let Err(err) = self.engine.poll() {
            eprintln!("vesper: {err}");
        }
    }

    pub fn stop(self) {
        self.engine.stop();
    }
}

pub fn exit() -> ! {
    if let Some(tray) = TRAY.with(|tray| tray.borrow_mut().take()) {
        tray.stop();
    }
    std::process::exit(0);
}

pub fn run() -> io::Result<()> {
    let result = start();
    #[cfg(windows)]
    if let Err(err) = &result {
        windows::fatal(&format!("Vesper stopped: {err}"));
    }
    result
}

fn start() -> io::Result<()> {
    let engine = crate::app::start_engine(&Overrides::default())?;
    TRAY.with(|tray| *tray.borrow_mut() = Some(Tray::new(engine)));
    let result = platform_run();
    if let Some(tray) = TRAY.with(|tray| tray.borrow_mut().take()) {
        tray.stop();
    }
    result
}

fn platform_run() -> io::Result<()> {
    #[cfg(windows)]
    return windows::run();
    #[cfg(target_os = "macos")]
    return macos::run();
    #[cfg(target_os = "linux")]
    return linux::run();
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    return Err(io::Error::new(io::ErrorKind::Unsupported, "no tray on this platform"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use audio::memory::MemoryBackend;

    fn tray() -> (Tray, audio::memory::MemoryHandle) {
        let (backend, handle) = MemoryBackend::new();
        let settings = Settings {
            port: 0,
            send_system: false,
            send_mic: false,
            ..Default::default()
        };
        let engine = Engine::start(settings, false, || Ok(Box::new(backend))).unwrap();
        (Tray::new(engine), handle)
    }

    fn find(items: &[Item], wanted: &str) -> Option<usize> {
        items.iter().find_map(|item| match item {
            Item::Action { label, id, .. } if label == wanted => Some(*id),
            Item::Submenu { items, .. } => find(items, wanted),
            _ => None,
        })
    }

    #[test]
    fn menu_actions_change_settings() {
        let (mut tray, _handle) = tray();
        let menu = tray.menu();
        assert!(matches!(&menu[0], Item::Label(text) if text == "Vesper: not paired"));
        let toggle = find(&menu, "Send microphone").unwrap();
        assert!(!tray.activate(toggle));
        assert!(tray.engine.settings().send_mic);
        let menu = tray.menu();
        let quit = find(&menu, "Quit Vesper").unwrap();
        assert!(tray.activate(quit));
        assert!(!tray.activate(9999));
        tray.stop();
    }

    #[test]
    fn fallback_menu_opens_or_quits() {
        let (mut tray, _handle) = tray();
        let menu = tray.fallback_menu();
        let open = find(&menu, "Open Vesper").unwrap();
        assert_eq!(tray.chosen(open), Some(Action::Open));
        assert!(!tray.activate(open));
        assert!(tray.activate(find(&menu, "Quit Vesper").unwrap()));
        tray.stop();
    }

    #[test]
    fn popover_effects_reach_the_engine() {
        use crate::popover::{Platform, Popover};
        let (mut tray, _handle) = tray();
        let now = Instant::now();
        let snapshot = tray.snapshot();
        assert_eq!(snapshot.own_code, crate::code::of(tray.engine.settings().id));
        assert!(!snapshot.online && !snapshot.paired);
        let mut popover = Popover::new(snapshot, Devices::default(), Platform::Linux, true, now);
        let requests = tray.handle(
            &mut popover,
            vec![
                Effect::Apply(Action::SendMic(true)),
                Effect::PairCode("123456".into()),
                Effect::Copy("123456".into()),
                Effect::Close,
            ],
            now,
        );
        assert!(tray.engine.settings().send_mic);
        assert!(popover.snapshot.send_mic);
        assert!(popover.error.as_deref().is_some_and(|error| error.contains("123456")));
        assert_eq!(requests, vec![Request::Copy("123456".into()), Request::Close]);
        assert_eq!(tray.handle(&mut popover, vec![Effect::Quit], now), vec![Request::Quit]);
        tray.stop();
    }
}
