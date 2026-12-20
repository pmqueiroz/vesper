mod ffi;
mod queue;

use crate::ring::{RingCapture, RingPlayback, attach_driver_ring};
use crate::{AudioBackend, CaptureStream, Device, DeviceKind, PlaybackStream, Selection, Sink, Source};
use ffi::{
    CFString, DEFAULT_INPUT_DEVICE, DEFAULT_OUTPUT_DEVICE, DEFAULT_SYSTEM_OUTPUT_DEVICE, SCOPE_INPUT, SCOPE_OUTPUT,
    all_devices, default_device, device_name, device_uid, has_streams,
};
use queue::{QueueCapture, QueuePlayback};
use shm::devices::{MIC_DEVICE_UID, MIC_RING, RING_CAPACITY, SPEAKER_DEVICE_UID, SPEAKER_RING};
use std::io;

pub struct CoreAudioBackend {
    selection: Selection,
}

impl CoreAudioBackend {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            selection: Selection::default(),
        })
    }
}

fn is_virtual(uid: &str) -> bool {
    uid == SPEAKER_DEVICE_UID || uid == MIC_DEVICE_UID
}

fn chosen(uid: &Option<String>) -> io::Result<Option<CFString>> {
    match uid.as_deref() {
        Some(uid) if is_virtual(uid) => Err(io::Error::other(
            "a Vesper device cannot be chosen here: it would loop audio back to the peer",
        )),
        Some(uid) => Ok(Some(CFString::new(uid)?)),
        None => Ok(None),
    }
}

pub fn list_devices(kind: DeviceKind) -> io::Result<Vec<Device>> {
    let scope = match kind {
        DeviceKind::Output => SCOPE_OUTPUT,
        DeviceKind::Input => SCOPE_INPUT,
    };
    let mut devices = Vec::new();
    for device in all_devices()? {
        if !has_streams(device, scope) {
            continue;
        }
        let id = device_uid(device)?.to_string_lossy();
        if is_virtual(&id) {
            continue;
        }
        let name = device_name(device)
            .map(|name| name.to_string_lossy())
            .unwrap_or_default();
        devices.push(Device {
            name: if name.is_empty() { id.clone() } else { name },
            id,
        });
    }
    Ok(devices)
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
    fn devices(&mut self, kind: DeviceKind) -> io::Result<Vec<Device>> {
        list_devices(kind)
    }

    fn select(&mut self, selection: Selection) {
        self.selection = selection;
    }

    fn open_capture(&mut self, source: Source) -> io::Result<Box<dyn CaptureStream>> {
        match source {
            Source::System => Ok(Box::new(RingCapture::new(attach_driver_ring(
                SPEAKER_RING,
                RING_CAPACITY,
            )?)?)),
            Source::Mic => {
                let uid = match chosen(&self.selection.input)? {
                    Some(uid) => uid,
                    None => physical_input()?,
                };
                Ok(Box::new(QueueCapture::open(&uid)?))
            }
        }
    }

    fn open_playback(&mut self, sink: Sink) -> io::Result<Box<dyn PlaybackStream>> {
        match sink {
            Sink::Speaker => {
                let uid = match chosen(&self.selection.output)? {
                    Some(uid) => uid,
                    None => physical_output()?,
                };
                Ok(Box::new(QueuePlayback::open(&uid)?))
            }
            Sink::VirtualMic if self.selection.mic_output.is_some() => {
                let uid = chosen(&self.selection.mic_output)?.expect("checked above");
                Ok(Box::new(QueuePlayback::open(&uid)?))
            }
            Sink::VirtualMic => Ok(Box::new(RingPlayback::new(attach_driver_ring(
                MIC_RING,
                RING_CAPACITY,
            )?)?)),
        }
    }
}
