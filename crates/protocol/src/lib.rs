pub const HEADER_LEN: usize = 4 + 8 + 1;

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
}

impl AudioPacket {
    pub fn encoded_len(&self) -> usize {
        HEADER_LEN + self.payload.len()
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.encoded_len());
        self.encode_into(&mut out);
        out
    }

    pub fn encode_into(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.seq.to_be_bytes());
        out.extend_from_slice(&self.timestamp.to_be_bytes());
        out.push(self.stream_id);
        out.extend_from_slice(&self.payload);
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() < HEADER_LEN {
            return Err(DecodeError::Truncated);
        }
        let (seq, rest) = bytes.split_at(4);
        let (timestamp, rest) = rest.split_at(8);
        let (stream_id, payload) = rest.split_at(1);
        Ok(Self {
            seq: u32::from_be_bytes(seq.try_into().unwrap()),
            timestamp: u64::from_be_bytes(timestamp.try_into().unwrap()),
            stream_id: stream_id[0],
            payload: payload.to_vec(),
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
        let packet = AudioPacket { payload: Vec::new(), ..sample() };
        let bytes = packet.encode();
        assert_eq!(bytes.len(), HEADER_LEN);
        assert_eq!(AudioPacket::decode(&bytes), Ok(packet));
    }

    #[test]
    fn uses_big_endian_layout() {
        let bytes = sample().encode();
        assert_eq!(&bytes[..4], &[0xDE, 0xAD, 0xBE, 0xEF]);
        assert_eq!(&bytes[4..12], &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(bytes[12], 7);
        assert_eq!(&bytes[13..], &[1, 2, 3, 4, 5]);
    }

    #[test]
    fn rejects_truncated_header() {
        let bytes = sample().encode();
        assert_eq!(AudioPacket::decode(&bytes[..HEADER_LEN - 1]), Err(DecodeError::Truncated));
    }

    #[test]
    fn encode_into_appends() {
        let mut out = vec![0xFF];
        sample().encode_into(&mut out);
        assert_eq!(out.len(), 1 + sample().encoded_len());
        assert_eq!(AudioPacket::decode(&out[1..]), Ok(sample()));
    }
}
