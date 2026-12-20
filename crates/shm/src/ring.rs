use std::marker::PhantomData;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub const MAGIC: u32 = u32::from_be_bytes(*b"VSPR");
pub const VERSION: u32 = 1;

#[repr(C, align(64))]
struct Padded<T>(T);

#[repr(C)]
struct Meta {
    magic: AtomicU32,
    version: u32,
    capacity: u32,
}

#[repr(C)]
struct Header {
    meta: Padded<Meta>,
    write: Padded<AtomicU64>,
    read: Padded<AtomicU64>,
}

pub const HEADER_LEN: usize = size_of::<Header>();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingError {
    Misaligned,
    CapacityNotPowerOfTwo,
    RegionTooSmall,
    BadMagic,
    UnsupportedVersion(u32),
}

impl std::fmt::Display for RingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RingError::Misaligned => write!(f, "ring region is not 64-byte aligned"),
            RingError::CapacityNotPowerOfTwo => write!(f, "ring capacity must be a power of two"),
            RingError::RegionTooSmall => write!(f, "ring region smaller than its capacity"),
            RingError::BadMagic => write!(f, "ring region is not initialized"),
            RingError::UnsupportedVersion(v) => write!(f, "unsupported ring version {v}"),
        }
    }
}

impl std::error::Error for RingError {}

pub const fn region_len(capacity: usize) -> usize {
    HEADER_LEN + capacity * size_of::<f32>()
}

struct Ring<'a> {
    header: *const Header,
    data: *mut f32,
    mask: u64,
    capacity: u64,
    _region: PhantomData<&'a mut [u8]>,
}

unsafe impl Send for Ring<'_> {}

impl Ring<'_> {
    fn header(&self) -> &Header {
        unsafe { &*self.header }
    }

    fn copy_in(&self, start: u64, samples: &[f32]) {
        let offset = (start & self.mask) as usize;
        let first = samples.len().min(self.capacity as usize - offset);
        unsafe {
            std::ptr::copy_nonoverlapping(samples.as_ptr(), self.data.add(offset), first);
            std::ptr::copy_nonoverlapping(samples[first..].as_ptr(), self.data, samples.len() - first);
        }
    }

    fn copy_out(&self, start: u64, out: &mut [f32]) {
        let offset = (start & self.mask) as usize;
        let first = out.len().min(self.capacity as usize - offset);
        let len = out.len();
        unsafe {
            std::ptr::copy_nonoverlapping(self.data.add(offset), out.as_mut_ptr(), first);
            std::ptr::copy_nonoverlapping(self.data, out[first..].as_mut_ptr(), len - first);
        }
    }
}

pub struct Producer<'a>(Ring<'a>);
pub struct Consumer<'a>(Ring<'a>);

fn check_region(region: &[u8]) -> Result<(), RingError> {
    if !(region.as_ptr() as usize).is_multiple_of(64) {
        return Err(RingError::Misaligned);
    }
    if region.len() < HEADER_LEN {
        return Err(RingError::RegionTooSmall);
    }
    Ok(())
}

pub fn init(region: &mut [u8], capacity: usize) -> Result<(), RingError> {
    check_region(region)?;
    if !capacity.is_power_of_two() || capacity > u32::MAX as usize {
        return Err(RingError::CapacityNotPowerOfTwo);
    }
    if region.len() < region_len(capacity) {
        return Err(RingError::RegionTooSmall);
    }
    let header = region.as_mut_ptr() as *mut Header;
    unsafe {
        (*header).meta.0.magic.store(0, Ordering::Relaxed);
        (*header).meta.0.version = VERSION;
        (*header).meta.0.capacity = capacity as u32;
        (*header).write.0.store(0, Ordering::Relaxed);
        (*header).read.0.store(0, Ordering::Relaxed);
        (*header).meta.0.magic.store(MAGIC, Ordering::Release);
    }
    Ok(())
}

