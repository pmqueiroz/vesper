use crate::cli::{self, Command, Overrides};
use crate::discovery::{self, Seen};
use crate::engine::Engine;
use crate::settings::{self, Settings};
use crate::signal;
use audio::DeviceKind;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;
use std::time::Duration;

pub const POLL: Duration = Duration::from_millis(200);
const PROBE_WAIT: Duration = Duration::from_millis(1500);

pub fn main(args: impl IntoIterator<Item = String>) -> ExitCode {
    let command = match cli::parse(args) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("vesper: {message}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };
    match execute(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("vesper: {err}");
            ExitCode::FAILURE
        }
    }
}

fn execute(command: Command) -> io::Result<()> {
    match command {
        Command::Help => print!("{}", cli::USAGE),
        Command::Version => println!("vesper {}", env!("CARGO_PKG_VERSION")),
        Command::Run(overrides) => run(overrides)?,
        Command::Tray => crate::tray::run()?,
        Command::Peers => peers()?,
        Command::Pair(target) => pair(&target)?,
        Command::Unpair => {
            let mut settings = Settings::load()?;
            settings.peer_id = None;
            settings.peer_name = None;
            settings.peer_addr = None;
            settings.save()?;
            println!("unpaired");
        }
        Command::Devices => devices()?,
        Command::Set(key, value) => {
            let mut settings = Settings::load()?;
            if key == "id" {
                return Err(io::Error::other("id is generated and cannot be set"));
            }
            settings.set(&key, &value).map_err(io::Error::other)?;
            settings.save()?;
            println!("{key} = {value}");
        }
        Command::Config => {
            let settings = Settings::load()?;
            println!("# {}", settings::path()?.display());
            print!("{}", settings.render());
        }
        Command::Autostart { enable, headless } => crate::autostart::set(enable, headless)?,
    }
    Ok(())
}

pub fn start_engine(overrides: &Overrides) -> io::Result<Engine> {
    let mut settings = Settings::load()?;
    if let Some(peer) = overrides.peer {
        settings.peer_id = None;
        settings.peer_name = None;
        settings.peer_addr = Some(peer);
    }
    settings.port = overrides.port.unwrap_or(settings.port);
    settings.jitter_frames = overrides.jitter_frames.unwrap_or(settings.jitter_frames);
    settings.send_system &= !overrides.no_system;
    settings.send_mic &= !overrides.no_mic;
    Engine::start(settings, overrides.is_empty(), audio::platform_backend)
}

fn describe_peer(engine: &Engine) -> String {
    let status = engine.status();
    match (status.peer_name, status.peer_addr) {
        (Some(name), Some(addr)) => format!("{name} ({addr})"),
        (None, Some(addr)) => addr.to_string(),
        _ => "no peer yet: run `vesper pair <name>` or pick one in the tray".into(),
    }
}

fn run(overrides: Overrides) -> io::Result<()> {
    let mut engine = start_engine(&overrides)?;
    signal::install();
    eprintln!(
        "vesper: {} on UDP {} <-> {} (Ctrl-C to stop, twice to force)",
        engine.settings().name,
        engine.settings().port,
        describe_peer(&engine)
    );
    while !signal::interrupted() {
        if let Err(err) = engine.poll() {
            eprintln!("vesper: {err}");
        }
        std::thread::sleep(POLL);
    }
    eprintln!("vesper: stopping");
    engine.stop();
    Ok(())
}

fn probe(settings: &Settings) -> io::Result<Vec<Seen>> {
    let targets = [
        discovery::broadcast(settings.port),
        SocketAddr::new(Ipv4Addr::LOCALHOST.into(), settings.port),
    ];
    let mut found = discovery::probe(&targets, settings.id, PROBE_WAIT)?;
    found.retain(|seen| seen.id != settings.id);
    Ok(found)
}

fn peers() -> io::Result<()> {
    let settings = Settings::load()?;
    let found = probe(&settings)?;
    println!(
        "this machine: {} code {}",
        settings.name,
        crate::code::spaced(&crate::code::of(settings.id))
    );
    if found.is_empty() {
        println!(
            "no peers found on UDP {} (is vesper running on the other machine?)",
            settings.port
        );
    }
    for seen in found {
        let paired = if settings.peer_id == Some(seen.id) {
            "  (paired)"
        } else {
            ""
        };
        println!(
            "{:<24} {}  {:016x}  {}{paired}",
            seen.name,
            crate::code::spaced(&crate::code::of(seen.id)),
            seen.id,
            seen.addr
        );
    }
    Ok(())
}

fn matches(seen: &Seen, target: &str) -> bool {
    seen.name.eq_ignore_ascii_case(target)
        || crate::code::matches(seen.id, target)
        || (target.len() >= 4 && format!("{:016x}", seen.id).starts_with(&target.to_ascii_lowercase()))
}

fn pair(target: &str) -> io::Result<()> {
    let mut settings = Settings::load()?;
    let found = probe(&settings)?;
    let mut hits: Vec<_> = found.iter().filter(|seen| matches(seen, target)).collect();
    match hits.len() {
        1 => {
            let seen = hits.remove(0);
            settings.peer_id = Some(seen.id);
            settings.peer_name = Some(seen.name.clone());
            settings.peer_addr = Some(seen.addr);
            println!("paired with {} ({})", seen.name, seen.addr);
        }
        0 => {
            let host = if target.contains(':') {
                target.to_string()
            } else {
                format!("{target}:{}", settings.port)
            };
            let addr = cli::resolve(&host).map_err(|_| {
                io::Error::other(format!(
                    "no peer named '{target}' answered, and it is not a host address"
                ))
            })?;
            settings.peer_id = None;
            settings.peer_name = None;
            settings.peer_addr = Some(addr);
            println!("paired with {addr}; it is identified once it answers");
        }
        _ => {
            return Err(io::Error::other(format!(
                "'{target}' matches several peers; use its id"
            )));
        }
    }
    settings.save()
}

fn devices() -> io::Result<()> {
    let settings = Settings::load()?;
    for (kind, title, keys, chosen) in [
        (
            DeviceKind::Output,
            "OUTPUT DEVICES",
            "output, mic_output",
            [&settings.output, &settings.mic_output],
        ),
        (DeviceKind::Input, "INPUT DEVICES", "input", [&settings.input, &None]),
    ] {
        println!("{title} (settings: {keys})");
        for device in audio::list_devices(kind)? {
            let mark = if chosen.iter().any(|c| c.as_deref() == Some(device.id.as_str())) {
                "*"
            } else {
                " "
            };
            println!("  {mark} {}\n      {}", device.name, device.id);
        }
    }
    Ok(())
}
