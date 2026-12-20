use crate::io;
use crate::objects::{self, PropertyAddress, status};
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

type OSStatus = i32;
type Driver = *mut c_void;
type CFTypeRef = *const c_void;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct UuidBytes([u8; 16]);

const PLUGIN_TYPE_UUID: UuidBytes = UuidBytes(crate::bundle::PLUGIN_TYPE_UUID_BYTES);
const DRIVER_INTERFACE_UUID: UuidBytes = UuidBytes([
    0xEE, 0xA5, 0x77, 0x3D, 0xCC, 0x43, 0x49, 0xF1, 0x8E, 0x00, 0x8F, 0x96, 0xE7, 0xD2, 0x3B, 0x17,
]);
const IUNKNOWN_UUID: UuidBytes = UuidBytes([0, 0, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const E_NOINTERFACE: i32 = 0x8000_0004_u32 as i32;
const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFUUIDGetUUIDBytes(uuid: CFTypeRef) -> UuidBytes;
    fn CFStringCreateWithCString(allocator: CFTypeRef, text: *const c_char, encoding: u32) -> CFTypeRef;
    fn CFStringGetCString(text: CFTypeRef, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
}

#[repr(C)]
struct DriverVtbl {
    reserved: *const c_void,
    query_interface: unsafe extern "C" fn(*mut c_void, UuidBytes, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "C" fn(*mut c_void) -> u32,
    release: unsafe extern "C" fn(*mut c_void) -> u32,
    initialize: unsafe extern "C" fn(Driver, *mut c_void) -> OSStatus,
    create_device: unsafe extern "C" fn(Driver, CFTypeRef, *const c_void, *mut u32) -> OSStatus,
    destroy_device: unsafe extern "C" fn(Driver, u32) -> OSStatus,
    add_device_client: unsafe extern "C" fn(Driver, u32, *const c_void) -> OSStatus,
    remove_device_client: unsafe extern "C" fn(Driver, u32, *const c_void) -> OSStatus,
    perform_configuration_change: unsafe extern "C" fn(Driver, u32, u64, *mut c_void) -> OSStatus,
    abort_configuration_change: unsafe extern "C" fn(Driver, u32, u64, *mut c_void) -> OSStatus,
    has_property: unsafe extern "C" fn(Driver, u32, i32, *const PropertyAddress) -> u8,
    is_property_settable: unsafe extern "C" fn(Driver, u32, i32, *const PropertyAddress, *mut u8) -> OSStatus,
    get_property_data_size:
        unsafe extern "C" fn(Driver, u32, i32, *const PropertyAddress, u32, *const c_void, *mut u32) -> OSStatus,
    get_property_data: unsafe extern "C" fn(
        Driver,
        u32,
        i32,
        *const PropertyAddress,
        u32,
        *const c_void,
        u32,
        *mut u32,
        *mut c_void,
    ) -> OSStatus,
    set_property_data: unsafe extern "C" fn(
        Driver,
        u32,
        i32,
        *const PropertyAddress,
        u32,
        *const c_void,
        u32,
        *const c_void,
    ) -> OSStatus,
    start_io: unsafe extern "C" fn(Driver, u32, u32) -> OSStatus,
    stop_io: unsafe extern "C" fn(Driver, u32, u32) -> OSStatus,
    get_zero_timestamp: unsafe extern "C" fn(Driver, u32, u32, *mut f64, *mut u64, *mut u64) -> OSStatus,
    will_do_io_operation: unsafe extern "C" fn(Driver, u32, u32, u32, *mut u8, *mut u8) -> OSStatus,
    begin_io_operation: unsafe extern "C" fn(Driver, u32, u32, u32, u32, *const c_void) -> OSStatus,
    do_io_operation:
        unsafe extern "C" fn(Driver, u32, u32, u32, u32, u32, *const c_void, *mut c_void, *mut c_void) -> OSStatus,
    end_io_operation: unsafe extern "C" fn(Driver, u32, u32, u32, u32, *const c_void) -> OSStatus,
}

struct DriverRef(*const DriverVtbl);
unsafe impl Sync for DriverVtbl {}
unsafe impl Sync for DriverRef {}

static VTABLE: DriverVtbl = DriverVtbl {
    reserved: std::ptr::null(),
    query_interface,
    add_ref,
    release,
    initialize,
    create_device,
    destroy_device,
    add_device_client,
    remove_device_client,
    perform_configuration_change,
    abort_configuration_change,
    has_property,
    is_property_settable,
    get_property_data_size,
    get_property_data,
    set_property_data,
    start_io,
    stop_io,
    get_zero_timestamp,
    will_do_io_operation,
    begin_io_operation,
    do_io_operation,
    end_io_operation,
};
static DRIVER: DriverRef = DriverRef(&VTABLE);
static REFS: AtomicU32 = AtomicU32::new(1);
static HOST: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

fn driver_ptr() -> *mut c_void {
    (&raw const DRIVER) as *mut c_void
}

fn is_driver(driver: *mut c_void) -> bool {
    driver == driver_ptr() && std::ptr::eq(unsafe { (*(driver as *const DriverRef)).0 }, &VTABLE)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn VesperDriverFactory(_allocator: CFTypeRef, requested_type: CFTypeRef) -> *mut c_void {
    if unsafe { CFUUIDGetUUIDBytes(requested_type) } == PLUGIN_TYPE_UUID {
        driver_ptr()
    } else {
        std::ptr::null_mut()
    }
}

unsafe extern "C" fn query_interface(driver: *mut c_void, uuid: UuidBytes, out: *mut *mut c_void) -> i32 {
    if !is_driver(driver) || out.is_null() {
        return status::BAD_OBJECT;
    }
    if uuid == IUNKNOWN_UUID || uuid == DRIVER_INTERFACE_UUID {
        REFS.fetch_add(1, Ordering::AcqRel);
        unsafe { *out = driver };
        return 0;
    }
    E_NOINTERFACE
}

unsafe extern "C" fn add_ref(_: *mut c_void) -> u32 {
    REFS.fetch_add(1, Ordering::AcqRel) + 1
}

unsafe extern "C" fn release(_: *mut c_void) -> u32 {
    REFS.fetch_sub(1, Ordering::AcqRel).saturating_sub(1)
}

unsafe extern "C" fn initialize(_: Driver, host: *mut c_void) -> OSStatus {
    HOST.store(host, Ordering::Release);
    io::initialize();
    status::OK
}

unsafe extern "C" fn create_device(_: Driver, _: CFTypeRef, _: *const c_void, _: *mut u32) -> OSStatus {
    status::UNSUPPORTED_OPERATION
}

unsafe extern "C" fn destroy_device(_: Driver, _: u32) -> OSStatus {
    status::UNSUPPORTED_OPERATION
}

unsafe extern "C" fn add_device_client(_: Driver, _: u32, _: *const c_void) -> OSStatus {
    status::OK
}

unsafe extern "C" fn remove_device_client(_: Driver, _: u32, _: *const c_void) -> OSStatus {
    status::OK
}

unsafe extern "C" fn perform_configuration_change(_: Driver, _: u32, _: u64, _: *mut c_void) -> OSStatus {
    status::OK
}

unsafe extern "C" fn abort_configuration_change(_: Driver, _: u32, _: u64, _: *mut c_void) -> OSStatus {
    status::OK
}

fn qualifier_uid(size: u32, data: *const c_void) -> Option<String> {
    if data.is_null() || (size as usize) < size_of::<CFTypeRef>() {
        return None;
    }
    let text = unsafe { *(data as *const CFTypeRef) };
    if text.is_null() {
        return None;
    }
    let mut buffer = [0 as c_char; 256];
    if unsafe {
        CFStringGetCString(
            text,
            buffer.as_mut_ptr(),
            buffer.len() as isize,
            CF_STRING_ENCODING_UTF8,
        )
    } == 0
    {
        return None;
    }
    Some(
        unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) }
            .to_string_lossy()
            .into_owned(),
    )
}

fn lookup(object: u32, address: *const PropertyAddress, qualifier: Option<String>) -> Result<objects::Value, OSStatus> {
    if !objects::is_object(object) || address.is_null() {
        return Err(status::BAD_OBJECT);
    }
    let address = unsafe { &*address };
    objects::property(object, address, qualifier.as_deref(), io::is_running(object)).ok_or(status::UNKNOWN_PROPERTY)
}

fn make_cf_string(text: &str) -> usize {
    let text = std::ffi::CString::new(text).unwrap_or_default();
    unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), CF_STRING_ENCODING_UTF8) as usize }
}

