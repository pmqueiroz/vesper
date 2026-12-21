use crate::{DecodeError, VERSION};

pub const PING_MAGIC: [u8; 2] = *b"VP";
const LEN: usize = 2 + 1 + 1 + 8;
const PING: u8 = 0;
const PONG: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ping {
    Request(u64),
    Reply(u64),
}

impl Ping {
    pub fn encode(&self) -> [u8; LEN] {
        let (kind, token) = match *self {
            Ping::Request(token) => (PING, token),
            Ping::Reply(token) => (PONG, token),
        };
        let mut out = [0u8; LEN];
        out[..2].copy_from_slice(&PING_MAGIC);
        out[2] = VERSION;
        out[3] = kind;
        out[4..].copy_from_slice(&token.to_be_bytes());
        out
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() < LEN {
            return Err(DecodeError::Truncated);
        }
        if bytes[..2] != PING_MAGIC {
            return Err(DecodeError::BadMagic);
        }
        if bytes[2] != VERSION {
            return Err(DecodeError::UnsupportedVersion(bytes[2]));
        }
        let token = u64::from_be_bytes(bytes[4..LEN].try_into().unwrap());
        match bytes[3] {
            PING => Ok(Ping::Request(token)),
            PONG => Ok(Ping::Reply(token)),
            _ => Err(DecodeError::BadMagic),
        }
    }

    pub fn reply(self) -> Option<Ping> {
        match self {
            Ping::Request(token) => Some(Ping::Reply(token)),
            Ping::Reply(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_answers_requests_only() {
        let ping = Ping::Request(0x0102_0304_0506_0708);
        assert_eq!(Ping::parse(&ping.encode()), Ok(ping));
        assert_eq!(ping.reply(), Some(Ping::Reply(0x0102_0304_0506_0708)));
        assert_eq!(Ping::Reply(7).reply(), None);
        assert_eq!(Ping::parse(&Ping::Reply(7).encode()), Ok(Ping::Reply(7)));
    }

    #[test]
    fn rejects_other_packets() {
        let mut bytes = Ping::Request(1).encode();
        assert_eq!(Ping::parse(&bytes[..5]), Err(DecodeError::Truncated));
        bytes[3] = 9;
        assert_eq!(Ping::parse(&bytes), Err(DecodeError::BadMagic));
        bytes[0] = b'X';
        assert_eq!(Ping::parse(&bytes), Err(DecodeError::BadMagic));
    }
}
