mod activate;
mod com;
mod wasapi;

use crate::ring::{RingPlayback, attach_driver_ring};
use crate::{AudioBackend, CaptureStream, PlaybackStream, Sink, Source};
use shm::devices::{MIC_RING, RING_CAPACITY};
use std::io;
use wasapi::{Endpoint, WasapiCapture, WasapiPlayback};

pub struct WasapiBackend;

impl WasapiBackend {
    pub fn new() -> io::Result<Self> {
        com::initialize()?;
        Ok(Self)
    }
}

impl AudioBackend for WasapiBackend {
    fn open_capture(&mut self, source: Source) -> io::Result<Box<dyn CaptureStream>> {
        let endpoint = match source {
            Source::Mic => Endpoint::Microphone,
            Source::System => Endpoint::SpeakerLoopback,
        };
        Ok(Box::new(WasapiCapture::open(endpoint)?))
    }

    fn open_playback(&mut self, sink: Sink) -> io::Result<Box<dyn PlaybackStream>> {
        match sink {
            Sink::Speaker => Ok(Box::new(WasapiPlayback::open()?)),
            Sink::VirtualMic => Ok(Box::new(RingPlayback::new(attach_driver_ring(
                MIC_RING,
                RING_CAPACITY,
            )?)?)),
        }
    }
}
