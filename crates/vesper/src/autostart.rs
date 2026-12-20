use std::io;

pub fn set(_enable: bool, _headless: bool) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "autostart is not available yet",
    ))
}
