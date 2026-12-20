use std::ffi::{c_char, c_void};
use std::io;

pub type OSStatus = i32;
pub type CFTypeRef = *const c_void;
pub type AudioQueueRef = *mut c_void;

pub const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

pub const SYSTEM_OBJECT: u32 = 1;
pub const SCOPE_GLOBAL: u32 = fourcc(b"glob");
pub const DEFAULT_OUTPUT_DEVICE: u32 = fourcc(b"dOut");
pub const DEFAULT_SYSTEM_OUTPUT_DEVICE: u32 = fourcc(b"sOut");
pub const DEFAULT_INPUT_DEVICE: u32 = fourcc(b"dIn ");
pub const DEVICE_UID: u32 = fourcc(b"uid ");
pub const HARDWARE_DEVICES: u32 = fourcc(b"dev#");
pub const OBJECT_NAME: u32 = fourcc(b"lnam");
pub const DEVICE_STREAMS: u32 = fourcc(b"stm#");
pub const SCOPE_OUTPUT: u32 = fourcc(b"outp");
pub const SCOPE_INPUT: u32 = fourcc(b"inpt");
pub const QUEUE_CURRENT_DEVICE: u32 = fourcc(b"aqcd");
const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

#[repr(C)]
pub struct PropertyAddress {
    pub selector: u32,
    pub scope: u32,
    pub element: u32,
}

#[repr(C)]
pub struct StreamFormat {
    pub sample_rate: f64,
    pub format_id: u32,
    pub format_flags: u32,
    pub bytes_per_packet: u32,
    pub frames_per_packet: u32,
    pub bytes_per_frame: u32,
    pub channels_per_frame: u32,
    pub bits_per_channel: u32,
    pub reserved: u32,
}

#[repr(C)]
pub struct AudioQueueBuffer {
    pub capacity: u32,
    pub data: *mut c_void,
    pub byte_size: u32,
    pub user_data: *mut c_void,
    pub packet_description_capacity: u32,
    pub packet_descriptions: *mut c_void,
    pub packet_description_count: u32,
}

pub type OutputCallback = unsafe extern "C" fn(*mut c_void, AudioQueueRef, *mut AudioQueueBuffer);
pub type InputCallback =
    unsafe extern "C" fn(*mut c_void, AudioQueueRef, *mut AudioQueueBuffer, *const c_void, u32, *const c_void);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithBytes(
        allocator: CFTypeRef,
        bytes: *const u8,
        len: isize,
        encoding: u32,
        external: u8,
    ) -> CFTypeRef;
    fn CFStringGetCString(text: CFTypeRef, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
    pub fn CFRelease(object: CFTypeRef);
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const PropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        data_size: *mut u32,
        data: *mut c_void,
    ) -> OSStatus;
    fn AudioObjectGetPropertyDataSize(
        object: u32,
        address: *const PropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        data_size: *mut u32,
    ) -> OSStatus;
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    pub fn AudioQueueNewOutput(
        format: *const StreamFormat,
        callback: OutputCallback,
        user_data: *mut c_void,
        run_loop: CFTypeRef,
        run_loop_mode: CFTypeRef,
        flags: u32,
        queue: *mut AudioQueueRef,
    ) -> OSStatus;
    pub fn AudioQueueNewInput(
        format: *const StreamFormat,
        callback: InputCallback,
        user_data: *mut c_void,
        run_loop: CFTypeRef,
        run_loop_mode: CFTypeRef,
        flags: u32,
        queue: *mut AudioQueueRef,
    ) -> OSStatus;
    pub fn AudioQueueAllocateBuffer(queue: AudioQueueRef, size: u32, buffer: *mut *mut AudioQueueBuffer) -> OSStatus;
    pub fn AudioQueueEnqueueBuffer(
        queue: AudioQueueRef,
        buffer: *mut AudioQueueBuffer,
        descriptions: u32,
        description: *const c_void,
    ) -> OSStatus;
    pub fn AudioQueueSetProperty(queue: AudioQueueRef, id: u32, data: *const c_void, size: u32) -> OSStatus;
    pub fn AudioQueueStart(queue: AudioQueueRef, start: *const c_void) -> OSStatus;
    pub fn AudioQueueDispose(queue: AudioQueueRef, immediate: u8) -> OSStatus;
}

pub fn check(status: OSStatus, what: &str) -> io::Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("{what} failed: OSStatus {status}")))
    }
}

pub fn global(selector: u32) -> PropertyAddress {
    PropertyAddress {
        selector,
        scope: SCOPE_GLOBAL,
        element: 0,
    }
}

pub fn default_device(selector: u32) -> io::Result<u32> {
    let mut device = 0u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM_OBJECT,
            &global(selector),
            0,
            std::ptr::null(),
            &mut size,
            (&raw mut device).cast(),
        )
    };
    check(status, "AudioObjectGetPropertyData(default device)")?;
    Ok(device)
}

pub struct CFString(pub CFTypeRef);

impl Drop for CFString {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

impl CFString {
    pub fn new(text: &str) -> io::Result<Self> {
        let raw = unsafe {
            CFStringCreateWithBytes(
                std::ptr::null(),
                text.as_ptr(),
                text.len() as isize,
                CF_STRING_ENCODING_UTF8,
                0,
            )
        };
        if raw.is_null() {
            return Err(io::Error::other("CFStringCreateWithBytes failed"));
        }
        Ok(Self(raw))
    }

    pub fn to_string_lossy(&self) -> String {
        let mut buffer = [0 as c_char; 256];
        if unsafe {
            CFStringGetCString(
                self.0,
                buffer.as_mut_ptr(),
                buffer.len() as isize,
                CF_STRING_ENCODING_UTF8,
            )
        } == 0
        {
            return String::new();
        }
        unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }
}

fn string_property(object: u32, selector: u32) -> io::Result<CFString> {
    let mut value: CFTypeRef = std::ptr::null();
    let mut size = size_of::<CFTypeRef>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            &global(selector),
            0,
            std::ptr::null(),
            &mut size,
            (&raw mut value).cast(),
        )
    };
    check(status, "AudioObjectGetPropertyData(string)")?;
    Ok(CFString(value))
}

pub fn device_uid(device: u32) -> io::Result<CFString> {
    string_property(device, DEVICE_UID)
}

pub fn device_name(device: u32) -> io::Result<CFString> {
    string_property(device, OBJECT_NAME)
}

fn property_size(object: u32, address: &PropertyAddress) -> io::Result<u32> {
    let mut size = 0u32;
    let status = unsafe { AudioObjectGetPropertyDataSize(object, address, 0, std::ptr::null(), &mut size) };
    check(status, "AudioObjectGetPropertyDataSize")?;
    Ok(size)
}

pub fn all_devices() -> io::Result<Vec<u32>> {
    let address = global(HARDWARE_DEVICES);
    let mut size = property_size(SYSTEM_OBJECT, &address)?;
    let mut devices = vec![0u32; size as usize / size_of::<u32>()];
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM_OBJECT,
            &address,
            0,
            std::ptr::null(),
            &mut size,
            devices.as_mut_ptr().cast(),
        )
    };
    check(status, "AudioObjectGetPropertyData(devices)")?;
    devices.truncate(size as usize / size_of::<u32>());
    Ok(devices)
}

pub fn has_streams(device: u32, scope: u32) -> bool {
    let address = PropertyAddress {
        selector: DEVICE_STREAMS,
        scope,
        element: 0,
    };
    property_size(device, &address).is_ok_and(|size| size > 0)
}