unsafe extern "C" fn has_property(_: Driver, object: u32, _: i32, address: *const PropertyAddress) -> u8 {
    lookup(object, address, None).is_ok() as u8
}

unsafe extern "C" fn is_property_settable(
    _: Driver,
    object: u32,
    _: i32,
    address: *const PropertyAddress,
    out: *mut u8,
) -> OSStatus {
    match lookup(object, address, None) {
        Ok(_) if !out.is_null() => {
            unsafe { *out = 0 };
            status::OK
        }
        Ok(_) => status::ILLEGAL_OPERATION,
        Err(code) => code,
    }
}

unsafe extern "C" fn get_property_data_size(
    _: Driver,
    object: u32,
    _: i32,
    address: *const PropertyAddress,
    qualifier_size: u32,
    qualifier: *const c_void,
    out: *mut u32,
) -> OSStatus {
    match lookup(object, address, qualifier_uid(qualifier_size, qualifier)) {
        Ok(value) if !out.is_null() => {
            unsafe { *out = value.size() as u32 };
            status::OK
        }
        Ok(_) => status::ILLEGAL_OPERATION,
        Err(code) => code,
    }
}

unsafe extern "C" fn get_property_data(
    _: Driver,
    object: u32,
    _: i32,
    address: *const PropertyAddress,
    qualifier_size: u32,
    qualifier: *const c_void,
    data_size: u32,
    out_size: *mut u32,
    out: *mut c_void,
) -> OSStatus {
    let value = match lookup(object, address, qualifier_uid(qualifier_size, qualifier)) {
        Ok(value) => value,
        Err(code) => return code,
    };
    if out.is_null() || out_size.is_null() {
        return status::ILLEGAL_OPERATION;
    }
    let buffer = unsafe { std::slice::from_raw_parts_mut(out as *mut u8, data_size as usize) };
    match value.write(buffer, &make_cf_string) {
        Ok(written) => {
            unsafe { *out_size = written as u32 };
            status::OK
        }
        Err(code) => code,
    }
}

