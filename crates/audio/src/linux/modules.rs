use super::dl::Library;
use crate::{Device, DeviceKind};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io;

pub const SPEAKER_SINK: &str = "vesper_speaker";
pub const MIC_FEED_SINK: &str = "vesper_mic_feed";
pub const MIC_SOURCE: &str = "vesper_mic";
const DUMMY_SINK: &str = "auto_null";

const PA_CONTEXT_NOAUTOSPAWN: c_int = 1;
const PA_CONTEXT_READY: c_int = 4;
const PA_CONTEXT_FAILED: c_int = 5;
const PA_CONTEXT_TERMINATED: c_int = 6;
const PA_OPERATION_RUNNING: c_int = 0;
const PA_INVALID_INDEX: u32 = u32::MAX;

#[repr(C)]
struct ModuleInfo {
    index: u32,
    name: *const c_char,
    argument: *const c_char,
}

#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct ServerInfo {
    user_name: *const c_char,
    host_name: *const c_char,
    server_version: *const c_char,
    server_name: *const c_char,
    sample_spec: SampleSpec,
    default_sink_name: *const c_char,
    default_source_name: *const c_char,
}

#[repr(C)]
struct DeviceInfo {
    name: *const c_char,
    index: u32,
    description: *const c_char,
}

type DeviceInfoCb = unsafe extern "C" fn(*mut c_void, *const DeviceInfo, c_int, *mut c_void);
type ServerInfoCb = unsafe extern "C" fn(*mut c_void, *const ServerInfo, *mut c_void);
type IndexCb = unsafe extern "C" fn(*mut c_void, u32, *mut c_void);
type SuccessCb = unsafe extern "C" fn(*mut c_void, c_int, *mut c_void);
type ModuleInfoCb = unsafe extern "C" fn(*mut c_void, *const ModuleInfo, c_int, *mut c_void);

struct ContextApi {
    _lib: Library,
    mainloop_new: unsafe extern "C" fn() -> *mut c_void,
    mainloop_get_api: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    mainloop_iterate: unsafe extern "C" fn(*mut c_void, c_int, *mut c_int) -> c_int,
    mainloop_free: unsafe extern "C" fn(*mut c_void),
    context_new: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    context_connect: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const c_void) -> c_int,
    context_get_state: unsafe extern "C" fn(*mut c_void) -> c_int,
    context_errno: unsafe extern "C" fn(*mut c_void) -> c_int,
    context_disconnect: unsafe extern "C" fn(*mut c_void),
    context_unref: unsafe extern "C" fn(*mut c_void),
    load_module: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, IndexCb, *mut c_void) -> *mut c_void,
    unload_module: unsafe extern "C" fn(*mut c_void, u32, SuccessCb, *mut c_void) -> *mut c_void,
    module_info_list: unsafe extern "C" fn(*mut c_void, ModuleInfoCb, *mut c_void) -> *mut c_void,
    server_info: unsafe extern "C" fn(*mut c_void, ServerInfoCb, *mut c_void) -> *mut c_void,
    sink_info_list: unsafe extern "C" fn(*mut c_void, DeviceInfoCb, *mut c_void) -> *mut c_void,
    source_info_list: unsafe extern "C" fn(*mut c_void, DeviceInfoCb, *mut c_void) -> *mut c_void,
    operation_get_state: unsafe extern "C" fn(*mut c_void) -> c_int,
    operation_unref: unsafe extern "C" fn(*mut c_void),
    strerror: unsafe extern "C" fn(c_int) -> *const c_char,
}

impl ContextApi {
    fn load() -> io::Result<Self> {
        let lib = Library::open(c"libpulse.so.0")?;
        unsafe {
            Ok(Self {
                mainloop_new: lib.get(c"pa_mainloop_new")?,
                mainloop_get_api: lib.get(c"pa_mainloop_get_api")?,
                mainloop_iterate: lib.get(c"pa_mainloop_iterate")?,
                mainloop_free: lib.get(c"pa_mainloop_free")?,
                context_new: lib.get(c"pa_context_new")?,
                context_connect: lib.get(c"pa_context_connect")?,
                context_get_state: lib.get(c"pa_context_get_state")?,
                context_errno: lib.get(c"pa_context_errno")?,
                context_disconnect: lib.get(c"pa_context_disconnect")?,
                context_unref: lib.get(c"pa_context_unref")?,
                load_module: lib.get(c"pa_context_load_module")?,
                unload_module: lib.get(c"pa_context_unload_module")?,
                module_info_list: lib.get(c"pa_context_get_module_info_list")?,
                server_info: lib.get(c"pa_context_get_server_info")?,
                sink_info_list: lib.get(c"pa_context_get_sink_info_list")?,
                source_info_list: lib.get(c"pa_context_get_source_info_list")?,
                operation_get_state: lib.get(c"pa_operation_get_state")?,
                operation_unref: lib.get(c"pa_operation_unref")?,
                strerror: lib.get(c"pa_strerror")?,
                _lib: lib,
            })
        }
    }
}

