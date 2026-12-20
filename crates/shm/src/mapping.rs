use std::io;

pub struct SharedRegion {
    ptr: *mut u8,
    len: usize,
    created: bool,
    #[cfg(windows)]
    handle: *mut std::ffi::c_void,
}

unsafe impl Send for SharedRegion {}

impl SharedRegion {
    pub fn as_mut_ptr(&self) -> *mut u8 {
        self.ptr
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn created(&self) -> bool {
        self.created
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

fn check_name(name: &str) -> io::Result<()> {
    let valid = !name.is_empty()
        && name.len() <= 30
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_');
    if valid {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "shared region name must be 1-30 chars of [A-Za-z0-9._-]",
        ))
    }
}

#[cfg(unix)]
mod sys {
    use std::ffi::{c_char, c_int, c_void};

    #[cfg(target_os = "macos")]
    pub const O_CREAT: c_int = 0x0200;
    #[cfg(target_os = "macos")]
    pub const O_EXCL: c_int = 0x0800;
    #[cfg(not(target_os = "macos"))]
    pub const O_CREAT: c_int = 0o100;
    #[cfg(not(target_os = "macos"))]
    pub const O_EXCL: c_int = 0o200;
    pub const O_RDWR: c_int = 2;
    pub const PROT_READ_WRITE: c_int = 3;
    pub const MAP_SHARED: c_int = 1;
    #[cfg(target_os = "macos")]
    pub const ST_SIZE_OFFSET: usize = 96;
    #[cfg(not(target_os = "macos"))]
    pub const ST_SIZE_OFFSET: usize = 48;

    unsafe extern "C" {
        #[cfg(target_os = "macos")]
        pub fn shm_open(name: *const c_char, oflag: c_int, ...) -> c_int;
        #[cfg(not(target_os = "macos"))]
        pub fn shm_open(name: *const c_char, oflag: c_int, mode: u32) -> c_int;
        pub fn shm_unlink(name: *const c_char) -> c_int;
        pub fn ftruncate(fd: c_int, len: i64) -> c_int;
        #[cfg(not(target_os = "macos"))]
        pub fn fchmod(fd: c_int, mode: u32) -> c_int;
        #[cfg(target_os = "macos")]
        pub fn umask(mask: u16) -> u16;
        #[cfg_attr(all(target_os = "macos", target_arch = "x86_64"), link_name = "fstat$INODE64")]
        pub fn fstat(fd: c_int, buf: *mut u8) -> c_int;
        pub fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, offset: i64) -> *mut c_void;
        pub fn munmap(addr: *mut c_void, len: usize) -> c_int;
        pub fn close(fd: c_int) -> c_int;
    }

    pub unsafe fn open(name: *const c_char, oflag: c_int) -> c_int {
        #[cfg(target_os = "macos")]
        return unsafe {
            let previous = umask(0);
            let fd = shm_open(name, oflag, 0o666 as std::ffi::c_uint);
            umask(previous);
            fd
        };
        #[cfg(not(target_os = "macos"))]
        return unsafe { shm_open(name, oflag, 0o666) };
    }
}

#[cfg(unix)]
fn posix_name(name: &str) -> io::Result<std::ffi::CString> {
    check_name(name)?;
    Ok(std::ffi::CString::new(format!("/{name}")).unwrap())
}

#[cfg(unix)]
impl SharedRegion {
    pub fn open_or_create(name: &str, len: usize) -> io::Result<Self> {
        let path = posix_name(name)?;
        let fd = unsafe { sys::open(path.as_ptr(), sys::O_RDWR | sys::O_CREAT | sys::O_EXCL) };
        let (fd, created) = if fd >= 0 {
            (fd, true)
        } else {
            let err = io::Error::last_os_error();
            if err.kind() != io::ErrorKind::AlreadyExists {
                return Err(err);
            }
            let fd = unsafe { sys::open(path.as_ptr(), sys::O_RDWR) };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            (fd, false)
        };
        let result = Self::map(fd, len, created);
        unsafe { sys::close(fd) };
        if result.is_err() && created {
            unsafe { sys::shm_unlink(path.as_ptr()) };
        }
        result
    }

    fn map(fd: std::ffi::c_int, len: usize, created: bool) -> io::Result<Self> {
        if created {
            #[cfg(not(target_os = "macos"))]
            if unsafe { sys::fchmod(fd, 0o666) } != 0 {
                return Err(io::Error::last_os_error());
            }
            if unsafe { sys::ftruncate(fd, len as i64) } != 0 {
                return Err(io::Error::last_os_error());
            }
        } else {
            let mut stat = [0u8; 256];
            if unsafe { sys::fstat(fd, stat.as_mut_ptr()) } != 0 {
                return Err(io::Error::last_os_error());
            }
            let size_bytes = stat[sys::ST_SIZE_OFFSET..sys::ST_SIZE_OFFSET + 8].try_into().unwrap();
            if (i64::from_ne_bytes(size_bytes) as usize) < len {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "shared region smaller than requested",
                ));
            }
        }
        let ptr = unsafe { sys::mmap(std::ptr::null_mut(), len, sys::PROT_READ_WRITE, sys::MAP_SHARED, fd, 0) };
        if ptr as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            ptr: ptr as *mut u8,
            len,
            created,
        })
    }

    pub fn unlink(name: &str) -> io::Result<()> {
        let path = posix_name(name)?;
        if unsafe { sys::shm_unlink(path.as_ptr()) } != 0 {
            let err = io::Error::last_os_error();
            if err.kind() != io::ErrorKind::NotFound {
                return Err(err);
            }
        }
        Ok(())
    }
}

