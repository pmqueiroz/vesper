#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod memory;
pub mod ring;
#[cfg(windows)]
pub mod windows;

use std::io;

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
pub const FRAME_SAMPLES: usize = 960;
pub const FRAME_LEN: usize = FRAME_SAMPLES * CHANNELS;
pub const FRAME_DURATION: std::time::Duration = std::time::Duration::from_millis(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    System,
    Mic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sink {
    Speaker,
    VirtualMic,
}

pub trait CaptureStream: Send {
    fn read_frame(&mut self, frame: &mut [f32; FRAME_LEN]) -> io::Result<()>;
}

pub trait PlaybackStream: Send {
    fn write_frame(&mut self, frame: &[f32; FRAME_LEN]) -> io::Result<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceKind {
    Output,
    Input,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub output: Option<String>,
    pub input: Option<String>,
    pub mic_output: Option<String>,
}

pub trait AudioBackend {
    fn devices(&mut self, _kind: DeviceKind) -> io::Result<Vec<Device>> {
        Ok(Vec::new())
    }
    fn select(&mut self, _selection: Selection) {}
    fn open_capture(&mut self, source: Source) -> io::Result<Box<dyn CaptureStream>>;
    fn open_playback(&mut self, sink: Sink) -> io::Result<Box<dyn PlaybackStream>>;
}

pub fn list_devices(kind: DeviceKind) -> io::Result<Vec<Device>> {
    #[cfg(target_os = "linux")]
    return linux::list_devices(kind);
    #[cfg(target_os = "macos")]
    return macos::list_devices(kind);
    #[cfg(windows)]
    return windows::list_devices(kind);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    return Ok(Vec::new());
}

pub fn platform_backend() -> io::Result<Box<dyn AudioBackend>> {
    #[cfg(target_os = "linux")]
    return Ok(Box::new(linux::PulseBackend::new()?));
    #[cfg(target_os = "macos")]
    return Ok(Box::new(macos::CoreAudioBackend::new()?));
    #[cfg(windows)]
    return Ok(Box::new(windows::WasapiBackend::new()?));
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    return Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "no audio backend for this platform",
    ));
}
