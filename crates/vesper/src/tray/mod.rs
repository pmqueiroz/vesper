#[cfg(any(target_os = "linux", windows))]
mod icon;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use crate::cli::Overrides;
use crate::engine::Engine;
use audio::DeviceKind;
use std::cell::RefCell;
use std::io;
use std::time::Duration;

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
    Quit,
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

    pub fn activate(&mut self, id: usize) -> bool {
        let Some(action) = id.checked_sub(1).and_then(|index| self.actions.get(index)).cloned() else {
            return false;
        };
        let result = match action {
            Action::Quit => return true,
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
}
