use std::ffi::c_void;
use std::io;
use std::ptr::null_mut;

pub type HResult = i32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);

pub const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid(
    0xBCDE0395,
    0xE52F,
    0x467C,
    [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
);
pub const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid(
    0xA95664D2,
    0x9614,
    0x4F35,
    [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
);
pub const IID_IAUDIO_CLIENT: Guid = Guid(
    0x1CB9AD4C,
    0xDBFA,
    0x4C32,
    [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2],
);
pub const IID_IAUDIO_RENDER_CLIENT: Guid = Guid(
    0xF294ACFC,
    0x3146,
    0x4483,
    [0xA7, 0xBF, 0xAD, 0xDC, 0xA7, 0xC2, 0x60, 0xE2],
);
pub const IID_IAUDIO_CAPTURE_CLIENT: Guid = Guid(
    0xC8ADBD64,
    0xE71E,
    0x48A0,
    [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17],
);

pub const PKEY_DEVICE_FRIENDLY_NAME: PropertyKey = PropertyKey {
    fmtid: Guid(
        0xA45C254E,
        0xDF1C,
        0x4EFD,
        [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0],
    ),
    pid: 14,
};

pub const CLSCTX_ALL: u32 = 0x17;
pub const DEVICE_STATE_ACTIVE: u32 = 1;
pub const STGM_READ: u32 = 0;
pub const COINIT_MULTITHREADED: u32 = 0;
pub const RPC_E_CHANGED_MODE: HResult = 0x8001_0106_u32 as i32;

pub const E_RENDER: u32 = 0;
pub const E_CAPTURE: u32 = 1;
pub const E_CONSOLE: u32 = 0;

pub const AUDCLNT_SHAREMODE_SHARED: u32 = 0;
pub const AUDCLNT_STREAMFLAGS_LOOPBACK: u32 = 0x0002_0000;
pub const AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM: u32 = 0x8000_0000;
pub const AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY: u32 = 0x0800_0000;
pub const AUDCLNT_BUFFERFLAGS_SILENT: u32 = 0x2;

pub const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

#[repr(C, packed(2))]
pub struct WaveFormatEx {
    pub format_tag: u16,
    pub channels: u16,
    pub samples_per_sec: u32,
    pub avg_bytes_per_sec: u32,
    pub block_align: u16,
    pub bits_per_sample: u16,
    pub cb_size: u16,
}

#[repr(C)]
pub struct IUnknownVtbl {
    pub query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> HResult,
    pub add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    pub release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
pub struct IMMDeviceEnumeratorVtbl {
    pub unknown: IUnknownVtbl,
    pub enum_audio_endpoints: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> HResult,
    pub get_default_audio_endpoint: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> HResult,
    pub get_device: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HResult,
    pub register_endpoint_notification_callback: usize,
    pub unregister_endpoint_notification_callback: usize,
}

#[repr(C)]
pub struct IMMDeviceVtbl {
    pub unknown: IUnknownVtbl,
    pub activate: unsafe extern "system" fn(*mut c_void, *const Guid, u32, *mut c_void, *mut *mut c_void) -> HResult,
    pub open_property_store: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HResult,
    pub get_id: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HResult,
    pub get_state: usize,
}

#[repr(C)]
pub struct IMMDeviceCollectionVtbl {
    pub unknown: IUnknownVtbl,
    pub get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult,
    pub item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HResult,
}

#[repr(C)]
pub struct PropertyKey {
    pub fmtid: Guid,
    pub pid: u32,
}

#[repr(C)]
pub struct PropVariant {
    pub vt: u16,
    pub reserved: [u16; 3],
    pub value: *mut u16,
    pub extra: usize,
}

#[repr(C)]
pub struct IPropertyStoreVtbl {
    pub unknown: IUnknownVtbl,
    pub get_count: usize,
    pub get_at: usize,
    pub get_value: unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> HResult,
    pub set_value: usize,
    pub commit: usize,
}

#[repr(C)]
pub struct IAudioClientVtbl {
    pub unknown: IUnknownVtbl,
    pub initialize:
        unsafe extern "system" fn(*mut c_void, u32, u32, i64, i64, *const WaveFormatEx, *const Guid) -> HResult,
    pub get_buffer_size: unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult,
    pub get_stream_latency: usize,
    pub get_current_padding: unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult,
    pub is_format_supported: usize,
    pub get_mix_format: usize,
    pub get_device_period: usize,
    pub start: unsafe extern "system" fn(*mut c_void) -> HResult,
    pub stop: unsafe extern "system" fn(*mut c_void) -> HResult,
    pub reset: usize,
    pub set_event_handle: usize,
    pub get_service: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> HResult,
}

#[repr(C)]
pub struct IAudioRenderClientVtbl {
    pub unknown: IUnknownVtbl,
    pub get_buffer: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u8) -> HResult,
    pub release_buffer: unsafe extern "system" fn(*mut c_void, u32, u32) -> HResult,
}

#[repr(C)]
pub struct IAudioCaptureClientVtbl {
    pub unknown: IUnknownVtbl,
    pub get_buffer:
        unsafe extern "system" fn(*mut c_void, *mut *mut u8, *mut u32, *mut u32, *mut u64, *mut u64) -> HResult,
    pub release_buffer: unsafe extern "system" fn(*mut c_void, u32) -> HResult,
    pub get_next_packet_size: unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult,
}

#[link(name = "ole32")]
unsafe extern "system" {
    pub fn CoTaskMemFree(ptr: *mut c_void);
    pub fn PropVariantClear(value: *mut PropVariant) -> HResult;
    pub fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> HResult;
    pub fn CoCreateInstance(
        clsid: *const Guid,
        outer: *mut c_void,
        context: u32,
        iid: *const Guid,
        out: *mut *mut c_void,
    ) -> HResult;
}

pub fn check(hr: HResult, what: &str) -> io::Result<()> {
    if hr < 0 {
        Err(io::Error::other(format!("{what} failed: HRESULT 0x{:08X}", hr as u32)))
    } else {
        Ok(())
    }
}

pub struct Com<V> {
    ptr: *mut c_void,
    _vtbl: std::marker::PhantomData<V>,
}

unsafe impl<V> Send for Com<V> {}

impl<V> Com<V> {
    pub unsafe fn from_raw(ptr: *mut c_void) -> io::Result<Self> {
        if ptr.is_null() {
            return Err(io::Error::other("COM call returned a null interface"));
        }
        Ok(Self {
            ptr,
            _vtbl: std::marker::PhantomData,
        })
    }

    pub fn as_raw(&self) -> *mut c_void {
        self.ptr
    }

    pub fn vtbl(&self) -> &V {
        unsafe { &**(self.ptr as *mut *const V) }
    }
}

impl<V> Drop for Com<V> {
    fn drop(&mut self) {
        unsafe {
            let unknown = &**(self.ptr as *mut *const IUnknownVtbl);
            (unknown.release)(self.ptr);
        }
    }
}

pub fn initialize() -> io::Result<()> {
    let hr = unsafe { CoInitializeEx(null_mut(), COINIT_MULTITHREADED) };
    if hr == RPC_E_CHANGED_MODE {
        return Ok(());
    }
    check(hr, "CoInitializeEx")
}

pub fn device_enumerator() -> io::Result<Com<IMMDeviceEnumeratorVtbl>> {
    let mut out = null_mut();
    let hr = unsafe {
        CoCreateInstance(
            &CLSID_MM_DEVICE_ENUMERATOR,
            null_mut(),
            CLSCTX_ALL,
            &IID_IMM_DEVICE_ENUMERATOR,
            &mut out,
        )
    };
    check(hr, "CoCreateInstance(MMDeviceEnumerator)")?;
    unsafe { Com::from_raw(out) }
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

pub unsafe fn from_wide(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let len = (0..).take_while(|&i| unsafe { *ptr.add(i) } != 0).count();
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) })
}
