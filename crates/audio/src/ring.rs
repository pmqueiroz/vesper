use crate::{CaptureStream, FRAME_DURATION, FRAME_LEN, PlaybackStream};
use shm::{Consumer, Producer, SharedRegion, open_ring};
use std::io;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(2);
const MAX_BACKLOG: usize = FRAME_LEN * 3;

pub fn attach_driver_ring(name: &str, capacity: usize) -> io::Result<SharedRegion> {
    let region = open_ring(name, capacity)?;
    if region.created() {
        drop(region);
        SharedRegion::unlink(name)?;
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("ring {name} not found: is the vesper driver installed?"),
        ));
    }
    Ok(region)
}

pub struct RingCapture {
    consumer: Consumer<'static>,
    _region: SharedRegion,
    last_frame: Instant,
}

impl RingCapture {
    pub fn new(region: SharedRegion) -> io::Result<Self> {
        let consumer = unsafe { Consumer::attach(region.as_mut_ptr(), region.len()) }.map_err(io::Error::other)?;
        Ok(Self {
            consumer,
            _region: region,
            last_frame: Instant::now(),
        })
    }
}

impl CaptureStream for RingCapture {
    fn read_frame(&mut self, frame: &mut [f32; FRAME_LEN]) -> io::Result<()> {
        loop {
            self.consumer.discard_excess(MAX_BACKLOG);
            if self.consumer.available() >= FRAME_LEN {
                self.consumer.pop(frame);
                self.last_frame = Instant::now();
                return Ok(());
            }
            if self.last_frame.elapsed() >= FRAME_DURATION * 2 {
                frame.fill(0.0);
                self.last_frame += FRAME_DURATION;
                return Ok(());
            }
            std::thread::sleep(POLL);
        }
    }
}

pub struct RingPlayback {
    producer: Producer<'static>,
    _region: SharedRegion,
    next: Option<Instant>,
}

impl RingPlayback {
    pub fn new(region: SharedRegion) -> io::Result<Self> {
        let producer = unsafe { Producer::attach(region.as_mut_ptr(), region.len()) }.map_err(io::Error::other)?;
        Ok(Self {
            producer,
            _region: region,
            next: None,
        })
    }
}

impl PlaybackStream for RingPlayback {
    fn write_frame(&mut self, frame: &[f32; FRAME_LEN]) -> io::Result<()> {
        let deadline = self.next.unwrap_or_else(Instant::now);
        if let Some(wait) = deadline.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        self.next = Some(deadline + FRAME_DURATION);
        self.producer.push(frame);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shm::region_len;

    fn ring(tag: &str) -> String {
        format!("vesper-t-{tag}-{}", std::process::id())
    }

    #[test]
    fn attach_requires_an_existing_driver_ring() {
        let name = ring("absent");
        SharedRegion::unlink(&name).unwrap();
        assert_eq!(
            attach_driver_ring(&name, 1024).err().unwrap().kind(),
            io::ErrorKind::NotFound
        );
        let driver = open_ring(&name, 1024).unwrap();
        assert!(attach_driver_ring(&name, 1024).is_ok());
        drop(driver);
        SharedRegion::unlink(&name).unwrap();
    }

    #[test]
    fn playback_feeds_capture_through_the_ring() {
        let name = ring("loop");
        SharedRegion::unlink(&name).unwrap();
        let capacity = 1 << 14;
        let driver = open_ring(&name, capacity).unwrap();
        let mut playback =
            RingPlayback::new(SharedRegion::open_or_create(&name, region_len(capacity)).unwrap()).unwrap();
        let mut capture = RingCapture::new(SharedRegion::open_or_create(&name, region_len(capacity)).unwrap()).unwrap();
        playback.write_frame(&[0.5; FRAME_LEN]).unwrap();
        let mut frame = [0.0; FRAME_LEN];
        capture.read_frame(&mut frame).unwrap();
        assert!(frame.iter().all(|&s| s == 0.5));
        drop(driver);
        SharedRegion::unlink(&name).unwrap();
    }

    #[test]
    fn capture_yields_silence_when_producer_is_idle() {
        let name = ring("idle");
        SharedRegion::unlink(&name).unwrap();
        let region = open_ring(&name, 1 << 14).unwrap();
        let mut capture = RingCapture::new(region).unwrap();
        let start = Instant::now();
        let mut frame = [1.0; FRAME_LEN];
        capture.read_frame(&mut frame).unwrap();
        assert!(frame.iter().all(|&s| s == 0.0));
        assert!(start.elapsed() >= FRAME_DURATION * 2);
        SharedRegion::unlink(&name).unwrap();
    }

    #[test]
    fn capture_drops_stale_backlog() {
        let name = ring("backlog");
        SharedRegion::unlink(&name).unwrap();
        let capacity = 1 << 14;
        let region = open_ring(&name, capacity).unwrap();
        let mut producer = unsafe { Producer::attach(region.as_mut_ptr(), region.len()) }.unwrap();
        for value in 0..6 {
            producer.push(&[value as f32; FRAME_LEN]);
        }
        let mut capture = RingCapture::new(SharedRegion::open_or_create(&name, region_len(capacity)).unwrap()).unwrap();
        let mut frame = [0.0; FRAME_LEN];
        capture.read_frame(&mut frame).unwrap();
        assert_eq!(frame[0], 3.0);
        drop(region);
        SharedRegion::unlink(&name).unwrap();
    }
}
