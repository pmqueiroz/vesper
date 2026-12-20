use crate::{DecodeError, VERSION};

pub const ANNOUNCE_MAGIC: [u8; 2] = *b"VA";
pub const MAX_NAME: usize = 64;
const FIXED_LEN: usize = 2 + 1 + 8 + 8 + 2 + 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announce {
    pub id: u64,
    pub peer: Option<u64>,
    pub port: u16,
    pub name: String,
}

impl Announce {
    pub fn encode(&self) -> Vec<u8> {
        let name = truncate(&self.name, MAX_NAME);
        let mut out = Vec::with_capacity(FIXED_LEN + name.len());
        out.extend_from_slice(&ANNOUNCE_MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&self.id.to_be_bytes());
        out.extend_from_slice(&self.peer.unwrap_or(0).to_be_bytes());
        out.extend_from_slice(&self.port.to_be_bytes());
        out.push(name.len() as u8);
        out.extend_from_slice(name.as_bytes());
        out
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() < FIXED_LEN {
            return Err(DecodeError::Truncated);
        }
        if bytes[..2] != ANNOUNCE_MAGIC {
            return Err(DecodeError::BadMagic);
        }
        if bytes[2] != VERSION {
            return Err(DecodeError::UnsupportedVersion(bytes[2]));
        }
        let id = u64::from_be_bytes(bytes[3..11].try_into().unwrap());
        let peer = u64::from_be_bytes(bytes[11..19].try_into().unwrap());
        let port = u16::from_be_bytes(bytes[19..21].try_into().unwrap());
        let name = bytes[FIXED_LEN..]
            .get(..bytes[21] as usize)
            .ok_or(DecodeError::Truncated)?;
        Ok(Self {
            id,
            peer: (peer != 0).then_some(peer),
            port,
            name: String::from_utf8_lossy(name).into_owned(),
        })
    }
}

fn truncate(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Announce {
        Announce {
            id: 0x0123_4567_89ab_cdef,
            peer: Some(42),
            port: 47000,
            name: "studio-pc".into(),
        }
    }

    #[test]
    fn round_trips() {
        assert_eq!(Announce::parse(&sample().encode()), Ok(sample()));
        let unpaired = Announce { peer: None, ..sample() };
        assert_eq!(Announce::parse(&unpaired.encode()), Ok(unpaired));
    }

    #[test]
    fn truncates_long_names_on_char_boundaries() {
        let long = Announce {
            name: "é".repeat(40),
            ..sample()
        };
        let parsed = Announce::parse(&long.encode()).unwrap();
        assert_eq!(parsed.name, "é".repeat(32));
    }

    #[test]
    fn rejects_malformed() {
        let bytes = sample().encode();
        assert_eq!(Announce::parse(&bytes[..10]), Err(DecodeError::Truncated));
        assert_eq!(Announce::parse(&bytes[..bytes.len() - 1]), Err(DecodeError::Truncated));
        let mut audio = bytes.clone();
        audio[..2].copy_from_slice(b"VS");
        assert_eq!(Announce::parse(&audio), Err(DecodeError::BadMagic));
        let mut future = bytes;
        future[2] = 9;
        assert_eq!(Announce::parse(&future), Err(DecodeError::UnsupportedVersion(9)));
    }
}
