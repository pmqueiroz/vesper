use super::com::*;
use crate::{Device, DeviceKind};
use std::io;
use std::ptr::null_mut;

pub fn flow(kind: DeviceKind) -> u32 {
    match kind {
        DeviceKind::Output => E_RENDER,
        DeviceKind::Input => E_CAPTURE,
    }
}

pub fn open(kind: DeviceKind, id: Option<&str>) -> io::Result<Com<IMMDeviceVtbl>> {
    let enumerator = device_enumerator()?;
    let mut raw = null_mut();
    match id {
        Some(id) => {
            let id = wide(id);
            let hr = unsafe { (enumerator.vtbl().get_device)(enumerator.as_raw(), id.as_ptr(), &mut raw) };
            check(hr, "IMMDeviceEnumerator::GetDevice")?;
        }
        None => {
            let hr = unsafe {
                (enumerator.vtbl().get_default_audio_endpoint)(enumerator.as_raw(), flow(kind), E_CONSOLE, &mut raw)
            };
            check(hr, "GetDefaultAudioEndpoint")?;
        }
    }
    unsafe { Com::from_raw(raw) }
}

fn describe(device: &Com<IMMDeviceVtbl>) -> io::Result<Device> {
    let mut raw_id = null_mut();
    check(
        unsafe { (device.vtbl().get_id)(device.as_raw(), &mut raw_id) },
        "IMMDevice::GetId",
    )?;
    let id = unsafe { from_wide(raw_id) };
    unsafe { CoTaskMemFree(raw_id.cast()) };

    let mut raw = null_mut();
    check(
        unsafe { (device.vtbl().open_property_store)(device.as_raw(), STGM_READ, &mut raw) },
        "IMMDevice::OpenPropertyStore",
    )?;
    let store: Com<IPropertyStoreVtbl> = unsafe { Com::from_raw(raw)? };
    let mut value = PropVariant {
        vt: 0,
        reserved: [0; 3],
        value: null_mut(),
        extra: 0,
    };
    check(
        unsafe { (store.vtbl().get_value)(store.as_raw(), &PKEY_DEVICE_FRIENDLY_NAME, &mut value) },
        "IPropertyStore::GetValue",
    )?;
    let name = unsafe { from_wide(value.value) };
    unsafe { PropVariantClear(&mut value) };
    Ok(Device {
        name: if name.is_empty() { id.clone() } else { name },
        id,
    })
}

pub fn list(kind: DeviceKind) -> io::Result<Vec<Device>> {
    let enumerator = device_enumerator()?;
    let mut raw = null_mut();
    let hr = unsafe {
        (enumerator.vtbl().enum_audio_endpoints)(enumerator.as_raw(), flow(kind), DEVICE_STATE_ACTIVE, &mut raw)
    };
    check(hr, "IMMDeviceEnumerator::EnumAudioEndpoints")?;
    let collection: Com<IMMDeviceCollectionVtbl> = unsafe { Com::from_raw(raw)? };
    let mut count = 0;
    check(
        unsafe { (collection.vtbl().get_count)(collection.as_raw(), &mut count) },
        "IMMDeviceCollection::GetCount",
    )?;
    let mut devices = Vec::with_capacity(count as usize);
    for index in 0..count {
        let mut raw = null_mut();
        check(
            unsafe { (collection.vtbl().item)(collection.as_raw(), index, &mut raw) },
            "IMMDeviceCollection::Item",
        )?;
        let device: Com<IMMDeviceVtbl> = unsafe { Com::from_raw(raw)? };
        devices.push(describe(&device)?);
    }
    Ok(devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn com_layouts_match_windows() {
        assert_eq!(size_of::<PropVariant>(), 24);
        assert_eq!(std::mem::offset_of!(PropVariant, value), 8);
        assert_eq!(size_of::<PropertyKey>(), 20);
        assert_eq!(wide("ab"), [97, 98, 0]);
        assert_eq!(unsafe { from_wide(wide("héllo").as_ptr()) }, "héllo");
    }
}