unsafe extern "C" fn set_property_data(
    _: Driver,
    object: u32,
    _: i32,
    address: *const PropertyAddress,
    _: u32,
    _: *const c_void,
    _: u32,
    _: *const c_void,
) -> OSStatus {
    match lookup(object, address, None) {
        Ok(_) => status::UNSUPPORTED_OPERATION,
        Err(code) => code,
    }
}

unsafe extern "C" fn start_io(_: Driver, device: u32, _: u32) -> OSStatus {
    io::start(device)
}

unsafe extern "C" fn stop_io(_: Driver, device: u32, _: u32) -> OSStatus {
    io::stop(device)
}

unsafe extern "C" fn get_zero_timestamp(
    _: Driver,
    device: u32,
    _: u32,
    sample_time: *mut f64,
    host_time: *mut u64,
    seed: *mut u64,
) -> OSStatus {
    match io::zero_timestamp(device) {
        Some((sample, host)) => {
            unsafe {
                *sample_time = sample;
                *host_time = host;
                *seed = 1;
            }
            status::OK
        }
        None => status::BAD_OBJECT,
    }
}

unsafe extern "C" fn will_do_io_operation(
    _: Driver,
    device: u32,
    _: u32,
    operation: u32,
    will_do: *mut u8,
    in_place: *mut u8,
) -> OSStatus {
    unsafe {
        *will_do = io::will_do(device, operation) as u8;
        *in_place = 1;
    }
    status::OK
}

unsafe extern "C" fn begin_io_operation(_: Driver, _: u32, _: u32, _: u32, _: u32, _: *const c_void) -> OSStatus {
    status::OK
}

unsafe extern "C" fn do_io_operation(
    _: Driver,
    device: u32,
    _: u32,
    _: u32,
    operation: u32,
    frames: u32,
    _: *const c_void,
    main_buffer: *mut c_void,
    _: *mut c_void,
) -> OSStatus {
    if main_buffer.is_null() {
        return status::OK;
    }
    let samples = frames as usize * objects::CHANNELS as usize;
    let buffer = unsafe { std::slice::from_raw_parts_mut(main_buffer as *mut f32, samples) };
    io::transfer(device, operation, buffer);
    status::OK
}

unsafe extern "C" fn end_io_operation(_: Driver, _: u32, _: u32, _: u32, _: u32, _: *const c_void) -> OSStatus {
    status::OK
}