unsafe fn attach<'a>(ptr: *mut u8, len: usize) -> Result<Ring<'a>, RingError> {
    let region = unsafe { std::slice::from_raw_parts(ptr, len) };
    check_region(region)?;
    let header = ptr as *const Header;
    let header_ref = unsafe { &*header };
    if header_ref.meta.0.magic.load(Ordering::Acquire) != MAGIC {
        return Err(RingError::BadMagic);
    }
    if header_ref.meta.0.version != VERSION {
        return Err(RingError::UnsupportedVersion(header_ref.meta.0.version));
    }
    let capacity = header_ref.meta.0.capacity as usize;
    if !capacity.is_power_of_two() {
        return Err(RingError::CapacityNotPowerOfTwo);
    }
    if len < region_len(capacity) {
        return Err(RingError::RegionTooSmall);
    }
    Ok(Ring {
        header,
        data: unsafe { ptr.add(HEADER_LEN) } as *mut f32,
        mask: capacity as u64 - 1,
        capacity: capacity as u64,
        _region: PhantomData,
    })
}

impl<'a> Producer<'a> {
    pub unsafe fn attach(ptr: *mut u8, len: usize) -> Result<Self, RingError> {
        unsafe { attach(ptr, len) }.map(Producer)
    }

    pub fn capacity(&self) -> usize {
        self.0.capacity as usize
    }

    pub fn free(&self) -> usize {
        let header = self.0.header();
        let write = header.write.0.load(Ordering::Relaxed);
        let read = header.read.0.load(Ordering::Acquire);
        (self.0.capacity - (write - read)) as usize
    }

    pub fn push(&mut self, samples: &[f32]) -> usize {
        let count = samples.len().min(self.free());
        let write = self.0.header().write.0.load(Ordering::Relaxed);
        self.0.copy_in(write, &samples[..count]);
        self.0.header().write.0.store(write + count as u64, Ordering::Release);
        count
    }
}

impl<'a> Consumer<'a> {
    pub unsafe fn attach(ptr: *mut u8, len: usize) -> Result<Self, RingError> {
        unsafe { attach(ptr, len) }.map(Consumer)
    }

    pub fn capacity(&self) -> usize {
        self.0.capacity as usize
    }

    pub fn available(&self) -> usize {
        let header = self.0.header();
        let read = header.read.0.load(Ordering::Relaxed);
        let write = header.write.0.load(Ordering::Acquire);
        (write - read) as usize
    }

    pub fn pop(&mut self, out: &mut [f32]) -> usize {
        let count = out.len().min(self.available());
        let read = self.0.header().read.0.load(Ordering::Relaxed);
        self.0.copy_out(read, &mut out[..count]);
        self.0.header().read.0.store(read + count as u64, Ordering::Release);
        count
    }

    pub fn discard_excess(&mut self, keep: usize) -> usize {
        let excess = self.available().saturating_sub(keep);
        let read = self.0.header().read.0.load(Ordering::Relaxed);
        self.0.header().read.0.store(read + excess as u64, Ordering::Release);
        excess
    }
}

#[repr(C, align(64))]
#[derive(Clone, Copy)]
struct Line([u8; 64]);

pub struct LocalRegion {
    _lines: Box<[Line]>,
}

unsafe impl Send for LocalRegion {}
unsafe impl Sync for LocalRegion {}

