use std::fmt::Write as _;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;

pub const DEFAULT_PORT: u16 = 47_000;
pub const DEFAULT_JITTER_FRAMES: usize = 3;
const FILE_NAME: &str = "vesper.conf";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub id: u64,
    pub name: String,
    pub port: u16,
    pub jitter_frames: usize,
    pub send_system: bool,
    pub send_mic: bool,
    pub peer_id: Option<u64>,
    pub peer_name: Option<String>,
    pub peer_addr: Option<SocketAddr>,
    pub output: Option<String>,
    pub input: Option<String>,
    pub mic_output: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            id: random_id(),
            name: hostname(),
            port: DEFAULT_PORT,
            jitter_frames: DEFAULT_JITTER_FRAMES,
            send_system: true,
            send_mic: true,
            peer_id: None,
            peer_name: None,
            peer_addr: None,
            output: None,
            input: None,
            mic_output: None,
        }
    }
}

pub const KEYS: &[&str] = &[
    "name",
    "port",
    "jitter",
    "send_system",
    "send_mic",
    "peer_id",
    "peer_name",
    "peer_addr",
    "output",
    "input",
    "mic_output",
];

fn parse_bool(value: &str) -> Result<bool, String> {
    match value {
        "true" | "on" | "yes" | "1" => Ok(true),
        "false" | "off" | "no" | "0" => Ok(false),
        other => Err(format!("expected true or false, got '{other}'")),
    }
}

fn optional(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_string())
}

impl Settings {
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let value = value.trim();
        let invalid = |e: &dyn std::fmt::Display| format!("invalid {key} '{value}': {e}");
        match key {
            "id" => self.id = u64::from_str_radix(value, 16).map_err(|e| invalid(&e))?,
            "name" => self.name = value.to_string(),
            "port" => self.port = value.parse().map_err(|e| invalid(&e))?,
            "jitter" => {
                self.jitter_frames = value
                    .parse()
                    .ok()
                    .filter(|frames| (1..=32).contains(frames))
                    .ok_or_else(|| invalid(&"expected 1-32"))?
            }
            "send_system" => self.send_system = parse_bool(value).map_err(|e| invalid(&e))?,
            "send_mic" => self.send_mic = parse_bool(value).map_err(|e| invalid(&e))?,
            "peer_id" => {
                self.peer_id = optional(value)
                    .map(|id| u64::from_str_radix(&id, 16))
                    .transpose()
                    .map_err(|e| invalid(&e))?
            }
            "peer_name" => self.peer_name = optional(value),
            "peer_addr" => {
                self.peer_addr = optional(value)
                    .map(|addr| addr.parse())
                    .transpose()
                    .map_err(|e| invalid(&e))?
            }
            "output" => self.output = optional(value),
            "input" => self.input = optional(value),
            "mic_output" => self.mic_output = optional(value),
            _ => return Err(format!("unknown setting '{key}'")),
        }
        Ok(())
    }

    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=')
                && let Err(err) = settings.set(key.trim(), value)
            {
                eprintln!("vesper: ignoring setting: {err}");
            }
        }
        settings
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        let _ = writeln!(out, "id = {:016x}", self.id);
        let _ = writeln!(out, "name = {}", self.name);
        let _ = writeln!(out, "port = {}", self.port);
        let _ = writeln!(out, "jitter = {}", self.jitter_frames);
        let _ = writeln!(out, "send_system = {}", self.send_system);
        let _ = writeln!(out, "send_mic = {}", self.send_mic);
        let _ = writeln!(
            out,
            "peer_id = {}",
            self.peer_id.map(|id| format!("{id:016x}")).unwrap_or_default()
        );
        let _ = writeln!(out, "peer_name = {}", text(&self.peer_name));
        let _ = writeln!(
            out,
            "peer_addr = {}",
            self.peer_addr.map(|addr| addr.to_string()).unwrap_or_default()
        );
        let _ = writeln!(out, "output = {}", text(&self.output));
        let _ = writeln!(out, "input = {}", text(&self.input));
        let _ = writeln!(out, "mic_output = {}", text(&self.mic_output));
        out
    }

    pub fn load() -> io::Result<Self> {
        let path = path()?;
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(Self::parse(&text)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                let settings = Self::default();
                settings.save()?;
                Ok(settings)
            }
            Err(err) => Err(err),
        }
    }

    pub fn save(&self) -> io::Result<()> {
        let path = path()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let staging = path.with_extension("conf.tmp");
        std::fs::write(&staging, self.render())?;
        std::fs::rename(staging, path)
    }
}

