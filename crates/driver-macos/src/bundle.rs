pub const INFO_PLIST: &str = include_str!("../bundle/Info.plist");
pub const FACTORY_SYMBOL: &str = "VesperDriverFactory";
pub const FACTORY_UUID: &str = "6E3B2C1A-9F4D-4B8E-A1C7-5D2E8F9B0C34";
pub const PLUGIN_TYPE_UUID: &str = "443ABAB8-E7B3-491A-B985-BEB9187030DB";
pub const PLUGIN_TYPE_UUID_BYTES: [u8; 16] = [
    0x44, 0x3A, 0xBA, 0xB8, 0xE7, 0xB3, 0x49, 0x1A, 0xB9, 0x85, 0xBE, 0xB9, 0x18, 0x70, 0x30, 0xDB,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn uuid_bytes(text: &str) -> Vec<u8> {
        let hex: String = text.chars().filter(|c| *c != '-').collect();
        (0..32)
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn info_plist_registers_the_factory_for_the_plugin_type() {
        let plist = INFO_PLIST.replace("\r\n", "\n");
        let factory_entry = format!("<key>{FACTORY_UUID}</key>\n\t\t<string>{FACTORY_SYMBOL}</string>");
        assert!(plist.contains(&factory_entry));
        let type_entry = format!("<key>{PLUGIN_TYPE_UUID}</key>\n\t\t<array>\n\t\t\t<string>{FACTORY_UUID}</string>");
        assert!(plist.contains(&type_entry));
        assert!(plist.contains("<string>Vesper</string>"));
    }

    #[test]
    fn type_uuid_bytes_match_the_string_form() {
        assert_eq!(uuid_bytes(PLUGIN_TYPE_UUID), PLUGIN_TYPE_UUID_BYTES);
    }
}