pub fn module_arguments() -> [(&'static CStr, String); 3] {
    [
        (
            c"module-null-sink",
            format!(
                "sink_name={SPEAKER_SINK} rate=48000 channels=2 sink_properties='device.description=\"Vesper Speaker\"'"
            ),
        ),
        (
            c"module-null-sink",
            format!(
                "sink_name={MIC_FEED_SINK} rate=48000 channels=2 sink_properties='device.description=\"Vesper Mic Feed\"'"
            ),
        ),
        (
            c"module-remap-source",
            format!(
                "source_name={MIC_SOURCE} master={MIC_FEED_SINK}.monitor source_properties='device.description=\"Vesper Microphone\"'"
            ),
        ),
    ]
}

pub fn is_ours(argument: &str) -> bool {
    [SPEAKER_SINK, MIC_FEED_SINK, MIC_SOURCE].iter().any(|name| {
        argument
            .split_whitespace()
            .any(|kv| kv == format!("sink_name={name}") || kv == format!("source_name={name}"))
    })
}

pub fn is_virtual(device: &str) -> bool {
    [SPEAKER_SINK, MIC_FEED_SINK, MIC_SOURCE, DUMMY_SINK]
        .iter()
        .any(|name| device == *name || device.strip_prefix(name) == Some(".monitor"))
}

#[derive(Default)]
pub struct Defaults {
    pub sink: Option<String>,
    pub source: Option<String>,
}

pub struct VirtualDevices {
    pub physical: Defaults,
    api: ContextApi,
    mainloop: *mut c_void,
    context: *mut c_void,
    modules: Vec<u32>,
}

impl VirtualDevices {
    pub fn create() -> io::Result<Self> {
        let mut devices = Self::open()?;
        for index in devices.stale_modules()? {
            devices.unload(index);
        }
        devices.physical = devices.defaults()?;
        for (name, argument) in module_arguments() {
            let index = devices.load(name, &argument)?;
            devices.modules.push(index);
        }
        Ok(devices)
    }

    pub fn open() -> io::Result<Self> {
        let api = ContextApi::load()?;
        let mainloop = unsafe { (api.mainloop_new)() };
        let context = unsafe { (api.context_new)((api.mainloop_get_api)(mainloop), c"vesper".as_ptr()) };
        let mut devices = Self {
            physical: Defaults::default(),
            api,
            mainloop,
            context,
            modules: Vec::new(),
        };
        devices.connect()?;
        Ok(devices)
    }

    fn error(&self) -> io::Error {
        let code = unsafe { (self.api.context_errno)(self.context) };
        let text = unsafe { CStr::from_ptr((self.api.strerror)(code)) };
        io::Error::other(format!("pulse: {}", text.to_string_lossy()))
    }

    fn iterate(&self) -> io::Result<()> {
        if unsafe { (self.api.mainloop_iterate)(self.mainloop, 1, std::ptr::null_mut()) } < 0 {
            return Err(self.error());
        }
        Ok(())
    }

    fn connect(&mut self) -> io::Result<()> {
        if unsafe {
            (self.api.context_connect)(self.context, std::ptr::null(), PA_CONTEXT_NOAUTOSPAWN, std::ptr::null())
        } < 0
        {
            return Err(self.error());
        }
        loop {
            match unsafe { (self.api.context_get_state)(self.context) } {
                PA_CONTEXT_READY => return Ok(()),
                PA_CONTEXT_FAILED | PA_CONTEXT_TERMINATED => return Err(self.error()),
                _ => self.iterate()?,
            }
        }
    }

    fn wait(&self, operation: *mut c_void) -> io::Result<()> {
        if operation.is_null() {
            return Err(self.error());
        }
        let result = loop {
            if unsafe { (self.api.operation_get_state)(operation) } != PA_OPERATION_RUNNING {
                break Ok(());
            }
            if let Err(err) = self.iterate() {
                break Err(err);
            }
        };
        unsafe { (self.api.operation_unref)(operation) };
        result
    }

    fn load(&self, name: &CStr, argument: &str) -> io::Result<u32> {
        unsafe extern "C" fn on_loaded(_: *mut c_void, index: u32, userdata: *mut c_void) {
            unsafe { *(userdata as *mut u32) = index };
        }
        let argument = CString::new(argument).unwrap();
        let mut index = PA_INVALID_INDEX;
        let operation = unsafe {
            (self.api.load_module)(
                self.context,
                name.as_ptr(),
                argument.as_ptr(),
                on_loaded,
                (&raw mut index).cast(),
            )
        };
        self.wait(operation)?;
        if index == PA_INVALID_INDEX {
            return Err(io::Error::other(format!(
                "pulse: failed to load {}",
                name.to_string_lossy()
            )));
        }
        Ok(index)
    }

    fn unload(&self, index: u32) {
        unsafe extern "C" fn on_unloaded(_: *mut c_void, _: c_int, _: *mut c_void) {}
        let operation = unsafe { (self.api.unload_module)(self.context, index, on_unloaded, std::ptr::null_mut()) };
        let _ = self.wait(operation);
    }

    fn defaults(&self) -> io::Result<Defaults> {
        unsafe extern "C" fn on_info(_: *mut c_void, info: *const ServerInfo, userdata: *mut c_void) {
            if info.is_null() {
                return;
            }
            let info = unsafe { &*info };
            let name = |ptr: *const c_char| {
                (!ptr.is_null())
                    .then(|| unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned())
                    .filter(|name| !is_virtual(name))
            };
            let defaults = unsafe { &mut *(userdata as *mut Defaults) };
            defaults.sink = name(info.default_sink_name);
            defaults.source = name(info.default_source_name).filter(|name| !name.ends_with(".monitor"));
        }
        let mut defaults = Defaults::default();
        let operation = unsafe { (self.api.server_info)(self.context, on_info, (&raw mut defaults).cast()) };
        self.wait(operation)?;
        Ok(defaults)
    }

    pub fn list(&self, kind: DeviceKind) -> io::Result<Vec<Device>> {
        unsafe extern "C" fn on_device(_: *mut c_void, info: *const DeviceInfo, eol: c_int, userdata: *mut c_void) {
            if eol != 0 || info.is_null() {
                return;
            }
            let info = unsafe { &*info };
            let text = |ptr: *const c_char| {
                (!ptr.is_null()).then(|| unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned())
            };
            let Some(id) = text(info.name) else { return };
            if is_virtual(&id) || id.ends_with(".monitor") {
                return;
            }
            let name = text(info.description).unwrap_or_else(|| id.clone());
            unsafe { (*(userdata as *mut Vec<Device>)).push(Device { id, name }) };
        }
        let mut found = Vec::new();
        let list = match kind {
            DeviceKind::Output => self.api.sink_info_list,
            DeviceKind::Input => self.api.source_info_list,
        };
        let operation = unsafe { list(self.context, on_device, (&raw mut found).cast()) };
        self.wait(operation)?;
        Ok(found)
    }

    fn stale_modules(&self) -> io::Result<Vec<u32>> {
        unsafe extern "C" fn on_module(_: *mut c_void, info: *const ModuleInfo, eol: c_int, userdata: *mut c_void) {
            if eol != 0 || info.is_null() {
                return;
            }
            let info = unsafe { &*info };
            if info.argument.is_null() {
                return;
            }
            let argument = unsafe { CStr::from_ptr(info.argument) }.to_string_lossy();
            if is_ours(&argument) {
                unsafe { (*(userdata as *mut Vec<u32>)).push(info.index) };
            }
        }
        let mut found = Vec::new();
        let operation = unsafe { (self.api.module_info_list)(self.context, on_module, (&raw mut found).cast()) };
        self.wait(operation)?;
        Ok(found)
    }
}

impl Drop for VirtualDevices {
    fn drop(&mut self) {
        for index in std::mem::take(&mut self.modules).into_iter().rev() {
            self.unload(index);
        }
        unsafe {
            (self.api.context_disconnect)(self.context);
            (self.api.context_unref)(self.context);
            (self.api.mainloop_free)(self.mainloop);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_arguments_name_every_vesper_node() {
        let arguments = module_arguments();
        assert!(arguments.iter().all(|(_, argument)| is_ours(argument)));
        assert!(arguments[2].1.contains("master=vesper_mic_feed.monitor"));
    }

    #[test]
    fn recognizes_virtual_devices_by_name() {
        assert!(is_virtual("vesper_speaker"));
        assert!(is_virtual("vesper_speaker.monitor"));
        assert!(is_virtual("vesper_mic"));
        assert!(is_virtual("auto_null"));
        assert!(!is_virtual("vesper_speaker_other"));
        assert!(!is_virtual("alsa_output.pci-0000.analog-stereo"));
    }

    #[test]
    fn recognizes_only_vesper_modules() {
        assert!(is_ours("sink_name=vesper_speaker rate=48000"));
        assert!(is_ours("source_name=vesper_mic master=x"));
        assert!(!is_ours("sink_name=vesper_speaker_other"));
        assert!(!is_ours("sink_name=alsa_output.pci"));
    }

    #[test]
    fn create_returns_instead_of_hanging_or_crashing() {
        let _ = VirtualDevices::create();
    }
}
