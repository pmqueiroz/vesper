pub const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

pub const SAMPLE_RATE: f64 = 48_000.0;
pub const CHANNELS: u32 = 2;
pub const ZERO_TIMESTAMP_PERIOD: u32 = 16_384;

pub const UNKNOWN: u32 = 0;
pub const PLUGIN: u32 = 1;
pub const SPEAKER: u32 = 2;
pub const SPEAKER_STREAM: u32 = 3;
pub const MIC: u32 = 4;
pub const MIC_STREAM: u32 = 5;

pub use shm::devices::{MIC_DEVICE_UID as MIC_UID, SPEAKER_DEVICE_UID as SPEAKER_UID};
pub const MODEL_UID_VALUE: &str = "VesperDevice_ModelUID";

pub const SCOPE_GLOBAL: u32 = fourcc(b"glob");
pub const SCOPE_INPUT: u32 = fourcc(b"inpt");
pub const SCOPE_OUTPUT: u32 = fourcc(b"outp");

pub mod selector {
    use super::fourcc;
    pub const BASE_CLASS: u32 = fourcc(b"bcls");
    pub const CLASS: u32 = fourcc(b"clas");
    pub const OWNER: u32 = fourcc(b"stdv");
    pub const NAME: u32 = fourcc(b"lnam");
    pub const MANUFACTURER: u32 = fourcc(b"lmak");
    pub const OWNED_OBJECTS: u32 = fourcc(b"ownd");
    pub const DEVICE_LIST: u32 = fourcc(b"dev#");
    pub const TRANSLATE_UID_TO_DEVICE: u32 = fourcc(b"uidd");
    pub const RESOURCE_BUNDLE: u32 = fourcc(b"rsrc");
    pub const DEVICE_UID: u32 = fourcc(b"uid ");
    pub const MODEL_UID: u32 = fourcc(b"muid");
    pub const TRANSPORT_TYPE: u32 = fourcc(b"tran");
    pub const RELATED_DEVICES: u32 = fourcc(b"akin");
    pub const CLOCK_DOMAIN: u32 = fourcc(b"clkd");
    pub const IS_ALIVE: u32 = fourcc(b"livn");
    pub const IS_RUNNING: u32 = fourcc(b"goin");
    pub const CAN_BE_DEFAULT: u32 = fourcc(b"dflt");
    pub const CAN_BE_DEFAULT_SYSTEM: u32 = fourcc(b"sflt");
    pub const LATENCY: u32 = fourcc(b"ltnc");
    pub const STREAMS: u32 = fourcc(b"stm#");
    pub const CONTROL_LIST: u32 = fourcc(b"ctrl");
    pub const SAFETY_OFFSET: u32 = fourcc(b"saft");
    pub const NOMINAL_SAMPLE_RATE: u32 = fourcc(b"nsrt");
    pub const AVAILABLE_SAMPLE_RATES: u32 = fourcc(b"nsr#");
    pub const IS_HIDDEN: u32 = fourcc(b"hidn");
    pub const PREFERRED_STEREO_CHANNELS: u32 = fourcc(b"dch2");
    pub const TIMESTAMP_PERIOD: u32 = fourcc(b"ring");
    pub const STREAM_IS_ACTIVE: u32 = fourcc(b"sact");
    pub const STREAM_DIRECTION: u32 = fourcc(b"sdir");
    pub const TERMINAL_TYPE: u32 = fourcc(b"term");
    pub const STARTING_CHANNEL: u32 = fourcc(b"schn");
    pub const VIRTUAL_FORMAT: u32 = fourcc(b"sfmt");
    pub const PHYSICAL_FORMAT: u32 = fourcc(b"pft ");
    pub const AVAILABLE_VIRTUAL_FORMATS: u32 = fourcc(b"sfma");
    pub const AVAILABLE_PHYSICAL_FORMATS: u32 = fourcc(b"pfta");
}

