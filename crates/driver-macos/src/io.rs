use crate::objects::{self, MIC, SAMPLE_RATE, SPEAKER, ZERO_TIMESTAMP_PERIOD, fourcc};
use shm::devices::{MIC_RING, RING_CAPACITY, SPEAKER_RING};
use shm::{Consumer, Producer, SharedRegion, open_ring};
use std::cell::UnsafeCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub const OPERATION_WRITE_MIX: u32 = fourcc(b"rite");
pub const OPERATION_READ_INPUT: u32 = fourcc(b"read");
const MAX_MIC_LATENCY_SAMPLES: usize = 960 * objects::CHANNELS as usize * 3;

#[cfg(target_os = "macos")]
mod host {
    #[repr(C)]
    struct TimebaseInfo {
        numer: u32,
        denom: u32,
    }

    unsafe extern "C" {
        fn mach_absolute_time() -> u64;
        fn mach_timebase_info(info: *mut TimebaseInfo) -> i32;
    }

    pub fn now() -> u64 {
        unsafe { mach_absolute_time() }
    }

    pub fn ticks_per_second() -> f64 {
        let mut info = TimebaseInfo { numer: 1, denom: 1 };
        unsafe { mach_timebase_info(&mut info) };
        1e9 * info.denom as f64 / info.numer as f64
    }
}

#[cfg(not(target_os = "macos"))]
mod host {
    use std::sync::OnceLock;
    use std::time::Instant;

    pub fn now() -> u64 {
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        ORIGIN.get_or_init(Instant::now).elapsed().as_nanos() as u64
    }

    pub fn ticks_per_second() -> f64 {
        1e9
    }
}

pub struct Clock {
    anchor: AtomicU64,
    periods: AtomicU64,
    clients: AtomicU32,
}

impl Clock {
    pub const fn new() -> Self {
        Self {
            anchor: AtomicU64::new(0),
            periods: AtomicU64::new(0),
            clients: AtomicU32::new(0),
        }
    }

    pub fn start(&self, now: u64) {
        if self.clients.fetch_add(1, Ordering::AcqRel) == 0 {
            self.periods.store(0, Ordering::Relaxed);
            self.anchor.store(now, Ordering::Release);
        }
    }

    pub fn stop(&self) {
        let _ = self
            .clients
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1));
    }

    pub fn is_running(&self) -> bool {
        self.clients.load(Ordering::Acquire) > 0
    }

    pub fn zero_timestamp(&self, now: u64, ticks_per_second: f64) -> (f64, u64) {
        let ticks_per_period = ZERO_TIMESTAMP_PERIOD as f64 / SAMPLE_RATE * ticks_per_second;
        let anchor = self.anchor.load(Ordering::Acquire);
        let mut periods = self.periods.load(Ordering::Relaxed);
        if anchor + ((periods + 1) as f64 * ticks_per_period) as u64 <= now {
            periods += 1;
            self.periods.store(periods, Ordering::Relaxed);
        }
        (
            periods as f64 * ZERO_TIMESTAMP_PERIOD as f64,
            anchor + (periods as f64 * ticks_per_period) as u64,
        )
    }
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Rings {
    speaker: UnsafeCell<Producer<'static>>,
    mic: UnsafeCell<Consumer<'static>>,
    _regions: [SharedRegion; 2],
}

unsafe impl Sync for Rings {}

impl Rings {
    pub fn open(speaker_name: &str, mic_name: &str) -> std::io::Result<Self> {
        let speaker_region = open_ring(speaker_name, RING_CAPACITY)?;
        let mic_region = open_ring(mic_name, RING_CAPACITY)?;
        let attach_error = |e| std::io::Error::other(e);
        let speaker =
            unsafe { Producer::attach(speaker_region.as_mut_ptr(), speaker_region.len()) }.map_err(attach_error)?;
        let mic = unsafe { Consumer::attach(mic_region.as_mut_ptr(), mic_region.len()) }.map_err(attach_error)?;
        Ok(Self {
            speaker: UnsafeCell::new(speaker),
            mic: UnsafeCell::new(mic),
            _regions: [speaker_region, mic_region],
        })
    }

    pub fn transfer(&self, device: u32, operation: u32, buffer: &mut [f32]) {
        match (device, operation) {
            (SPEAKER, OPERATION_WRITE_MIX) => {
                unsafe { &mut *self.speaker.get() }.push(buffer);
            }
            (MIC, OPERATION_READ_INPUT) => {
                let mic = unsafe { &mut *self.mic.get() };
                mic.discard_excess(MAX_MIC_LATENCY_SAMPLES.max(buffer.len()));
                let filled = mic.pop(buffer);
                buffer[filled..].fill(0.0);
            }
            _ => {}
        }
    }
}

static CLOCKS: [Clock; 2] = [Clock::new(), Clock::new()];
static RINGS: OnceLock<Option<Rings>> = OnceLock::new();

