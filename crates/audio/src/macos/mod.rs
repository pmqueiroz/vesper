mod ffi;
mod queue;

use crate::ring::{RingCapture, RingPlayback, attach_driver_ring};
use crate::{AudioBackend, CaptureStream, PlaybackStream, Sink, Source};
use ffi::{
    CFString, DEFAULT_INPUT_DEVICE, DEFAULT_OUTPUT_DEVICE, DEFAULT_SYSTEM_OUTPUT_DEVICE, default_device, device_uid,
};
use queue::{QueueCapture, QueuePlayback};
use shm::devices::{MIC_DEVICE_UID, MIC_RING, RING_CAPACITY, SPEAKER_DEVICE_UID, SPEAKER_RING};
use std::io;

pub struct CoreAudioBackend;

impl CoreAudioBackend {
    pub fn new() -> io::Result<Self> {
        Ok(Self)
    }
}

fn physical_output() -> io::Result<CFString> {
    let uid = device_uid(default_device(DEFAULT_OUTPUT_DEVICE)?)?;
    if uid.to_string_lossy() != SPEAKER_DEVICE_UID {
        return Ok(uid);
    }
    device_uid(default_device(DEFAULT_SYSTEM_OUTPUT_DEVICE)?)
}

fn physical_input() -> io::Result<CFString> {
    let uid = device_uid(default_device(DEFAULT_INPUT_DEVICE)?)?;
    if uid.to_string_lossy() == MIC_DEVICE_UID {
        return Err(io::Error::other(
            "default input is Vesper Microphone; sending it would loop the peer's mic back, choose a physical mic",
        ));
    }
    Ok(uid)
}

impl AudioBackend for CoreAudioBackend {
    fn open_capture(&mut self, source: Source) -> io::Result<Box<dyn CaptureStream>> {
        match source {
            Source::System => Ok(Box::new(RingCapture::new(attach_driver_ring(
                SPEAKER_RING,
                RING_CAPACITY,
            )?)?)),
            Source::Mic => Ok(Box::new(QueueCapture::open(&physical_input()?)?)),
        }
    }

    fn open_playback(&mut self, sink: Sink) -> io::Result<Box<dyn PlaybackStream>> {
        match sink {
            Sink::Speaker => Ok(Box::new(QueuePlayback::open(&physical_output()?)?)),
            Sink::VirtualMic => Ok(Box::new(RingPlayback::new(attach_driver_ring(
                MIC_RING,
                RING_CAPACITY,
            )?)?)),
        }
    }
}
