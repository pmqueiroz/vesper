mod dl;
mod modules;
mod simple;

use crate::{AudioBackend, CaptureStream, PlaybackStream, Sink, Source};
use modules::{MIC_FEED_SINK, SPEAKER_SINK, VirtualDevices};
use simple::{Direction, SimpleStream};
use std::io;

pub struct PulseBackend {
    _devices: VirtualDevices,
}

impl PulseBackend {
    pub fn new() -> io::Result<Self> {
        simple::SimpleApi::get()?;
        Ok(Self {
            _devices: VirtualDevices::create()?,
        })
    }
}

impl AudioBackend for PulseBackend {
    fn open_capture(&mut self, source: Source) -> io::Result<Box<dyn CaptureStream>> {
        let stream = match source {
            Source::System => SimpleStream::open(
                Direction::Record,
                Some(&format!("{SPEAKER_SINK}.monitor")),
                "System Audio",
            )?,
            Source::Mic => SimpleStream::open(Direction::Record, None, "Microphone")?,
        };
        Ok(Box::new(stream))
    }

    fn open_playback(&mut self, sink: Sink) -> io::Result<Box<dyn PlaybackStream>> {
        let stream = match sink {
            Sink::Speaker => SimpleStream::open(Direction::Playback, None, "Peer System Audio")?,
            Sink::VirtualMic => SimpleStream::open(Direction::Playback, Some(MIC_FEED_SINK), "Peer Microphone")?,
        };
        Ok(Box::new(stream))
    }
}
