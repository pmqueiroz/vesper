pub const LEN: usize = 6;
const SPACE: u64 = 1_000_000;

pub fn of(id: u64) -> String {
    format!("{:0width$}", id % SPACE, width = LEN)
}

pub fn normalize(input: &str) -> Option<String> {
    let code: String = input.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
    (code.len() == LEN && code.bytes().all(|byte| byte.is_ascii_digit())).then_some(code)
}

pub fn matches(id: u64, input: &str) -> bool {
    normalize(input).is_some_and(|code| code == of(id))
}

pub fn spaced(code: &str) -> String {
    let (head, tail) = code.split_at(code.len().min(LEN / 2));
    format!("{head} {tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_six_digits_from_the_id() {
        assert_eq!(of(0), "000000");
        assert_eq!(of(42), "000042");
        assert_eq!(
            of(0x0123_4567_89ab_cdef),
            format!("{:06}", 0x0123_4567_89ab_cdef_u64 % 1_000_000)
        );
        assert_eq!(of(u64::MAX).len(), LEN);
        assert_eq!(spaced("482913"), "482 913");
    }

    #[test]
    fn normalizes_what_people_type() {
        assert_eq!(normalize("482 913"), Some("482913".into()));
        assert_eq!(normalize("482-913"), Some("482913".into()));
        assert_eq!(normalize("48291"), None);
        assert_eq!(normalize("48291a"), None);
        assert!(matches(1_482_913, "482913"));
        assert!(!matches(1_482_914, "482913"));
    }
}
