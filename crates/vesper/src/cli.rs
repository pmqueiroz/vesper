use std::net::{SocketAddr, ToSocketAddrs};

pub const USAGE: &str = "\
vesper: full-duplex LAN audio bridge

USAGE:
    vesper [run] [options]       run the bridge in the foreground
    vesper tray                  run the bridge with a tray icon
    vesper peers                 list vesper instances on the LAN
    vesper pair <name|code|host> pair with a peer (remembered across restarts)
    vesper unpair                forget the paired peer
    vesper devices               list audio devices usable for output, input, mic_output
    vesper set <key> <value>     change a setting (an empty value resets it)
    vesper config                print the settings file
    vesper autostart <on|off> [--headless]
                                 start at login (tray, or the bare bridge with --headless)

RUN OPTIONS (override the settings file for this run only):
    --peer <host:port>     talk to this address instead of the paired peer
    --bind <port>          local UDP port [default: 47000]
    --jitter <frames>      playout buffer depth in 20 ms frames, 1-32 [default: 3]
    --no-system            do not send local system audio
    --no-mic               do not send the local microphone

    -h, --help             print this help
    -V, --version          print the version

SETTINGS: name, port, jitter, send_system, send_mic, peer_id, peer_name, peer_addr,
          output, input, mic_output (device ids from `vesper devices`)
";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overrides {
    pub peer: Option<SocketAddr>,
    pub port: Option<u16>,
    pub jitter_frames: Option<usize>,
    pub no_system: bool,
    pub no_mic: bool,
}

impl Overrides {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Run(Overrides),
    Tray,
    Peers,
    Pair(String),
    Unpair,
    Devices,
    Set(String, String),
    Config,
    Autostart { enable: bool, headless: bool },
    Help,
    Version,
}

pub fn resolve(value: &str) -> Result<SocketAddr, String> {
    value
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve '{value}': {e}"))?
        .find(SocketAddr::is_ipv4)
        .ok_or_else(|| format!("'{value}' has no IPv4 address"))
}

fn parse_port(value: &str) -> Result<u16, String> {
    value
        .parse::<u16>()
        .ok()
        .or_else(|| value.parse::<SocketAddr>().ok().map(|addr| addr.port()))
        .ok_or_else(|| format!("invalid --bind '{value}': expected a port"))
}

fn parse_run(args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut overrides = Overrides::default();
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--peer" => overrides.peer = Some(resolve(&value("--peer")?)?),
            "--bind" => overrides.port = Some(parse_port(&value("--bind")?)?),
            "--jitter" => {
                let raw = value("--jitter")?;
                overrides.jitter_frames = Some(
                    raw.parse()
                        .ok()
                        .filter(|frames| (1..=32).contains(frames))
                        .ok_or_else(|| format!("invalid --jitter '{raw}': expected 1-32"))?,
                );
            }
            "--no-system" => overrides.no_system = true,
            "--no-mic" => overrides.no_mic = true,
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(Command::Run(overrides))
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let args: Vec<String> = args.into_iter().collect();
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Ok(Command::Help);
    }
    if args.iter().any(|arg| arg == "-V" || arg == "--version") {
        return Ok(Command::Version);
    }
    let mut rest = args.iter().skip(1).map(String::as_str);
    let mut one = |what: &str| rest.next().map(str::to_string).ok_or(format!("missing {what}"));
    let command = match args.first().map(String::as_str) {
        None => Command::Run(Overrides::default()),
        Some(flag) if flag.starts_with('-') => return parse_run(args.into_iter()),
        Some("run") => return parse_run(args.into_iter().skip(1)),
        Some("tray") => Command::Tray,
        Some("peers") => Command::Peers,
        Some("pair") => Command::Pair(one("peer to pair with")?),
        Some("unpair") => Command::Unpair,
        Some("devices") => Command::Devices,
        Some("set") => Command::Set(one("setting name")?, one("value").unwrap_or_default()),
        Some("config") => Command::Config,
        Some("autostart") => {
            let enable = match one("on or off")?.as_str() {
                "on" => true,
                "off" => false,
                other => return Err(format!("autostart expects on or off, got '{other}'")),
            };
            let headless = match rest.next() {
                None => false,
                Some("--headless") => true,
                Some(other) => return Err(format!("unknown argument '{other}'")),
            };
            return Ok(Command::Autostart { enable, headless });
        }
        Some(other) => return Err(format!("unknown command '{other}'")),
    };
    match rest.next() {
        Some(extra) => Err(format!("unexpected argument '{extra}'")),
        None => Ok(command),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_strs(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn bare_invocation_runs_from_settings() {
        assert_eq!(parse_strs(&[]), Ok(Command::Run(Overrides::default())));
    }

    #[test]
    fn legacy_flags_still_run() {
        let Ok(Command::Run(overrides)) = parse_strs(&[
            "--peer",
            "10.0.0.2:6000",
            "--bind",
            "5000",
            "--jitter",
            "5",
            "--no-system",
            "--no-mic",
        ]) else {
            panic!("expected run");
        };
        assert_eq!(overrides.peer, Some("10.0.0.2:6000".parse().unwrap()));
        assert_eq!(overrides.port, Some(5000));
        assert_eq!(overrides.jitter_frames, Some(5));
        assert!(overrides.no_system && overrides.no_mic);
        assert!(!overrides.is_empty());
    }

    #[test]
    fn bind_accepts_address_form() {
        let Ok(Command::Run(overrides)) = parse_strs(&["run", "--bind", "0.0.0.0:6001"]) else {
            panic!("expected run");
        };
        assert_eq!(overrides.port, Some(6001));
    }

    #[test]
    fn parses_subcommands() {
        assert_eq!(parse_strs(&["tray"]), Ok(Command::Tray));
        assert_eq!(parse_strs(&["peers"]), Ok(Command::Peers));
        assert_eq!(parse_strs(&["pair", "studio"]), Ok(Command::Pair("studio".into())));
        assert_eq!(parse_strs(&["unpair"]), Ok(Command::Unpair));
        assert_eq!(parse_strs(&["devices"]), Ok(Command::Devices));
        assert_eq!(
            parse_strs(&["set", "output", "usb"]),
            Ok(Command::Set("output".into(), "usb".into()))
        );
        assert_eq!(
            parse_strs(&["set", "output"]),
            Ok(Command::Set("output".into(), "".into()))
        );
        assert_eq!(
            parse_strs(&["autostart", "on", "--headless"]),
            Ok(Command::Autostart {
                enable: true,
                headless: true
            })
        );
    }

    #[test]
    fn reports_errors() {
        assert_eq!(parse_strs(&["--peer"]).unwrap_err(), "--peer needs a value");
        assert!(parse_strs(&["--jitter", "0"]).unwrap_err().contains("1-32"));
        assert!(parse_strs(&["--bind", "nope"]).unwrap_err().contains("--bind"));
        assert!(parse_strs(&["--frobnicate"]).unwrap_err().contains("unknown"));
        assert!(parse_strs(&["frobnicate"]).unwrap_err().contains("unknown command"));
        assert!(parse_strs(&["pair"]).unwrap_err().contains("missing"));
        assert!(parse_strs(&["peers", "x"]).unwrap_err().contains("unexpected"));
        assert!(parse_strs(&["autostart", "maybe"]).is_err());
    }

    #[test]
    fn help_and_version_short_circuit() {
        assert_eq!(parse_strs(&["--peer", "x", "-h"]), Ok(Command::Help));
        assert_eq!(parse_strs(&["pair", "--version"]), Ok(Command::Version));
    }
}
