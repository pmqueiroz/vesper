use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};

pub const DEFAULT_PORT: u16 = 47_000;
pub const DEFAULT_JITTER_FRAMES: usize = 3;

pub const USAGE: &str = "\
vesper: full-duplex LAN audio bridge

USAGE:
    vesper --peer <host:port> [--bind <port|ip:port>] [options]

OPTIONS:
    --peer <host:port>     the other vesper instance
    --bind <port|ip:port>  local UDP port or address [default: 47000]
    --jitter <frames>      playout buffer depth in 20 ms frames, 1-32 [default: 3]
    --no-system            do not send local system audio
    --no-mic               do not send the local microphone
    -h, --help             print this help
    -V, --version          print the version
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub peer: SocketAddr,
    pub bind: SocketAddr,
    pub jitter_frames: usize,
    pub send_system: bool,
    pub send_mic: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Run(Config),
    Help,
    Version,
}

fn resolve(value: &str) -> Result<SocketAddr, String> {
    value
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve peer '{value}': {e}"))?
        .next()
        .ok_or_else(|| format!("peer '{value}' resolved to no address"))
}

fn parse_bind(value: &str, peer: SocketAddr) -> Result<SocketAddr, String> {
    if let Ok(port) = value.parse::<u16>() {
        let any: IpAddr = if peer.is_ipv6() {
            Ipv6Addr::UNSPECIFIED.into()
        } else {
            Ipv4Addr::UNSPECIFIED.into()
        };
        return Ok(SocketAddr::new(any, port));
    }
    value
        .parse()
        .map_err(|_| format!("invalid --bind '{value}': expected a port or ip:port"))
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut peer = None;
    let mut bind = None;
    let mut jitter_frames = DEFAULT_JITTER_FRAMES;
    let mut send_system = true;
    let mut send_mic = true;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--peer" => peer = Some(value("--peer")?),
            "--bind" => bind = Some(value("--bind")?),
            "--jitter" => {
                let raw = value("--jitter")?;
                jitter_frames = raw
                    .parse()
                    .ok()
                    .filter(|frames| (1..=32).contains(frames))
                    .ok_or_else(|| format!("invalid --jitter '{raw}': expected 1-32"))?;
            }
            "--no-system" => send_system = false,
            "--no-mic" => send_mic = false,
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    let peer = resolve(&peer.ok_or("--peer is required")?)?;
    let bind = match bind {
        Some(raw) => parse_bind(&raw, peer)?,
        None => parse_bind(&DEFAULT_PORT.to_string(), peer)?,
    };
    Ok(Command::Run(Config {
        peer,
        bind,
        jitter_frames,
        send_system,
        send_mic,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<Config, String> {
        match parse(args.iter().map(|s| s.to_string()))? {
            Command::Run(config) => Ok(config),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parses_minimal_invocation_with_defaults() {
        let config = run(&["--peer", "192.168.1.20:47000"]).unwrap();
        assert_eq!(config.peer, "192.168.1.20:47000".parse().unwrap());
        assert_eq!(config.bind, "0.0.0.0:47000".parse().unwrap());
        assert_eq!(config.jitter_frames, DEFAULT_JITTER_FRAMES);
        assert!(config.send_system && config.send_mic);
    }

    #[test]
    fn parses_all_options() {
        let config = run(&[
            "--bind",
            "5000",
            "--peer",
            "10.0.0.2:6000",
            "--jitter",
            "5",
            "--no-system",
            "--no-mic",
        ])
        .unwrap();
        assert_eq!(config.bind, "0.0.0.0:5000".parse().unwrap());
        assert_eq!(config.jitter_frames, 5);
        assert!(!config.send_system && !config.send_mic);
    }

    #[test]
    fn binds_ipv6_any_for_ipv6_peers() {
        let config = run(&["--peer", "[::1]:6000", "--bind", "5000"]).unwrap();
        assert_eq!(config.bind, "[::]:5000".parse().unwrap());
    }

    #[test]
    fn accepts_explicit_bind_address() {
        let config = run(&["--peer", "127.0.0.1:6000", "--bind", "127.0.0.1:5000"]).unwrap();
        assert_eq!(config.bind, "127.0.0.1:5000".parse().unwrap());
    }

    #[test]
    fn reports_errors() {
        assert_eq!(run(&[]).unwrap_err(), "--peer is required");
        assert_eq!(run(&["--peer"]).unwrap_err(), "--peer needs a value");
        assert!(
            run(&["--peer", "127.0.0.1:1", "--jitter", "0"])
                .unwrap_err()
                .contains("1-32")
        );
        assert!(
            run(&["--peer", "127.0.0.1:1", "--bind", "nope"])
                .unwrap_err()
                .contains("--bind")
        );
        assert!(run(&["--frobnicate"]).unwrap_err().contains("unknown"));
    }

    #[test]
    fn help_and_version_short_circuit() {
        assert_eq!(parse(["--peer".into(), "x".into(), "-h".into()]), Ok(Command::Help));
        assert_eq!(parse(["--version".into()]), Ok(Command::Version));
    }
}
