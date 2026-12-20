mod activate;
mod com;
mod wasapi;

use crate::{AudioBackend, CaptureStream, PlaybackStream, Sink, Source, unsupported};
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
        match source {
            Source::Mic => Ok(Box::new(WasapiCapture::open(Endpoint::Microphone)?)),
            Source::System => Ok(Box::new(WasapiCapture::open(Endpoint::SpeakerLoopback)?)),
        }
    }

    fn open_playback(&mut self, sink: Sink) -> io::Result<Box<dyn PlaybackStream>> {
        match sink {
            Sink::Speaker => Ok(Box::new(WasapiPlayback::open()?)),
            Sink::VirtualMic => Err(unsupported(sink)),
        }
    }
}
