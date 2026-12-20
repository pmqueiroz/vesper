use std::ffi::{CStr, c_char, c_int, c_void};
use std::io;

const RTLD_NOW: c_int = 2;

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

fn last_error(what: &CStr) -> io::Error {
    let reason = unsafe { dlerror() };
    let reason = if reason.is_null() {
        "unknown error".into()
    } else {
        unsafe { CStr::from_ptr(reason) }.to_string_lossy()
    };
    io::Error::new(io::ErrorKind::NotFound, format!("{}: {reason}", what.to_string_lossy()))
}

pub struct Library(*mut c_void);

unsafe impl Send for Library {}
unsafe impl Sync for Library {}

impl Library {
    pub fn open(name: &CStr) -> io::Result<Self> {
        let handle = unsafe { dlopen(name.as_ptr(), RTLD_NOW) };
        if handle.is_null() {
            Err(last_error(name))
        } else {
            Ok(Self(handle))
        }
    }

    pub unsafe fn get<T: Copy>(&self, symbol: &CStr) -> io::Result<T> {
        assert_eq!(size_of::<T>(), size_of::<*mut c_void>());
        let address = unsafe { dlsym(self.0, symbol.as_ptr()) };
        if address.is_null() {
            return Err(last_error(symbol));
        }
        Ok(unsafe { std::mem::transmute_copy(&address) })
    }
}
