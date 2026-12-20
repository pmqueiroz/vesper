use shm::devices::{MIC_RING, RING_CAPACITY};
use shm::{Consumer, SharedRegion, open_ring};
use std::io;

pub const CHANNELS: usize = 2;
pub const MAX_LATENCY_SAMPLES: usize = 960 * CHANNELS * 3;

pub struct MicFeed {
    consumer: Consumer<'static>,
    _region: SharedRegion,
}

impl MicFeed {
    pub fn open() -> io::Result<Self> {
        let region = open_ring(MIC_RING, RING_CAPACITY)?;
        let consumer = unsafe { Consumer::attach(region.as_mut_ptr(), region.len()) }.map_err(io::Error::other)?;
        Ok(Self {
            consumer,
            _region: region,
        })
    }

    pub fn read(&mut self, out: &mut [f32]) -> usize {
        self.consumer.discard_excess(MAX_LATENCY_SAMPLES.max(out.len()));
        let filled = self.consumer.pop(out);
        out[filled..].fill(0.0);
        filled
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn vesper_mic_open() -> *mut MicFeed {
    MicFeed::open().map_or(std::ptr::null_mut(), |feed| Box::into_raw(Box::new(feed)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vesper_mic_read(feed: *mut MicFeed, out: *mut f32, frames: u32) -> u32 {
    if feed.is_null() || out.is_null() {
        return 0;
    }
    let out = unsafe { std::slice::from_raw_parts_mut(out, frames as usize * CHANNELS) };
    (unsafe { &mut *feed }.read(out) / CHANNELS) as u32
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vesper_mic_close(feed: *mut MicFeed) {
    if !feed.is_null() {
        drop(unsafe { Box::from_raw(feed) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shm::{Producer, region_len};

    #[test]
    fn reads_what_the_daemon_writes_and_pads_with_silence() {
        SharedRegion::unlink(MIC_RING).unwrap();
        let feed = vesper_mic_open();
        assert!(!feed.is_null());
        let daemon = SharedRegion::open_or_create(MIC_RING, region_len(RING_CAPACITY)).unwrap();
        assert!(!daemon.created());
        let mut producer = unsafe { Producer::attach(daemon.as_mut_ptr(), daemon.len()) }.unwrap();
        producer.push(&[0.5; 4]);

        let mut out = [1.0f32; 8];
        assert_eq!(unsafe { vesper_mic_read(feed, out.as_mut_ptr(), 4) }, 2);
        assert_eq!(out, [0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(unsafe { vesper_mic_read(std::ptr::null_mut(), out.as_mut_ptr(), 4) }, 0);

        unsafe { vesper_mic_close(feed) };
        drop(daemon);
        SharedRegion::unlink(MIC_RING).unwrap();
    }
}
