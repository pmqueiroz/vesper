mod announce;
mod ping;

pub use announce::{ANNOUNCE_MAGIC, Announce, MAX_NAME};
pub use ping::{PING_MAGIC, Ping};

pub const MAGIC: [u8; 2] = *b"VS";
pub const VERSION: u8 = 1;
pub const HEADER_LEN: usize = 2 + 1 + 4 + 8 + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum StreamId {
    System = 0,
    Mic = 1,
}

impl StreamId {
    pub const ALL: [StreamId; 2] = [StreamId::System, StreamId::Mic];
}

impl From<StreamId> for u8 {
    fn from(id: StreamId) -> u8 {
        id as u8
    }
}

impl TryFrom<u8> for StreamId {
    type Error = DecodeError;

    fn try_from(raw: u8) -> Result<Self, DecodeError> {
        match raw {
            0 => Ok(StreamId::System),
            1 => Ok(StreamId::Mic),
            other => Err(DecodeError::UnknownStream(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioPacket {
    pub seq: u32,
    pub timestamp: u64,
    pub stream_id: u8,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    Truncated,
    BadMagic,
    UnsupportedVersion(u8),
    UnknownStream(u8),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::Truncated => write!(f, "packet shorter than header"),
            DecodeError::BadMagic => write!(f, "packet magic mismatch"),
            DecodeError::UnsupportedVersion(v) => write!(f, "unsupported protocol version {v}"),
            DecodeError::UnknownStream(id) => write!(f, "unknown stream id {id}"),
        }
    }
}

impl std::error::Error for DecodeError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packet<'a> {
    pub seq: u32,
    pub timestamp: u64,
    pub stream_id: u8,
    pub payload: &'a [u8],
}

impl<'a> Packet<'a> {
    pub fn stream(&self) -> Result<StreamId, DecodeError> {
        StreamId::try_from(self.stream_id)
    }

    pub fn encode_into(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&self.seq.to_be_bytes());
        out.extend_from_slice(&self.timestamp.to_be_bytes());
        out.push(self.stream_id);
        out.extend_from_slice(self.payload);
    }

    pub fn parse(bytes: &'a [u8]) -> Result<Self, DecodeError> {
        if bytes.len() < HEADER_LEN {
            return Err(DecodeError::Truncated);
        }
        let (magic, rest) = bytes.split_at(2);
        if magic != MAGIC {
            return Err(DecodeError::BadMagic);
        }
        let (version, rest) = rest.split_at(1);
        if version[0] != VERSION {
            return Err(DecodeError::UnsupportedVersion(version[0]));
        }
        let (seq, rest) = rest.split_at(4);
        let (timestamp, rest) = rest.split_at(8);
        let (stream_id, payload) = rest.split_at(1);
        Ok(Self {
            seq: u32::from_be_bytes(seq.try_into().unwrap()),
            timestamp: u64::from_be_bytes(timestamp.try_into().unwrap()),
            stream_id: stream_id[0],
            payload,
        })
    }
}

impl AudioPacket {
    pub fn as_packet(&self) -> Packet<'_> {
        Packet {
            seq: self.seq,
            timestamp: self.timestamp,
            stream_id: self.stream_id,
            payload: &self.payload,
        }
    }

    pub fn encoded_len(&self) -> usize {
        HEADER_LEN + self.payload.len()
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.encoded_len());
        self.encode_into(&mut out);
        out
    }

    pub fn stream(&self) -> Result<StreamId, DecodeError> {
        self.as_packet().stream()
    }

    pub fn encode_into(&self, out: &mut Vec<u8>) {
        self.as_packet().encode_into(out);
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let packet = Packet::parse(bytes)?;
        Ok(Self {
            seq: packet.seq,
            timestamp: packet.timestamp,
            stream_id: packet.stream_id,
            payload: packet.payload.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AudioPacket {
        AudioPacket {
            seq: 0xDEAD_BEEF,
            timestamp: 0x0102_0304_0506_0708,
            stream_id: 7,
            payload: vec![1, 2, 3, 4, 5],
        }
    }

    #[test]
    fn round_trips() {
        let packet = sample();
        assert_eq!(AudioPacket::decode(&packet.encode()), Ok(packet));
    }

    #[test]
    fn round_trips_empty_payload() {
        let packet = AudioPacket {
            payload: Vec::new(),
            ..sample()
        };
        let bytes = packet.encode();
        assert_eq!(bytes.len(), HEADER_LEN);
        assert_eq!(AudioPacket::decode(&bytes), Ok(packet));
    }

    #[test]
    fn uses_big_endian_layout() {
        let bytes = sample().encode();
        assert_eq!(&bytes[..2], b"VS");
        assert_eq!(bytes[2], VERSION);
        assert_eq!(&bytes[3..7], &[0xDE, 0xAD, 0xBE, 0xEF]);
        assert_eq!(&bytes[7..15], &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(bytes[15], 7);
        assert_eq!(&bytes[16..], &[1, 2, 3, 4, 5]);
    }

    #[test]
    fn rejects_truncated_header() {
        let bytes = sample().encode();
        assert_eq!(
            AudioPacket::decode(&bytes[..HEADER_LEN - 1]),
            Err(DecodeError::Truncated)
        );
    }

    #[test]
    fn rejects_bad_magic() {
        let mut bytes = sample().encode();
        bytes[0] = b'X';
        assert_eq!(AudioPacket::decode(&bytes), Err(DecodeError::BadMagic));
    }

    #[test]
    fn rejects_other_versions() {
        let mut bytes = sample().encode();
        bytes[2] = VERSION + 1;
        assert_eq!(
            AudioPacket::decode(&bytes),
            Err(DecodeError::UnsupportedVersion(VERSION + 1))
        );
    }

    #[test]
    fn maps_stream_ids() {
        for id in StreamId::ALL {
            assert_eq!(StreamId::try_from(u8::from(id)), Ok(id));
        }
        let packet = AudioPacket {
            stream_id: StreamId::Mic.into(),
            ..sample()
        };
        assert_eq!(packet.stream(), Ok(StreamId::Mic));
        assert_eq!(sample().stream(), Err(DecodeError::UnknownStream(7)));
    }

    #[test]
    fn parse_borrows_payload() {
        let bytes = sample().encode();
        let packet = Packet::parse(&bytes).unwrap();
        assert_eq!(packet, sample().as_packet());
        assert!(std::ptr::eq(packet.payload.as_ptr(), bytes[HEADER_LEN..].as_ptr()));
    }

    #[test]
    fn encode_into_appends() {
        let mut out = vec![0xFF];
        sample().encode_into(&mut out);
        assert_eq!(out.len(), 1 + sample().encoded_len());
        assert_eq!(AudioPacket::decode(&out[1..]), Ok(sample()));
    }
}
