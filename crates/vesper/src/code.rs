const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
pub const LEN: usize = 10;
const BITS: u32 = 5;

pub fn of(id: u64) -> String {
    let top = id >> (u64::BITS - BITS * LEN as u32);
    (0..LEN)
        .rev()
        .map(|index| ALPHABET[((top >> (index as u32 * BITS)) & 0x1F) as usize] as char)
        .collect()
}

pub fn normalize(input: &str) -> Option<String> {
    let code: String = input
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect();
    (code.len() == LEN && code.bytes().all(|byte| ALPHABET.contains(&byte))).then_some(code)
}

pub fn matches(id: u64, input: &str) -> bool {
    normalize(input).is_some_and(|code| code == of(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_the_top_fifty_bits_in_crockford_base32() {
        assert_eq!(of(0), "0000000000");
        assert_eq!(of(u64::MAX), "ZZZZZZZZZZ");
        assert_eq!(of(0x0123_4567_89ab_cdef), "04HMASW9NF");
        assert_eq!(of(0x0123_4567_89ab_cdef), of(0x0123_4567_89ab_c000));
    }

    #[test]
    fn normalizes_what_people_type() {
        assert_eq!(normalize("04hm-asw9-nf"), Some("04HMASW9NF".into()));
        assert_eq!(normalize("O4HMASW9NF"), Some("04HMASW9NF".into()));
        assert_eq!(normalize("1lI0000000"), Some("1110000000".into()));
        assert_eq!(normalize("04HMASW9N"), None);
        assert_eq!(normalize("04HMASW9NU"), None);
        assert!(matches(0x0123_4567_89ab_cdef, "04hm asw9 nf"));
        assert!(!matches(1 << 63, "04HMASW9NF"));
    }
}
