mod activate;
mod com;
mod devices;
mod wasapi;

use crate::ring::{RingPlayback, attach_driver_ring};
use crate::{AudioBackend, CaptureStream, Device, DeviceKind, PlaybackStream, Selection, Sink, Source};
use shm::devices::{MIC_RING, RING_CAPACITY};
use std::io;
use wasapi::{Endpoint, WasapiCapture, WasapiPlayback};

pub fn list_devices(kind: DeviceKind) -> io::Result<Vec<Device>> {
    com::initialize()?;
    devices::list(kind)
}

pub struct WasapiBackend {
    selection: Selection,
}

impl WasapiBackend {
    pub fn new() -> io::Result<Self> {
        com::initialize()?;
        Ok(Self {
            selection: Selection::default(),
        })
    }
}

impl AudioBackend for WasapiBackend {
    fn devices(&mut self, kind: DeviceKind) -> io::Result<Vec<Device>> {
        list_devices(kind)
    }

    fn select(&mut self, selection: Selection) {
        self.selection = selection;
    }

    fn open_capture(&mut self, source: Source) -> io::Result<Box<dyn CaptureStream>> {
        com::initialize()?;
        let capture = match source {
            Source::Mic => WasapiCapture::open(Endpoint::Microphone, self.selection.input.as_deref())?,
            Source::System => WasapiCapture::open(Endpoint::SpeakerLoopback, None)?,
        };
        Ok(Box::new(capture))
    }

    fn open_playback(&mut self, sink: Sink) -> io::Result<Box<dyn PlaybackStream>> {
        com::initialize()?;
        match sink {
            Sink::Speaker => Ok(Box::new(WasapiPlayback::open(self.selection.output.as_deref())?)),
            Sink::VirtualMic if self.selection.mic_output.is_some() => {
                Ok(Box::new(WasapiPlayback::open(self.selection.mic_output.as_deref())?))
            }
            Sink::VirtualMic => Ok(Box::new(RingPlayback::new(attach_driver_ring(
                MIC_RING,
                RING_CAPACITY,
            )?)?)),
        }
    }
}
