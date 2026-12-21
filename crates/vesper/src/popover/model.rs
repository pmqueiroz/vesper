use super::scene::{Rect, Scene};
use crate::bridge::Levels;
use crate::tray::Action;
use audio::Device;
use std::time::{Duration, Instant};

pub const SWITCH_TIME: Duration = Duration::from_millis(120);
pub const SLIDE_TIME: Duration = Duration::from_millis(160);
pub const OPEN_TIME: Duration = Duration::from_millis(120);
pub const METER_FRAME: Duration = Duration::from_millis(66);
pub const COPIED_TIME: Duration = Duration::from_millis(1500);
const METER_RELEASE: f32 = 0.82;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerEntry {
    pub id: u64,
    pub name: String,
    pub addr: String,
    pub code: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub own_code: String,
    pub online: bool,
    pub paired: bool,
    pub paired_id: Option<u64>,
    pub peer_name: Option<String>,
    pub peer_addr: Option<String>,
    pub latency: Option<Duration>,
    pub levels: Levels,
    pub send_system: bool,
    pub send_mic: bool,
    pub autostart: bool,
    pub output: Option<String>,
    pub input: Option<String>,
    pub mic_output: Option<String>,
    pub peers: Vec<PeerEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Devices {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    Peer,
    Output,
    Input,
    MicOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Main,
    Pick(Picker),
    Code,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    System,
    Mic,
    Login,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Nav(Picker),
    EnterCode,
    Switch(Toggle),
    Quit,
    Back,
    Item(usize),
    CopyCode,
    Submit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

impl Platform {
    pub const fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    pub fn quit_shortcut(self) -> &'static str {
        match self {
            Platform::Mac => "⌘Q",
            Platform::Windows => "Alt+F4",
            Platform::Linux => "Ctrl+Q",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Tab,
    BackTab,
    Enter,
    Space,
    Escape,
    Backspace,
    Quit,
    Char(char),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Move(f32, f32),
    Leave,
    Press(f32, f32),
    Release(f32, f32),
    Scroll(f32),
    Key(Key),
    Paste(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Apply(Action),
    PairCode(String),
    Copy(String),
    LoadDevices,
    Close,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub sub: Option<String>,
    pub selected: bool,
    pub action: Action,
}

#[derive(Debug, Clone, Copy)]
pub struct Anim {
    from: f32,
    to: f32,
    start: Option<Instant>,
    length: Duration,
}

impl Anim {
    pub fn at(value: f32, length: Duration) -> Anim {
        Anim {
            from: value,
            to: value,
            start: None,
            length,
        }
    }

    pub fn go(&mut self, to: f32, now: Instant, animate: bool) {
        if self.to == to {
            return;
        }
        self.from = if animate { self.value(now) } else { to };
        self.to = to;
        self.start = animate.then_some(now);
    }

    pub fn value(&self, now: Instant) -> f32 {
        let Some(start) = self.start else { return self.to };
        let t = (now.saturating_duration_since(start).as_secs_f32() / self.length.as_secs_f32()).min(1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        self.from + (self.to - self.from) * eased
    }

    pub fn running(&self, now: Instant) -> bool {
        self.start
            .is_some_and(|start| now.saturating_duration_since(start) < self.length)
    }
}

pub struct Popover {
    pub snapshot: Snapshot,
    pub devices: Devices,
    pub view: View,
    pub focus: Option<usize>,
    pub keyboard: bool,
    pub hover: Option<Target>,
    pub pressed: Option<Target>,
    pub entry: String,
    pub error: Option<String>,
    pub scroll: f32,
    pub switches: [Anim; 3],
    pub slide: Anim,
    pub opened: Anim,
    pub meters: (f32, f32),
    pub copied: Option<Instant>,
    pub reduce_motion: bool,
    pub platform: Platform,
    pub scene: Scene,
}

pub fn switch_index(toggle: Toggle) -> usize {
    match toggle {
        Toggle::System => 0,
        Toggle::Mic => 1,
        Toggle::Login => 2,
    }
}

fn on(flag: bool) -> f32 {
    if flag { 1.0 } else { 0.0 }
}

pub fn device_name(devices: &[Device], id: &Option<String>, default: &str) -> String {
    match id {
        None => default.into(),
        Some(id) => devices
            .iter()
            .find(|device| &device.id == id)
            .map_or_else(|| id.clone(), |device| device.name.clone()),
    }
}

pub const DEFAULT_OUTPUT: &str = "System default";
pub const DEFAULT_INPUT: &str = "System default";
pub const DEFAULT_MIC_OUTPUT: &str = "Vesper Microphone";

fn device_choices(
    devices: &[Device],
    chosen: &Option<String>,
    default: &str,
    make: fn(Option<String>) -> Action,
) -> Vec<Choice> {
    let mut choices = vec![Choice {
        label: default.into(),
        sub: None,
        selected: chosen.is_none(),
        action: make(None),
    }];
    choices.extend(devices.iter().map(|device| Choice {
        label: device.name.clone(),
        sub: None,
        selected: chosen.as_deref() == Some(device.id.as_str()),
        action: make(Some(device.id.clone())),
    }));
    choices
}

impl Popover {
    pub fn new(snapshot: Snapshot, devices: Devices, platform: Platform, reduce_motion: bool, now: Instant) -> Popover {
        let switches = [
            Anim::at(on(snapshot.send_system), SWITCH_TIME),
            Anim::at(on(snapshot.send_mic), SWITCH_TIME),
            Anim::at(on(snapshot.autostart), SWITCH_TIME),
        ];
        let mut opened = Anim::at(0.0, OPEN_TIME);
        opened.go(1.0, now, !reduce_motion);
        Popover {
            meters: (snapshot.levels.out, snapshot.levels.input),
            snapshot,
            devices,
            view: View::Main,
            focus: None,
            keyboard: false,
            hover: None,
            pressed: None,
            entry: String::new(),
            error: None,
            scroll: 0.0,
            switches,
            slide: Anim::at(1.0, SLIDE_TIME),
            opened,
            copied: None,
            reduce_motion,
            platform,
            scene: Scene::default(),
        }
    }

    pub fn update(&mut self, snapshot: Snapshot, now: Instant) {
        let animate = !self.reduce_motion;
        self.switches[0].go(on(snapshot.send_system), now, animate);
        self.switches[1].go(on(snapshot.send_mic), now, animate);
        self.switches[2].go(on(snapshot.autostart), now, animate);
        self.meters = (
            snapshot.levels.out.max(self.meters.0 * METER_RELEASE),
            snapshot.levels.input.max(self.meters.1 * METER_RELEASE),
        );
        self.snapshot = snapshot;
    }

    pub fn choices(&self, picker: Picker) -> Vec<Choice> {
        let snapshot = &self.snapshot;
        match picker {
            Picker::Peer => {
                let mut choices: Vec<Choice> = snapshot
                    .peers
                    .iter()
                    .map(|peer| Choice {
                        label: peer.name.clone(),
                        sub: Some(format!("{} · {}", peer.addr, crate::code::spaced(&peer.code))),
                        selected: snapshot.paired_id == Some(peer.id),
                        action: Action::Pair(peer.id),
                    })
                    .collect();
                if snapshot.paired {
                    choices.push(Choice {
                        label: "Unpair".into(),
                        sub: snapshot.peer_name.clone(),
                        selected: false,
                        action: Action::Unpair,
                    });
                }
                choices
            }
            Picker::Output => device_choices(&self.devices.outputs, &snapshot.output, DEFAULT_OUTPUT, Action::Output),
            Picker::Input => device_choices(&self.devices.inputs, &snapshot.input, DEFAULT_INPUT, Action::Input),
            Picker::MicOutput => device_choices(
                &self.devices.outputs,
                &snapshot.mic_output,
                DEFAULT_MIC_OUTPUT,
                Action::MicOutput,
            ),
        }
    }

    pub fn needs_frame(&self, now: Instant) -> Option<Duration> {
        let animating = self.switches.iter().any(|anim| anim.running(now))
            || self.slide.running(now)
            || self.opened.running(now)
            || self
                .copied
                .is_some_and(|at| now.saturating_duration_since(at) < COPIED_TIME);
        if animating {
            Some(Duration::from_millis(16))
        } else if self.view == View::Main && self.snapshot.online {
            Some(METER_FRAME)
        } else {
            None
        }
    }

    fn navigate(&mut self, view: View, now: Instant) -> Vec<Effect> {
        let forward = view != View::Main;
        self.view = view;
        self.focus = self.keyboard.then_some(0);
        self.scroll = 0.0;
        self.error = None;
        self.hover = None;
        self.slide = Anim::at(if forward { -1.0 } else { 1.0 }, SLIDE_TIME);
        self.slide.go(0.0, now, !self.reduce_motion);
        if view == View::Code {
            self.entry.clear();
        }
        match view {
            View::Pick(Picker::Output | Picker::Input | Picker::MicOutput) => vec![Effect::LoadDevices],
            _ => Vec::new(),
        }
    }

    pub fn code_failed(&mut self, message: String) {
        self.error = Some(message);
    }

    pub fn code_paired(&mut self, now: Instant) {
        self.navigate(View::Main, now);
    }

    fn activate(&mut self, target: Target, now: Instant) -> Vec<Effect> {
        let snapshot = &mut self.snapshot;
        match target {
            Target::Nav(picker) => self.navigate(View::Pick(picker), now),
            Target::EnterCode => self.navigate(View::Code, now),
            Target::Back => self.navigate(View::Main, now),
            Target::Switch(Toggle::System) => {
                snapshot.send_system = !snapshot.send_system;
                vec![Effect::Apply(Action::SendSystem(snapshot.send_system))]
            }
            Target::Switch(Toggle::Mic) => {
                snapshot.send_mic = !snapshot.send_mic;
                vec![Effect::Apply(Action::SendMic(snapshot.send_mic))]
            }
            Target::Switch(Toggle::Login) => {
                snapshot.autostart = !snapshot.autostart;
                vec![Effect::Apply(Action::Autostart(snapshot.autostart))]
            }
            Target::Quit => vec![Effect::Quit],
            Target::CopyCode => {
                self.copied = Some(now);
                vec![Effect::Copy(snapshot.own_code.clone())]
            }
            Target::Submit => vec![Effect::PairCode(self.entry.clone())],
            Target::Item(index) => {
                let View::Pick(picker) = self.view else {
                    return Vec::new();
                };
                let Some(choice) = self.choices(picker).into_iter().nth(index) else {
                    return Vec::new();
                };
                let mut effects = self.navigate(View::Main, now);
                effects.insert(0, Effect::Apply(choice.action));
                effects
            }
        }
    }

    fn target_at(&self, x: f32, y: f32) -> Option<Target> {
        self.scene
            .hits
            .iter()
            .find(|hit| hit.rect.contains(x, y))
            .map(|hit| hit.target)
    }

    fn focused(&self) -> Option<Target> {
        self.focus
            .and_then(|index| self.scene.focusable().nth(index))
            .map(|hit| hit.target)
    }

    fn move_focus(&mut self, step: isize) {
        let count = self.scene.focusable().count() as isize;
        if count == 0 {
            return;
        }
        let next = match self.focus {
            None if step > 0 => 0,
            None => count - 1,
            Some(index) => (index as isize + step).rem_euclid(count),
        };
        self.focus = Some(next as usize);
    }

    fn type_code(&mut self, text: &str) {
        for c in text.chars().filter(|c| c.is_ascii_digit()) {
            if self.entry.len() < crate::code::LEN {
                self.entry.push(c);
            }
        }
        self.error = None;
    }

    pub fn input(&mut self, input: Input, now: Instant) -> Vec<Effect> {
        match input {
            Input::Move(x, y) => {
                self.keyboard = false;
                self.hover = self.target_at(x, y);
                Vec::new()
            }
            Input::Leave => {
                self.hover = None;
                self.pressed = None;
                Vec::new()
            }
            Input::Press(x, y) => {
                self.keyboard = false;
                self.pressed = self.target_at(x, y);
                Vec::new()
            }
            Input::Release(x, y) => {
                let pressed = self.pressed.take();
                match self.target_at(x, y) {
                    Some(target) if pressed == Some(target) => self.activate(target, now),
                    _ => Vec::new(),
                }
            }
            Input::Scroll(delta) => {
                self.scroll = (self.scroll + delta).clamp(0.0, self.scene.scroll_limit);
                Vec::new()
            }
            Input::Paste(text) => {
                if self.view == View::Code {
                    self.type_code(&text);
                }
                Vec::new()
            }
            Input::Key(key) => self.key(key, now),
        }
    }

    fn key(&mut self, key: Key, now: Instant) -> Vec<Effect> {
        self.keyboard = true;
        match key {
            Key::Escape => vec![Effect::Close],
            Key::Quit => vec![Effect::Quit],
            Key::Down | Key::Tab => {
                self.move_focus(1);
                Vec::new()
            }
            Key::Up | Key::BackTab => {
                self.move_focus(-1);
                Vec::new()
            }
            Key::Right => match self.focused() {
                Some(target @ (Target::Nav(_) | Target::EnterCode)) => self.activate(target, now),
                _ => Vec::new(),
            },
            Key::Left if self.view != View::Main && (self.view != View::Code || self.entry.is_empty()) => {
                self.navigate(View::Main, now)
            }
            Key::Backspace if self.view == View::Code => {
                self.entry.pop();
                self.error = None;
                Vec::new()
            }
            Key::Backspace if self.view != View::Main => self.navigate(View::Main, now),
            Key::Enter if self.view == View::Code && self.focused().is_none_or(|target| target != Target::Back) => {
                vec![Effect::PairCode(self.entry.clone())]
            }
            Key::Enter | Key::Space => match self.focused() {
                Some(target) => self.activate(target, now),
                None => Vec::new(),
            },
            Key::Char(c) if self.view == View::Code => {
                self.type_code(&c.to_string());
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub fn focus_rect(&self) -> Option<Rect> {
        if !self.keyboard {
            return None;
        }
        self.focus
            .and_then(|index| self.scene.focusable().nth(index))
            .map(|hit| hit.rect)
    }
}
