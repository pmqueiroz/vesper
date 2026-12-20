use super::com::*;
use std::ffi::c_void;
use std::io;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex};

const IID_IUNKNOWN: Guid = Guid(0x00000000, 0x0000, 0x0000, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IAGILE_OBJECT: Guid = Guid(
    0x94EA2B94,
    0xE9CC,
    0x49E0,
    [0xC0, 0xFF, 0xEE, 0x64, 0xCA, 0x8F, 0x5B, 0x90],
);
const IID_COMPLETION_HANDLER: Guid = Guid(
    0x41D949AB,
    0x9862,
    0x444A,
    [0x80, 0xF6, 0xC2, 0x61, 0x33, 0x4D, 0xA5, 0xEB],
);
const E_NOINTERFACE: HResult = 0x8000_4002_u32 as i32;
const VT_BLOB: u16 = 65;
const AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK: u32 = 1;
const PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE: u32 = 1;

#[repr(C)]
struct ActivationParams {
    activation_type: u32,
    target_process_id: u32,
    loopback_mode: u32,
}

#[repr(C)]
struct PropVariantBlob {
    vt: u16,
    reserved: [u16; 3],
    size: u32,
    data: *mut c_void,
}

#[repr(C)]
struct AsyncOperationVtbl {
    unknown: IUnknownVtbl,
    get_activate_result: unsafe extern "system" fn(*mut c_void, *mut HResult, *mut *mut c_void) -> HResult,
}

#[repr(C)]
struct HandlerVtbl {
    unknown: IUnknownVtbl,
    activate_completed: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HResult,
}

#[repr(C)]
struct Handler {
    vtbl: *const HandlerVtbl,
    refs: AtomicU32,
    done: Mutex<bool>,
    signal: Condvar,
}

fn same(a: &Guid, b: &Guid) -> bool {
    a.0 == b.0 && a.1 == b.1 && a.2 == b.2 && a.3 == b.3
}

unsafe extern "system" fn query_interface(this: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> HResult {
    let iid = unsafe { &*iid };
    if [IID_IUNKNOWN, IID_IAGILE_OBJECT, IID_COMPLETION_HANDLER]
        .iter()
        .any(|known| same(known, iid))
    {
        unsafe {
            add_ref(this);
            *out = this;
        }
        0
    } else {
        unsafe { *out = null_mut() };
        E_NOINTERFACE
    }
}

unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
    unsafe { &*(this as *const Handler) }
        .refs
        .fetch_add(1, Ordering::AcqRel)
        + 1
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    let remaining = unsafe { &*(this as *const Handler) }
        .refs
        .fetch_sub(1, Ordering::AcqRel)
        - 1;
    if remaining == 0 {
        drop(unsafe { Box::from_raw(this as *mut Handler) });
    }
    remaining
}

unsafe extern "system" fn activate_completed(this: *mut c_void, _operation: *mut c_void) -> HResult {
    let handler = unsafe { &*(this as *const Handler) };
    *handler.done.lock().unwrap() = true;
    handler.signal.notify_all();
    0
}

static HANDLER_VTBL: HandlerVtbl = HandlerVtbl {
    unknown: IUnknownVtbl {
        query_interface,
        add_ref,
        release,
    },
    activate_completed,
};

#[link(name = "mmdevapi", kind = "raw-dylib")]
unsafe extern "system" {
    fn ActivateAudioInterfaceAsync(
        device_path: *const u16,
        iid: *const Guid,
        params: *const PropVariantBlob,
        handler: *mut c_void,
        operation: *mut *mut c_void,
    ) -> HResult;
}

pub fn process_loopback_client() -> io::Result<Com<IAudioClientVtbl>> {
    let path: Vec<u16> = "VAD\\Process_Loopback".encode_utf16().chain(Some(0)).collect();
    let mut params = ActivationParams {
        activation_type: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        target_process_id: std::process::id(),
        loopback_mode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    };
    let blob = PropVariantBlob {
        vt: VT_BLOB,
        reserved: [0; 3],
        size: size_of::<ActivationParams>() as u32,
        data: (&raw mut params).cast(),
    };
    let handler = Box::into_raw(Box::new(Handler {
        vtbl: &HANDLER_VTBL,
        refs: AtomicU32::new(1),
        done: Mutex::new(false),
        signal: Condvar::new(),
    }));
    let handler_com: Com<HandlerVtbl> = unsafe { Com::from_raw(handler.cast())? };

    let mut raw_operation = null_mut();
    let hr = unsafe {
        ActivateAudioInterfaceAsync(
            path.as_ptr(),
            &IID_IAUDIO_CLIENT,
            &blob,
            handler.cast(),
            &mut raw_operation,
        )
    };
    check(hr, "ActivateAudioInterfaceAsync")?;
    let operation: Com<AsyncOperationVtbl> = unsafe { Com::from_raw(raw_operation)? };

    let state = unsafe { &*handler };
    let mut done = state.done.lock().unwrap();
    while !*done {
        done = state.signal.wait(done).unwrap();
    }
    drop(done);
    drop(handler_com);

    let (mut activate_hr, mut client) = (0, null_mut());
    let hr = unsafe { (operation.vtbl().get_activate_result)(operation.as_raw(), &mut activate_hr, &mut client) };
    check(hr, "GetActivateResult")?;
    check(activate_hr, "process loopback activation")?;
    unsafe { Com::from_raw(client) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_structs_match_c_layout() {
        assert_eq!(size_of::<ActivationParams>(), 12);
        assert_eq!(size_of::<PropVariantBlob>(), 24);
        assert_eq!(std::mem::offset_of!(PropVariantBlob, data), 16);
    }
}