pub fn path() -> io::Result<PathBuf> {
    if let Some(path) = std::env::var_os("VESPER_CONFIG") {
        return Ok(path.into());
    }
    Ok(config_dir()?.join("vesper").join(FILE_NAME))
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn config_dir() -> io::Result<PathBuf> {
    let missing = |name: &str| io::Error::new(io::ErrorKind::NotFound, format!("{name} is not set"));
    if cfg!(windows) {
        env_dir("APPDATA").ok_or_else(|| missing("APPDATA"))
    } else if cfg!(target_os = "macos") {
        Ok(env_dir("HOME")
            .ok_or_else(|| missing("HOME"))?
            .join("Library/Application Support"))
    } else {
        env_dir("XDG_CONFIG_HOME")
            .or_else(|| env_dir("HOME").map(|home| home.join(".config")))
            .ok_or_else(|| missing("HOME"))
    }
}

fn random_id() -> u64 {
    RandomState::new().hash_one(std::time::SystemTime::now())
}

#[cfg(unix)]
fn hostname() -> String {
    unsafe extern "C" {
        fn gethostname(name: *mut std::ffi::c_char, len: usize) -> std::ffi::c_int;
    }
    let mut buf = [0u8; 256];
    if unsafe { gethostname(buf.as_mut_ptr().cast(), buf.len()) } != 0 {
        return "vesper".into();
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let name = String::from_utf8_lossy(&buf[..end]);
    name.strip_suffix(".local").unwrap_or(&name).to_string()
}

#[cfg(windows)]
fn hostname() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "vesper".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_text() {
        let settings = Settings {
            peer_id: Some(0xabc),
            peer_name: Some("studio".into()),
            peer_addr: Some("10.0.0.2:47000".parse().unwrap()),
            output: Some("alsa_output.pci".into()),
            send_mic: false,
            ..Default::default()
        };
        assert_eq!(Settings::parse(&settings.render()), settings);
    }

    #[test]
    fn empty_values_clear_optionals() {
        let mut settings = Settings::default();
        settings.set("output", "speakers").unwrap();
        settings.set("output", "").unwrap();
        assert_eq!(settings.output, None);
    }

    #[test]
    fn rejects_bad_values_and_unknown_keys() {
        let mut settings = Settings::default();
        assert!(settings.set("jitter", "0").unwrap_err().contains("1-32"));
        assert!(settings.set("send_mic", "maybe").is_err());
        assert!(settings.set("peer_addr", "nope").is_err());
        assert!(settings.set("colour", "red").unwrap_err().contains("unknown"));
    }

    #[test]
    fn parse_skips_comments_and_bad_lines() {
        let settings = Settings::parse("# hi\nport = 5000\njitter = 99\ngarbage\nsend_system = off\n");
        assert_eq!(settings.port, 5000);
        assert_eq!(settings.jitter_frames, DEFAULT_JITTER_FRAMES);
        assert!(!settings.send_system);
    }

    #[test]
    fn ids_are_random() {
        assert_ne!(Settings::default().id, Settings::default().id);
    }

    #[test]
    fn honours_config_override() {
        let dir = std::env::temp_dir().join(format!("vesper-settings-{}", std::process::id()));
        let file = dir.join("nested").join("v.conf");
        unsafe { std::env::set_var("VESPER_CONFIG", &file) };
        let created = Settings::load().unwrap();
        assert!(file.exists());
        let mut changed = created.clone();
        changed.port = 5001;
        changed.save().unwrap();
        assert_eq!(Settings::load().unwrap(), changed);
        unsafe { std::env::remove_var("VESPER_CONFIG") };
        std::fs::remove_dir_all(dir).unwrap();
    }
}