pub fn local(
    capacity: usize,
) -> Result<(Producer<'static>, Consumer<'static>, std::sync::Arc<LocalRegion>), RingError> {
    let mut lines = vec![Line([0; 64]); region_len(capacity).div_ceil(64)].into_boxed_slice();
    let len = lines.len() * 64;
    let ptr = lines.as_mut_ptr() as *mut u8;
    init(unsafe { std::slice::from_raw_parts_mut(ptr, len) }, capacity)?;
    let producer = unsafe { Producer::attach(ptr, len)? };
    let consumer = unsafe { Consumer::attach(ptr, len)? };
    Ok((producer, consumer, std::sync::Arc::new(LocalRegion { _lines: lines })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(capacity: usize) -> Vec<Line> {
        vec![Line([0; 64]); region_len(capacity).div_ceil(64)]
    }

    fn bytes(lines: &mut [Line]) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(lines.as_mut_ptr() as *mut u8, lines.len() * 64) }
    }

    fn pair(lines: &mut [Line], capacity: usize) -> (Producer<'_>, Consumer<'_>) {
        let region = bytes(lines);
        init(region, capacity).unwrap();
        let (ptr, len) = (region.as_mut_ptr(), region.len());
        unsafe { (Producer::attach(ptr, len).unwrap(), Consumer::attach(ptr, len).unwrap()) }
    }

    #[test]
    fn header_is_three_cache_lines() {
        assert_eq!(HEADER_LEN, 192);
    }

    #[test]
    fn pushes_and_pops_in_order() {
        let mut lines = region(8);
        let (mut tx, mut rx) = pair(&mut lines, 8);
        assert_eq!(tx.push(&[1.0, 2.0, 3.0]), 3);
        assert_eq!(rx.available(), 3);
        let mut out = [0.0; 4];
        assert_eq!(rx.pop(&mut out), 3);
        assert_eq!(&out[..3], &[1.0, 2.0, 3.0]);
        assert_eq!(rx.available(), 0);
    }

    #[test]
    fn wraps_around_the_end() {
        let mut lines = region(4);
        let (mut tx, mut rx) = pair(&mut lines, 4);
        let mut out = [0.0; 4];
        for round in 0..10 {
            let base = round as f32 * 10.0;
            assert_eq!(tx.push(&[base, base + 1.0, base + 2.0]), 3);
            assert_eq!(rx.pop(&mut out[..3]), 3);
            assert_eq!(&out[..3], &[base, base + 1.0, base + 2.0]);
        }
    }

    #[test]
    fn push_stops_when_full() {
        let mut lines = region(4);
        let (mut tx, mut rx) = pair(&mut lines, 4);
        assert_eq!(tx.push(&[1.0; 6]), 4);
        assert_eq!(tx.free(), 0);
        assert_eq!(tx.push(&[2.0]), 0);
        let mut out = [0.0; 2];
        assert_eq!(rx.pop(&mut out), 2);
        assert_eq!(tx.free(), 2);
    }

    #[test]
    fn discard_excess_keeps_newest() {
        let mut lines = region(8);
        let (mut tx, mut rx) = pair(&mut lines, 8);
        tx.push(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(rx.discard_excess(2), 3);
        let mut out = [0.0; 2];
        assert_eq!(rx.pop(&mut out), 2);
        assert_eq!(out, [4.0, 5.0]);
        assert_eq!(rx.discard_excess(2), 0);
    }

    #[test]
    fn rejects_invalid_regions() {
        let mut lines = region(8);
        let region = bytes(&mut lines);
        assert_eq!(init(region, 6), Err(RingError::CapacityNotPowerOfTwo));
        assert_eq!(init(region, 1 << 20), Err(RingError::RegionTooSmall));
        assert_eq!(init(&mut region[1..], 4), Err(RingError::Misaligned));
        let (ptr, len) = (region.as_mut_ptr(), region.len());
        assert_eq!(unsafe { Consumer::attach(ptr, len) }.err(), Some(RingError::BadMagic));
    }

    #[test]
    fn local_ring_survives_moves_of_its_owner() {
        let (mut tx, mut rx, region) = local(16).unwrap();
        let moved = std::thread::spawn(move || region).join().unwrap();
        assert_eq!(tx.push(&[1.0, 2.0]), 2);
        let mut out = [0.0; 2];
        assert_eq!(rx.pop(&mut out), 2);
        assert_eq!(out, [1.0, 2.0]);
        drop(moved);
    }

    #[test]
    fn transfers_across_threads() {
        let mut lines = region(64);
        let (mut tx, mut rx) = pair(&mut lines, 64);
        const TOTAL: usize = 100_000;
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let mut next = 0usize;
                while next < TOTAL {
                    let chunk: Vec<f32> = (next..(next + 7).min(TOTAL)).map(|v| v as f32).collect();
                    next += tx.push(&chunk);
                }
            });
            let mut expected = 0usize;
            let mut out = [0.0f32; 16];
            while expected < TOTAL {
                let count = rx.pop(&mut out);
                for value in &out[..count] {
                    assert_eq!(*value, expected as f32);
                    expected += 1;
                }
            }
        });
    }
}
