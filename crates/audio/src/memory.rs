use crate::{AudioBackend, CaptureStream, FRAME_DURATION, FRAME_LEN, PlaybackStream, Sink, Source};
use std::collections::HashMap;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

pub type Frame = Box<[f32; FRAME_LEN]>;

pub struct MemoryBackend {
    captures: HashMap<Source, Receiver<Frame>>,
    playbacks: HashMap<Sink, Sender<Frame>>,
}

pub struct MemoryHandle {
    pub feeds: HashMap<Source, Sender<Frame>>,
    pub played: HashMap<Sink, Receiver<Frame>>,
}

impl MemoryBackend {
    pub fn new() -> (Self, MemoryHandle) {
        let mut captures = HashMap::new();
        let mut feeds = HashMap::new();
        for source in [Source::System, Source::Mic] {
            let (tx, rx) = channel();
            feeds.insert(source, tx);
            captures.insert(source, rx);
        }
        let mut playbacks = HashMap::new();
        let mut played = HashMap::new();
        for sink in [Sink::Speaker, Sink::VirtualMic] {
            let (tx, rx) = channel();
            playbacks.insert(sink, tx);
            played.insert(sink, rx);
        }
        (Self { captures, playbacks }, MemoryHandle { feeds, played })
    }
}

fn already_open(what: impl std::fmt::Debug) -> io::Error {
    io::Error::new(io::ErrorKind::AlreadyExists, format!("{what:?} is already open"))
}

impl AudioBackend for MemoryBackend {
    fn open_capture(&mut self, source: Source) -> io::Result<Box<dyn CaptureStream>> {
        let rx = self.captures.remove(&source).ok_or_else(|| already_open(source))?;
        Ok(Box::new(MemoryCapture(rx)))
    }

    fn open_playback(&mut self, sink: Sink) -> io::Result<Box<dyn PlaybackStream>> {
        let tx = self.playbacks.remove(&sink).ok_or_else(|| already_open(sink))?;
        Ok(Box::new(MemoryPlayback { tx, next: None }))
    }
}

struct MemoryCapture(Receiver<Frame>);

impl CaptureStream for MemoryCapture {
    fn read_frame(&mut self, frame: &mut [f32; FRAME_LEN]) -> io::Result<()> {
        let next = self.0.recv().map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
        frame.copy_from_slice(&next[..]);
        Ok(())
    }
}

struct MemoryPlayback {
    tx: Sender<Frame>,
    next: Option<Instant>,
}

impl PlaybackStream for MemoryPlayback {
    fn write_frame(&mut self, frame: &[f32; FRAME_LEN]) -> io::Result<()> {
        let deadline = self.next.unwrap_or_else(Instant::now);
        if let Some(wait) = deadline.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        self.next = Some(deadline + FRAME_DURATION);
        self.tx
            .send(Box::new(*frame))
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn capture_returns_fed_frames() {
        let (mut backend, handle) = MemoryBackend::new();
        let mut capture = backend.open_capture(Source::Mic).unwrap();
        handle.feeds[&Source::Mic].send(Box::new([0.5; FRAME_LEN])).unwrap();
        let mut frame = [0.0; FRAME_LEN];
        capture.read_frame(&mut frame).unwrap();
        assert!(frame.iter().all(|&s| s == 0.5));
    }

    #[test]
    fn capture_fails_once_feed_is_gone() {
        let (mut backend, handle) = MemoryBackend::new();
        let mut capture = backend.open_capture(Source::System).unwrap();
        drop(handle);
        let err = capture.read_frame(&mut [0.0; FRAME_LEN]).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn streams_open_once() {
        let (mut backend, _handle) = MemoryBackend::new();
        assert!(backend.open_playback(Sink::Speaker).is_ok());
        assert_eq!(
            backend.open_playback(Sink::Speaker).err().unwrap().kind(),
            io::ErrorKind::AlreadyExists
        );
    }

    #[test]
    fn playback_is_paced_at_frame_rate() {
        let (mut backend, handle) = MemoryBackend::new();
        let mut playback = backend.open_playback(Sink::VirtualMic).unwrap();
        let start = Instant::now();
        for _ in 0..4 {
            playback.write_frame(&[0.25; FRAME_LEN]).unwrap();
        }
        assert!(start.elapsed() >= FRAME_DURATION * 3);
        let played: Vec<_> = handle.played[&Sink::VirtualMic].try_iter().collect();
        assert_eq!(played.len(), 4);
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
