use super::ffi::*;
use crate::{CHANNELS, CaptureStream, FRAME_LEN, FRAME_SAMPLES, PlaybackStream, SAMPLE_RATE};
use shm::{Consumer, LocalRegion, Producer};
use std::ffi::c_void;
use std::io;
use std::sync::Arc;
use std::time::Duration;

const BUFFERS: usize = 3;
const BUFFER_FRAMES: usize = FRAME_SAMPLES / 2;
const BUFFER_BYTES: u32 = (BUFFER_FRAMES * CHANNELS * size_of::<f32>()) as u32;
const RING_CAPACITY: usize = 8192;
const POLL: Duration = Duration::from_millis(2);
const MAX_QUEUED: usize = FRAME_LEN * 2;

fn format() -> StreamFormat {
    let bytes_per_frame = (CHANNELS * size_of::<f32>()) as u32;
    StreamFormat {
        sample_rate: SAMPLE_RATE as f64,
        format_id: fourcc(b"lpcm"),
        format_flags: 1 | 8,
        bytes_per_packet: bytes_per_frame,
        frames_per_packet: 1,
        bytes_per_frame,
        channels_per_frame: CHANNELS as u32,
        bits_per_channel: 32,
        reserved: 0,
    }
}

fn local_ring() -> io::Result<(Producer<'static>, Consumer<'static>, Arc<LocalRegion>)> {
    shm::local(RING_CAPACITY).map_err(io::Error::other)
}

struct Queue(AudioQueueRef);

unsafe impl Send for Queue {}

impl Drop for Queue {
    fn drop(&mut self) {
        unsafe { AudioQueueDispose(self.0, 1) };
    }
}

impl Queue {
    fn prime(&self, fill: impl Fn(*mut AudioQueueBuffer)) -> io::Result<()> {
        for _ in 0..BUFFERS {
            let mut buffer = std::ptr::null_mut();
            check(
                unsafe { AudioQueueAllocateBuffer(self.0, BUFFER_BYTES, &mut buffer) },
                "AudioQueueAllocateBuffer",
            )?;
            fill(buffer);
            check(
                unsafe { AudioQueueEnqueueBuffer(self.0, buffer, 0, std::ptr::null()) },
                "AudioQueueEnqueueBuffer",
            )?;
        }
        Ok(())
    }

    fn set_device(&self, uid: &CFString) -> io::Result<()> {
        let status = unsafe {
            AudioQueueSetProperty(
                self.0,
                QUEUE_CURRENT_DEVICE,
                (&raw const uid.0).cast(),
                size_of::<CFTypeRef>() as u32,
            )
        };
        check(status, "AudioQueueSetProperty(current device)")
    }

    fn start(&self) -> io::Result<()> {
        check(unsafe { AudioQueueStart(self.0, std::ptr::null()) }, "AudioQueueStart")
    }
}

pub struct QueuePlayback {
    _queue: Queue,
    producer: Producer<'static>,
    _consumer: Box<Consumer<'static>>,
    _region: Arc<LocalRegion>,
}

unsafe extern "C" fn on_output(user: *mut c_void, queue: AudioQueueRef, buffer: *mut AudioQueueBuffer) {
    let consumer = unsafe { &mut *(user as *mut Consumer<'static>) };
    let buffer_ref = unsafe { &mut *buffer };
    let samples = buffer_ref.capacity as usize / size_of::<f32>();
    let out = unsafe { std::slice::from_raw_parts_mut(buffer_ref.data as *mut f32, samples) };
    let filled = consumer.pop(out);
    out[filled..].fill(0.0);
    buffer_ref.byte_size = buffer_ref.capacity;
    unsafe { AudioQueueEnqueueBuffer(queue, buffer, 0, std::ptr::null()) };
}

impl QueuePlayback {
    pub fn open(device_uid: &CFString) -> io::Result<Self> {
        let (producer, consumer, region) = local_ring()?;
        let mut consumer = Box::new(consumer);
        let mut raw = std::ptr::null_mut();
        let user = (&raw mut *consumer).cast();
        let status = unsafe {
            AudioQueueNewOutput(
                &format(),
                on_output,
                user,
                std::ptr::null(),
                std::ptr::null(),
                0,
                &mut raw,
            )
        };
        check(status, "AudioQueueNewOutput")?;
        let queue = Queue(raw);
        queue.set_device(device_uid)?;
        queue.prime(|buffer| unsafe {
            std::ptr::write_bytes((*buffer).data as *mut u8, 0, BUFFER_BYTES as usize);
            (*buffer).byte_size = BUFFER_BYTES;
        })?;
        queue.start()?;
        Ok(Self {
            _queue: queue,
            producer,
            _consumer: consumer,
            _region: region,
        })
    }
}

impl PlaybackStream for QueuePlayback {
    fn write_frame(&mut self, frame: &[f32; FRAME_LEN]) -> io::Result<()> {
        while self.producer.capacity() - self.producer.free() >= MAX_QUEUED {
            std::thread::sleep(POLL);
        }
        self.producer.push(frame);
        Ok(())
    }
}

pub struct QueueCapture {
    _queue: Queue,
    consumer: Consumer<'static>,
    _producer: Box<Producer<'static>>,
    _region: Arc<LocalRegion>,
}

unsafe extern "C" fn on_input(
    user: *mut c_void,
    queue: AudioQueueRef,
    buffer: *mut AudioQueueBuffer,
    _: *const c_void,
    _: u32,
    _: *const c_void,
) {
    let producer = unsafe { &mut *(user as *mut Producer<'static>) };
    let buffer_ref = unsafe { &*buffer };
    let samples = buffer_ref.byte_size as usize / size_of::<f32>();
    producer.push(unsafe { std::slice::from_raw_parts(buffer_ref.data as *const f32, samples) });
    unsafe { AudioQueueEnqueueBuffer(queue, buffer, 0, std::ptr::null()) };
}

impl QueueCapture {
    pub fn open(device_uid: &CFString) -> io::Result<Self> {
        let (producer, consumer, region) = local_ring()?;
        let mut producer = Box::new(producer);
        let mut raw = std::ptr::null_mut();
        let user = (&raw mut *producer).cast();
        let status = unsafe {
            AudioQueueNewInput(
                &format(),
                on_input,
                user,
                std::ptr::null(),
                std::ptr::null(),
                0,
                &mut raw,
            )
        };
        check(status, "AudioQueueNewInput")?;
        let queue = Queue(raw);
        queue.set_device(device_uid)?;
        queue.prime(|_| {})?;
        queue.start()?;
        Ok(Self {
            _queue: queue,
            consumer,
            _producer: producer,
            _region: region,
        })
    }
}

impl CaptureStream for QueueCapture {
    fn read_frame(&mut self, frame: &mut [f32; FRAME_LEN]) -> io::Result<()> {
        self.consumer.discard_excess(FRAME_LEN * 3);
        while self.consumer.available() < FRAME_LEN {
            std::thread::sleep(POLL);
        }
        self.consumer.pop(frame);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_structs_match_c_layout() {
        assert_eq!(size_of::<StreamFormat>(), 40);
        assert_eq!(size_of::<PropertyAddress>(), 12);
        assert_eq!(std::mem::offset_of!(AudioQueueBuffer, byte_size), 16);
        assert_eq!(BUFFER_BYTES, 3840);
    }
}