#[cfg(unix)]
impl Drop for SharedRegion {
    fn drop(&mut self) {
        unsafe { sys::munmap(self.ptr as *mut std::ffi::c_void, self.len) };
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;

    pub const PAGE_READWRITE: u32 = 0x04;
    pub const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
    pub const ERROR_ALREADY_EXISTS: u32 = 183;
    pub const INVALID_HANDLE_VALUE: *mut c_void = -1isize as *mut c_void;

    #[repr(C)]
    pub struct MemoryBasicInformation {
        pub base_address: *mut c_void,
        pub allocation_base: *mut c_void,
        pub allocation_protect: u32,
        pub partition_id: u16,
        pub region_size: usize,
        pub state: u32,
        pub protect: u32,
        pub kind: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn CreateFileMappingW(
            file: *mut c_void,
            attributes: *mut c_void,
            protect: u32,
            size_high: u32,
            size_low: u32,
            name: *const u16,
        ) -> *mut c_void;
        pub fn MapViewOfFile(
            mapping: *mut c_void,
            access: u32,
            offset_high: u32,
            offset_low: u32,
            len: usize,
        ) -> *mut c_void;
        pub fn UnmapViewOfFile(base: *const c_void) -> i32;
        pub fn VirtualQuery(address: *const c_void, info: *mut MemoryBasicInformation, len: usize) -> usize;
        pub fn CloseHandle(handle: *mut c_void) -> i32;
        pub fn GetLastError() -> u32;
    }
}

#[cfg(windows)]
impl SharedRegion {
    pub fn open_or_create(name: &str, len: usize) -> io::Result<Self> {
        check_name(name)?;
        let wide: Vec<u16> = format!("Local\\{name}").encode_utf16().chain(Some(0)).collect();
        let size = len as u64;
        let handle = unsafe {
            sys::CreateFileMappingW(
                sys::INVALID_HANDLE_VALUE,
                std::ptr::null_mut(),
                sys::PAGE_READWRITE,
                (size >> 32) as u32,
                size as u32,
                wide.as_ptr(),
            )
        };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let created = unsafe { sys::GetLastError() } != sys::ERROR_ALREADY_EXISTS;
        let ptr = unsafe { sys::MapViewOfFile(handle, sys::FILE_MAP_ALL_ACCESS, 0, 0, 0) };
        if ptr.is_null() {
            let err = io::Error::last_os_error();
            unsafe { sys::CloseHandle(handle) };
            return Err(err);
        }
        let region = Self {
            ptr: ptr as *mut u8,
            len,
            created,
            handle,
        };
        let mut info = std::mem::MaybeUninit::<sys::MemoryBasicInformation>::zeroed();
        unsafe { sys::VirtualQuery(ptr, info.as_mut_ptr(), size_of::<sys::MemoryBasicInformation>()) };
        if unsafe { info.assume_init() }.region_size < len {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "shared region smaller than requested",
            ));
        }
        Ok(region)
    }

    pub fn unlink(name: &str) -> io::Result<()> {
        check_name(name)
    }
}

#[cfg(windows)]
impl Drop for SharedRegion {
    fn drop(&mut self) {
        unsafe {
            sys::UnmapViewOfFile(self.ptr as *const std::ffi::c_void);
            sys::CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Consumer, Producer, init, region_len};

    fn unique(tag: &str) -> String {
        format!("vesper-t-{tag}-{}", std::process::id())
    }

    #[test]
    fn rejects_bad_names() {
        assert!(SharedRegion::open_or_create("", 64).is_err());
        assert!(SharedRegion::open_or_create("has/slash", 64).is_err());
        assert!(SharedRegion::open_or_create(&"x".repeat(31), 64).is_err());
    }

    #[test]
    fn second_open_sees_first_writes() {
        let name = unique("share");
        SharedRegion::unlink(&name).unwrap();
        let len = region_len(256);
        let mut writer = SharedRegion::open_or_create(&name, len).unwrap();
        assert!(writer.created());
        init(writer.bytes_mut(), 256).unwrap();
        let reader = SharedRegion::open_or_create(&name, len).unwrap();
        assert!(!reader.created());

        let mut tx = unsafe { Producer::attach(writer.as_mut_ptr(), writer.len()) }.unwrap();
        let mut rx = unsafe { Consumer::attach(reader.as_mut_ptr(), reader.len()) }.unwrap();
        assert_eq!(tx.push(&[0.25, -0.5, 1.0]), 3);
        let mut out = [0.0; 3];
        assert_eq!(rx.pop(&mut out), 3);
        assert_eq!(out, [0.25, -0.5, 1.0]);

        drop((writer, reader));
        SharedRegion::unlink(&name).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_existing_region_that_is_too_small() {
        let name = unique("small");
        SharedRegion::unlink(&name).unwrap();
        let first = SharedRegion::open_or_create(&name, 4096).unwrap();
        let err = SharedRegion::open_or_create(&name, 1 << 20).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        drop(first);
        SharedRegion::unlink(&name).unwrap();
    }
}
