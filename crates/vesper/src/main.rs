use std::net::UdpSocket;
use std::process::ExitCode;
use std::time::Duration;
use vesper::bridge::{Bridge, Options, Peer};
use vesper::cli::{self, Command, Config};
use vesper::signal;

fn run(config: &Config) -> std::io::Result<()> {
    let mut backend = audio::platform_backend()?;
    let socket = UdpSocket::bind(config.bind)?;
    signal::install();
    let options = Options {
        jitter_frames: config.jitter_frames,
        send_system: config.send_system,
        send_mic: config.send_mic,
    };
    let bridge = Bridge::start(
        socket,
        options,
        Peer::new(Some(config.peer)),
        Box::new(|_, _| {}),
        backend.as_mut(),
    )?;
    eprintln!(
        "vesper: bridging {} <-> {} (Ctrl-C to stop, twice to force)",
        config.bind, config.peer
    );
    while !signal::interrupted() {
        std::thread::sleep(Duration::from_millis(100));
    }
    eprintln!("vesper: stopping");
    bridge.stop();
    drop(backend);
    Ok(())
}

fn main() -> ExitCode {
    match cli::parse(std::env::args().skip(1)) {
        Ok(Command::Help) => {
            print!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("vesper {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Run(config)) => match run(&config) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("vesper: {err}");
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            eprintln!("vesper: {message}\n\n{}", cli::USAGE);
            ExitCode::from(2)
        }
    }
}
