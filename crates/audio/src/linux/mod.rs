pub mod dl;
mod modules;
mod simple;

use crate::{AudioBackend, CaptureStream, Device, DeviceKind, PlaybackStream, Selection, Sink, Source};
use modules::{MIC_FEED_SINK, SPEAKER_SINK, VirtualDevices, is_virtual};
use simple::{Direction, SimpleStream};
use std::io;

pub struct PulseBackend {
    devices: VirtualDevices,
    selection: Selection,
}

fn physical<'a>(chosen: &'a Option<String>, default: &'a Option<String>, kind: &str) -> io::Result<&'a str> {
    let refused = || {
        io::Error::other(format!(
            "no physical {kind} (Vesper devices and monitors are refused to avoid a feedback loop)"
        ))
    };
    match chosen.as_deref() {
        Some(device) if is_virtual(device) || device.ends_with(".monitor") => Err(refused()),
        Some(device) => Ok(device),
        None => default.as_deref().ok_or_else(refused),
    }
}

pub fn list_devices(kind: DeviceKind) -> io::Result<Vec<Device>> {
    VirtualDevices::open()?.list(kind)
}

impl PulseBackend {
    pub fn new() -> io::Result<Self> {
        simple::SimpleApi::get()?;
        Ok(Self {
            devices: VirtualDevices::create()?,
            selection: Selection::default(),
        })
    }
}

impl AudioBackend for PulseBackend {
    fn devices(&mut self, kind: DeviceKind) -> io::Result<Vec<Device>> {
        self.devices.list(kind)
    }

    fn select(&mut self, selection: Selection) {
        self.selection = selection;
    }

    fn open_capture(&mut self, source: Source) -> io::Result<Box<dyn CaptureStream>> {
        let stream = match source {
            Source::System => SimpleStream::open(
                Direction::Record,
                Some(&format!("{SPEAKER_SINK}.monitor")),
                "System Audio",
            )?,
            Source::Mic => SimpleStream::open(
                Direction::Record,
                Some(physical(&self.selection.input, &self.devices.physical.source, "input")?),
                "Microphone",
            )?,
        };
        Ok(Box::new(stream))
    }

    fn open_playback(&mut self, sink: Sink) -> io::Result<Box<dyn PlaybackStream>> {
        let stream = match sink {
            Sink::Speaker => SimpleStream::open(
                Direction::Playback,
                Some(physical(&self.selection.output, &self.devices.physical.sink, "output")?),
                "Peer System Audio",
            )?,
            Sink::VirtualMic => {
                let chosen = &self.selection.mic_output;
                let target = match chosen {
                    Some(_) => physical(chosen, chosen, "mic output")?,
                    None => MIC_FEED_SINK,
                };
                SimpleStream::open(Direction::Playback, Some(target), "Peer Microphone")?
            }
        };
        Ok(Box::new(stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_prefers_choice_and_refuses_loops() {
        let default = Some("alsa_output.pci".to_string());
        assert_eq!(physical(&None, &default, "output").unwrap(), "alsa_output.pci");
        assert_eq!(physical(&Some("usb".into()), &default, "output").unwrap(), "usb");
        assert!(physical(&Some("vesper_speaker".into()), &default, "output").is_err());
        assert!(physical(&Some("alsa_input.monitor".into()), &default, "input").is_err());
        assert!(physical(&None, &None, "output").is_err());
    }
}