pub mod status {
    use super::fourcc;
    pub const OK: i32 = 0;
    pub const BAD_OBJECT: i32 = fourcc(b"!obj") as i32;
    pub const UNKNOWN_PROPERTY: i32 = fourcc(b"who?") as i32;
    pub const BAD_PROPERTY_SIZE: i32 = fourcc(b"!siz") as i32;
    pub const UNSUPPORTED_OPERATION: i32 = fourcc(b"unop") as i32;
    pub const ILLEGAL_OPERATION: i32 = fourcc(b"nope") as i32;
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PropertyAddress {
    pub selector: u32,
    pub scope: u32,
    pub element: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    U32(u32),
    F64(f64),
    U32s(Vec<u32>),
    Str(&'static str),
    Format,
    RangedFormats,
    SampleRateRanges,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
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
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValueRange {
    pub minimum: f64,
    pub maximum: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangedFormat {
    pub format: StreamFormat,
    pub range: ValueRange,
}

const FORMAT_FLAGS_NATIVE_FLOAT_PACKED: u32 = 1 | 8;

pub const FORMAT: StreamFormat = StreamFormat {
    sample_rate: SAMPLE_RATE,
    format_id: fourcc(b"lpcm"),
    format_flags: FORMAT_FLAGS_NATIVE_FLOAT_PACKED,
    bytes_per_packet: 4 * CHANNELS,
    frames_per_packet: 1,
    bytes_per_frame: 4 * CHANNELS,
    channels_per_frame: CHANNELS,
    bits_per_channel: 32,
    reserved: 0,
};

const RATE_RANGE: ValueRange = ValueRange {
    minimum: SAMPLE_RATE,
    maximum: SAMPLE_RATE,
};

fn bytes_of<T: Copy>(value: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts((value as *const T).cast(), size_of::<T>()) }
}

impl Value {
    pub fn size(&self) -> usize {
        match self {
            Value::U32(_) => 4,
            Value::F64(_) => 8,
            Value::U32s(items) => 4 * items.len(),
            Value::Str(_) => size_of::<usize>(),
            Value::Format => size_of::<StreamFormat>(),
            Value::RangedFormats => size_of::<RangedFormat>(),
            Value::SampleRateRanges => size_of::<ValueRange>(),
        }
    }

    pub fn write(&self, out: &mut [u8], make_string: &dyn Fn(&str) -> usize) -> Result<usize, i32> {
        let whole = |bytes: &[u8], out: &mut [u8]| {
            if out.len() < bytes.len() {
                return Err(status::BAD_PROPERTY_SIZE);
            }
            out[..bytes.len()].copy_from_slice(bytes);
            Ok(bytes.len())
        };
        match self {
            Value::U32(v) => whole(&v.to_ne_bytes(), out),
            Value::F64(v) => whole(&v.to_ne_bytes(), out),
            Value::Str(s) => whole(&make_string(s).to_ne_bytes(), out),
            Value::Format => whole(bytes_of(&FORMAT), out),
            Value::RangedFormats => {
                let ranged = RangedFormat {
                    format: FORMAT,
                    range: RATE_RANGE,
                };
                Ok(whole(bytes_of(&ranged), out).unwrap_or(0))
            }
            Value::SampleRateRanges => Ok(whole(bytes_of(&RATE_RANGE), out).unwrap_or(0)),
            Value::U32s(items) => {
                let count = items.len().min(out.len() / 4);
                for (chunk, item) in out.as_chunks_mut::<4>().0.iter_mut().zip(&items[..count]) {
                    chunk.copy_from_slice(&item.to_ne_bytes());
                }
                Ok(count * 4)
            }
        }
    }
}

pub struct Device {
    pub id: u32,
    pub stream: u32,
    pub uid: &'static str,
    pub name: &'static str,
    pub stream_name: &'static str,
    pub scope: u32,
}

pub const DEVICES: [Device; 2] = [
    Device {
        id: SPEAKER,
        stream: SPEAKER_STREAM,
        uid: SPEAKER_UID,
        name: "Vesper Speaker",
        stream_name: "Vesper Speaker Output",
        scope: SCOPE_OUTPUT,
    },
    Device {
        id: MIC,
        stream: MIC_STREAM,
        uid: MIC_UID,
        name: "Vesper Microphone",
        stream_name: "Vesper Microphone Input",
        scope: SCOPE_INPUT,
    },
];

pub fn device(id: u32) -> Option<&'static Device> {
    DEVICES.iter().find(|device| device.id == id)
}

pub fn stream_device(id: u32) -> Option<&'static Device> {
    DEVICES.iter().find(|device| device.stream == id)
}

pub fn device_for_uid(uid: &str) -> u32 {
    DEVICES
        .iter()
        .find(|device| device.uid == uid)
        .map_or(UNKNOWN, |device| device.id)
}

pub fn is_object(id: u32) -> bool {
    id == PLUGIN || device(id).is_some() || stream_device(id).is_some()
}

pub fn property(object: u32, address: &PropertyAddress, uid_qualifier: Option<&str>, running: bool) -> Option<Value> {
    use selector::*;
    if object == PLUGIN {
        return match address.selector {
            BASE_CLASS => Some(Value::U32(fourcc(b"aobj"))),
            CLASS => Some(Value::U32(fourcc(b"aplg"))),
            OWNER => Some(Value::U32(UNKNOWN)),
            NAME => Some(Value::Str("Vesper")),
            MANUFACTURER => Some(Value::Str("Vesper")),
            OWNED_OBJECTS | DEVICE_LIST => Some(Value::U32s(DEVICES.iter().map(|d| d.id).collect())),
            TRANSLATE_UID_TO_DEVICE => Some(Value::U32(uid_qualifier.map_or(UNKNOWN, device_for_uid))),
            RESOURCE_BUNDLE => Some(Value::Str("")),
            _ => None,
        };
    }
    if let Some(device) = device(object) {
        let streams_in_scope = address.scope == SCOPE_GLOBAL || address.scope == device.scope;
        return match address.selector {
            BASE_CLASS => Some(Value::U32(fourcc(b"aobj"))),
            CLASS => Some(Value::U32(fourcc(b"adev"))),
            OWNER => Some(Value::U32(PLUGIN)),
            NAME => Some(Value::Str(device.name)),
            MANUFACTURER => Some(Value::Str("Vesper")),
            DEVICE_UID => Some(Value::Str(device.uid)),
            MODEL_UID => Some(Value::Str(MODEL_UID_VALUE)),
            TRANSPORT_TYPE => Some(Value::U32(fourcc(b"virt"))),
            RELATED_DEVICES => Some(Value::U32s(vec![device.id])),
            CLOCK_DOMAIN | LATENCY | SAFETY_OFFSET | IS_HIDDEN | CAN_BE_DEFAULT_SYSTEM => Some(Value::U32(0)),
            IS_ALIVE | CAN_BE_DEFAULT => Some(Value::U32(1)),
            IS_RUNNING => Some(Value::U32(running as u32)),
            OWNED_OBJECTS | STREAMS => Some(Value::U32s(if streams_in_scope {
                vec![device.stream]
            } else {
                Vec::new()
            })),
            CONTROL_LIST => Some(Value::U32s(Vec::new())),
            NOMINAL_SAMPLE_RATE => Some(Value::F64(SAMPLE_RATE)),
            AVAILABLE_SAMPLE_RATES => Some(Value::SampleRateRanges),
            PREFERRED_STEREO_CHANNELS => Some(Value::U32s(vec![1, 2])),
            TIMESTAMP_PERIOD => Some(Value::U32(ZERO_TIMESTAMP_PERIOD)),
            _ => None,
        };
    }
    if let Some(device) = stream_device(object) {
        let is_input = device.scope == SCOPE_INPUT;
        return match address.selector {
            BASE_CLASS => Some(Value::U32(fourcc(b"aobj"))),
            CLASS => Some(Value::U32(fourcc(b"astr"))),
            OWNER => Some(Value::U32(device.id)),
            NAME => Some(Value::Str(device.stream_name)),
            OWNED_OBJECTS => Some(Value::U32s(Vec::new())),
            STREAM_IS_ACTIVE | STARTING_CHANNEL => Some(Value::U32(1)),
            STREAM_DIRECTION => Some(Value::U32(is_input as u32)),
            TERMINAL_TYPE => Some(Value::U32(fourcc(if is_input { b"micr" } else { b"spkr" }))),
            LATENCY => Some(Value::U32(0)),
            VIRTUAL_FORMAT | PHYSICAL_FORMAT => Some(Value::Format),
            AVAILABLE_VIRTUAL_FORMATS | AVAILABLE_PHYSICAL_FORMATS => Some(Value::RangedFormats),
            _ => None,
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(selector: u32, scope: u32) -> PropertyAddress {
        PropertyAddress {
            selector,
            scope,
            element: 0,
        }
    }

    fn get(object: u32, selector: u32) -> Option<Value> {
        property(object, &address(selector, SCOPE_GLOBAL), None, false)
    }

    #[test]
    fn ffi_structs_match_core_audio_layout() {
        assert_eq!(size_of::<PropertyAddress>(), 12);
        assert_eq!(size_of::<StreamFormat>(), 40);
        assert_eq!(size_of::<RangedFormat>(), 56);
        assert_eq!(size_of::<ValueRange>(), 16);
    }

    #[test]
    fn object_tree_is_consistent() {
        assert_eq!(
            get(PLUGIN, selector::DEVICE_LIST),
            Some(Value::U32s(vec![SPEAKER, MIC]))
        );
        for device in &DEVICES {
            assert_eq!(get(device.id, selector::OWNER), Some(Value::U32(PLUGIN)));
            assert_eq!(get(device.stream, selector::OWNER), Some(Value::U32(device.id)));
            assert_eq!(
                get(device.id, selector::STREAMS),
                Some(Value::U32s(vec![device.stream]))
            );
        }
        assert!(!is_object(99));
        assert_eq!(get(99, selector::CLASS), None);
    }

    #[test]
    fn streams_are_filtered_by_scope() {
        let speaker_input = property(SPEAKER, &address(selector::STREAMS, SCOPE_INPUT), None, false);
        assert_eq!(speaker_input, Some(Value::U32s(Vec::new())));
        let mic_input = property(MIC, &address(selector::STREAMS, SCOPE_INPUT), None, false);
        assert_eq!(mic_input, Some(Value::U32s(vec![MIC_STREAM])));
        assert_eq!(get(MIC_STREAM, selector::STREAM_DIRECTION), Some(Value::U32(1)));
        assert_eq!(get(SPEAKER_STREAM, selector::STREAM_DIRECTION), Some(Value::U32(0)));
    }

    #[test]
    fn translates_uids() {
        let translate = address(selector::TRANSLATE_UID_TO_DEVICE, SCOPE_GLOBAL);
        assert_eq!(
            property(PLUGIN, &translate, Some(MIC_UID), false),
            Some(Value::U32(MIC))
        );
        assert_eq!(
            property(PLUGIN, &translate, Some("nope"), false),
            Some(Value::U32(UNKNOWN))
        );
    }

    #[test]
    fn reports_the_period_in_frames() {
        for device in &DEVICES {
            assert_eq!(get(device.id, selector::TIMESTAMP_PERIOD), Some(Value::U32(16_384)));
        }
    }

    #[test]
    fn reports_running_state() {
        let running = address(selector::IS_RUNNING, SCOPE_GLOBAL);
        assert_eq!(property(SPEAKER, &running, None, true), Some(Value::U32(1)));
    }

    #[test]
    fn writes_values_with_size_checks() {
        let no_strings = |_: &str| 0xABCD;
        let mut out = [0u8; 64];
        assert_eq!(Value::U32(7).write(&mut out, &no_strings), Ok(4));
        assert_eq!(
            Value::U32(7).write(&mut out[..3], &no_strings),
            Err(status::BAD_PROPERTY_SIZE)
        );
        assert_eq!(Value::Str("x").write(&mut out, &no_strings), Ok(size_of::<usize>()));
        assert_eq!(
            usize::from_ne_bytes(out[..size_of::<usize>()].try_into().unwrap()),
            0xABCD
        );
        assert_eq!(Value::U32s(vec![1, 2, 3]).write(&mut out[..8], &no_strings), Ok(8));
        assert_eq!(Value::Format.write(&mut out, &no_strings), Ok(40));
        assert_eq!(f64::from_ne_bytes(out[..8].try_into().unwrap()), SAMPLE_RATE);
        assert_eq!(Value::RangedFormats.write(&mut out[..10], &no_strings), Ok(0));
        assert_eq!(Value::RangedFormats.size(), 56);
    }
}
