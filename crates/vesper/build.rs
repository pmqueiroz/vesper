use std::path::PathBuf;
use std::{env, fs};

const ICON: &str = "assets/vesper.ico";
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const GROUP_ID: u16 = 1;
const ICON_FLAGS: u16 = 0x1010;
const GROUP_FLAGS: u16 = 0x1030;
const LANGUAGE_EN_US: u16 = 0x0409;

struct Image<'a> {
    entry: &'a [u8],
    data: &'a [u8],
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn images(ico: &[u8]) -> Vec<Image<'_>> {
    (0..u16_at(ico, 4) as usize)
        .map(|index| {
            let entry = &ico[6 + index * 16..6 + (index + 1) * 16];
            let (len, offset) = (u32_at(entry, 8) as usize, u32_at(entry, 12) as usize);
            Image {
                entry,
                data: &ico[offset..offset + len],
            }
        })
        .collect()
}

fn resource(out: &mut Vec<u8>, kind: u16, id: u16, flags: u16, language: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    out.extend([0xFF, 0xFF]);
    out.extend(kind.to_le_bytes());
    out.extend([0xFF, 0xFF]);
    out.extend(id.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(flags.to_le_bytes());
    out.extend(language.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

fn res(ico: &[u8]) -> Vec<u8> {
    let images = images(ico);
    let mut out = Vec::new();
    resource(&mut out, 0, 0, 0, 0, &[]);
    let mut group = vec![0, 0, 1, 0];
    group.extend((images.len() as u16).to_le_bytes());
    for (index, image) in images.iter().enumerate() {
        let id = index as u16 + 1;
        resource(&mut out, RT_ICON, id, ICON_FLAGS, LANGUAGE_EN_US, image.data);
        group.extend(&image.entry[..12]);
        group.extend(id.to_le_bytes());
    }
    resource(&mut out, RT_GROUP_ICON, GROUP_ID, GROUP_FLAGS, LANGUAGE_EN_US, &group);
    out
}

fn main() {
    println!("cargo:rerun-if-changed={ICON}");
    let windows = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if !(windows && msvc) {
        return;
    }
    let ico = fs::read(ICON).expect("read app icon");
    let path = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("vesper.res");
    fs::write(&path, res(&ico)).expect("write icon resource");
    println!("cargo:rustc-link-arg-bins={}", path.display());
}