fn clock(device: u32) -> Option<&'static Clock> {
    match device {
        SPEAKER => Some(&CLOCKS[0]),
        MIC => Some(&CLOCKS[1]),
        _ => None,
    }
}

pub fn initialize() {
    RINGS.get_or_init(|| Rings::open(SPEAKER_RING, MIC_RING).ok());
}

pub fn is_running(object: u32) -> bool {
    clock(object).is_some_and(Clock::is_running)
}

pub fn start(device: u32) -> i32 {
    match clock(device) {
        Some(clock) => {
            clock.start(host::now());
            objects::status::OK
        }
        None => objects::status::BAD_OBJECT,
    }
}

pub fn stop(device: u32) -> i32 {
    match clock(device) {
        Some(clock) => {
            clock.stop();
            objects::status::OK
        }
        None => objects::status::BAD_OBJECT,
    }
}

pub fn zero_timestamp(device: u32) -> Option<(f64, u64)> {
    clock(device).map(|clock| clock.zero_timestamp(host::now(), host::ticks_per_second()))
}

pub fn will_do(device: u32, operation: u32) -> bool {
    matches!(
        (device, operation),
        (SPEAKER, OPERATION_WRITE_MIX) | (MIC, OPERATION_READ_INPUT)
    )
}

pub fn transfer(device: u32, operation: u32, buffer: &mut [f32]) {
    match RINGS.get() {
        Some(Some(rings)) => rings.transfer(device, operation, buffer),
        _ if operation == OPERATION_READ_INPUT => buffer.fill(0.0),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shm::region_len;

    const TICKS: f64 = 1e9;
    const PERIOD_TICKS: u64 = (ZERO_TIMESTAMP_PERIOD as f64 / SAMPLE_RATE * TICKS) as u64;

    #[test]
    fn zero_timestamp_advances_one_period_at_a_time() {
        let clock = Clock::new();
        clock.start(1_000);
        assert!(clock.is_running());
        assert_eq!(clock.zero_timestamp(1_000, TICKS), (0.0, 1_000));
        assert_eq!(clock.zero_timestamp(1_000 + PERIOD_TICKS - 1, TICKS), (0.0, 1_000));
        let (sample, host) = clock.zero_timestamp(1_000 + PERIOD_TICKS, TICKS);
        assert_eq!(sample, ZERO_TIMESTAMP_PERIOD as f64);
        assert_eq!(host, 1_000 + PERIOD_TICKS);
    }

    #[test]
    fn clock_restarts_only_when_last_client_stops() {
        let clock = Clock::new();
        clock.start(10);
        clock.start(99);
        clock.zero_timestamp(10 + PERIOD_TICKS, TICKS);
        clock.stop();
        assert!(clock.is_running());
        clock.stop();
        clock.stop();
        assert!(!clock.is_running());
        clock.start(500);
        assert_eq!(clock.zero_timestamp(500, TICKS), (0.0, 500));
    }

    #[test]
    fn operations_match_the_hal_codes() {
        assert_eq!(OPERATION_WRITE_MIX, 0x7269_7465);
        assert_eq!(OPERATION_READ_INPUT, 0x7265_6164);
    }

    #[test]
    fn will_do_only_the_device_direction() {
        assert!(will_do(SPEAKER, OPERATION_WRITE_MIX));
        assert!(will_do(MIC, OPERATION_READ_INPUT));
        assert!(!will_do(SPEAKER, OPERATION_READ_INPUT));
        assert!(!will_do(MIC, OPERATION_WRITE_MIX));
    }

    #[test]
    fn rings_carry_audio_between_driver_and_daemon() {
        let speaker = format!("vesper-t-dspk-{}", std::process::id());
        let mic = format!("vesper-t-dmic-{}", std::process::id());
        for name in [&speaker, &mic] {
            SharedRegion::unlink(name).unwrap();
        }
        let rings = Rings::open(&speaker, &mic).unwrap();
        let len = region_len(RING_CAPACITY);
        let daemon_speaker = SharedRegion::open_or_create(&speaker, len).unwrap();
        let daemon_mic = SharedRegion::open_or_create(&mic, len).unwrap();
        let mut from_driver = unsafe { Consumer::attach(daemon_speaker.as_mut_ptr(), len) }.unwrap();
        let mut to_driver = unsafe { Producer::attach(daemon_mic.as_mut_ptr(), len) }.unwrap();

        rings.transfer(SPEAKER, OPERATION_WRITE_MIX, &mut [0.25; 8]);
        let mut received = [0.0; 8];
        assert_eq!(from_driver.pop(&mut received), 8);
        assert_eq!(received, [0.25; 8]);

        to_driver.push(&[0.5; 4]);
        let mut input = [9.0; 8];
        rings.transfer(MIC, OPERATION_READ_INPUT, &mut input);
        assert_eq!(input, [0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0]);

        drop((rings, daemon_speaker, daemon_mic));
        for name in [&speaker, &mic] {
            SharedRegion::unlink(name).unwrap();
        }
    }
}
