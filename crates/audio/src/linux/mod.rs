mod dl;
mod simple;

use crate::{AudioBackend, CaptureStream, PlaybackStream, Sink, Source, unsupported};
use simple::{Direction, SimpleStream};
use std::io;

pub struct PulseBackend;

impl PulseBackend {
    pub fn new() -> io::Result<Self> {
        simple::SimpleApi::get()?;
        Ok(Self)
    }
}

impl AudioBackend for PulseBackend {
    fn open_capture(&mut self, source: Source) -> io::Result<Box<dyn CaptureStream>> {
        let stream = match source {
            Source::System => SimpleStream::open(Direction::Record, Some("@DEFAULT_MONITOR@"), "System Audio")?,
            Source::Mic => SimpleStream::open(Direction::Record, None, "Microphone")?,
        };
        Ok(Box::new(stream))
    }

    fn open_playback(&mut self, sink: Sink) -> io::Result<Box<dyn PlaybackStream>> {
        match sink {
            Sink::Speaker => Ok(Box::new(SimpleStream::open(Direction::Playback, None, "Peer System Audio")?)),
            Sink::VirtualMic => Err(unsupported(sink)),
        }
    }
}
