use super::dl::Library;
use crate::{CHANNELS, CaptureStream, FRAME_LEN, PlaybackStream, SAMPLE_RATE};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io;
use std::sync::OnceLock;

const PA_SAMPLE_FLOAT32NE: c_int = if cfg!(target_endian = "little") { 5 } else { 6 };
const PA_STREAM_PLAYBACK: c_int = 1;
const PA_STREAM_RECORD: c_int = 2;
const FRAME_BYTES: u32 = (FRAME_LEN * size_of::<f32>()) as u32;

#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

type NewFn = unsafe extern "C" fn(
    server: *const c_char,
    name: *const c_char,
    direction: c_int,
    device: *const c_char,
    stream_name: *const c_char,
    spec: *const SampleSpec,
    map: *const c_void,
    attr: *const BufferAttr,
    error: *mut c_int,
) -> *mut c_void;
type FreeFn = unsafe extern "C" fn(*mut c_void);
type ReadFn = unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_int) -> c_int;
type WriteFn = unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_int) -> c_int;
type StrErrorFn = unsafe extern "C" fn(c_int) -> *const c_char;

pub struct SimpleApi {
    _lib: Library,
    new: NewFn,
    free: FreeFn,
    read: ReadFn,
    write: WriteFn,
    strerror: StrErrorFn,
}

impl SimpleApi {
    fn load() -> io::Result<Self> {
        let lib = Library::open(c"libpulse-simple.so.0")?;
        unsafe {
            Ok(Self {
                new: lib.get(c"pa_simple_new")?,
                free: lib.get(c"pa_simple_free")?,
                read: lib.get(c"pa_simple_read")?,
                write: lib.get(c"pa_simple_write")?,
                strerror: lib.get(c"pa_strerror")?,
                _lib: lib,
            })
        }
    }

    pub fn get() -> io::Result<&'static Self> {
        static API: OnceLock<Result<SimpleApi, String>> = OnceLock::new();
        API.get_or_init(|| Self::load().map_err(|e| e.to_string()))
            .as_ref()
            .map_err(|e| io::Error::new(io::ErrorKind::NotFound, e.clone()))
    }

    fn error(&self, code: c_int) -> io::Error {
        let text = unsafe { CStr::from_ptr((self.strerror)(code)) };
        io::Error::other(format!("pulse: {}", text.to_string_lossy()))
    }
}

pub struct SimpleStream {
    api: &'static SimpleApi,
    handle: *mut c_void,
}

unsafe impl Send for SimpleStream {}

#[derive(Clone, Copy)]
pub enum Direction {
    Playback,
    Record,
}

impl SimpleStream {
    pub fn open(direction: Direction, device: Option<&str>, stream_name: &str) -> io::Result<Self> {
        let api = SimpleApi::get()?;
        let spec = SampleSpec {
            format: PA_SAMPLE_FLOAT32NE,
            rate: SAMPLE_RATE,
            channels: CHANNELS as u8,
        };
        let attr = BufferAttr {
            maxlength: u32::MAX,
            tlength: FRAME_BYTES * 2,
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: FRAME_BYTES,
        };
        let device = device.map(|d| CString::new(d).unwrap());
        let stream_name = CString::new(stream_name).unwrap();
        let direction = match direction {
            Direction::Playback => PA_STREAM_PLAYBACK,
            Direction::Record => PA_STREAM_RECORD,
        };
        let mut error = 0;
        let handle = unsafe {
            (api.new)(
                std::ptr::null(),
                c"vesper".as_ptr(),
                direction,
                device.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
                stream_name.as_ptr(),
                &spec,
                std::ptr::null(),
                &attr,
                &mut error,
            )
        };
        if handle.is_null() {
            Err(api.error(error))
        } else {
            Ok(Self { api, handle })
        }
    }
}

impl Drop for SimpleStream {
    fn drop(&mut self) {
        unsafe { (self.api.free)(self.handle) };
    }
}

impl CaptureStream for SimpleStream {
    fn read_frame(&mut self, frame: &mut [f32; FRAME_LEN]) -> io::Result<()> {
        let mut error = 0;
        let bytes = size_of_val(frame);
        if unsafe { (self.api.read)(self.handle, frame.as_mut_ptr().cast(), bytes, &mut error) } < 0 {
            return Err(self.api.error(error));
        }
        Ok(())
    }
}

impl PlaybackStream for SimpleStream {
    fn write_frame(&mut self, frame: &[f32; FRAME_LEN]) -> io::Result<()> {
        let mut error = 0;
        let bytes = size_of_val(frame);
        if unsafe { (self.api.write)(self.handle, frame.as_ptr().cast(), bytes, &mut error) } < 0 {
            return Err(self.api.error(error));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_structs_match_c_layout() {
        assert_eq!(size_of::<SampleSpec>(), 12);
        assert_eq!(size_of::<BufferAttr>(), 20);
    }

    #[test]
    fn resolves_symbols_or_reports_missing_library() {
        match SimpleApi::get() {
            Ok(_) => {}
            Err(err) => assert!(err.to_string().contains("libpulse-simple"), "{err}"),
        }
    }

    #[test]
    fn open_reports_errors_instead_of_crashing_without_a_server() {
        let result = SimpleStream::open(Direction::Playback, Some("vesper-no-such-sink"), "test");
        assert!(result.is_err());
    }
}
