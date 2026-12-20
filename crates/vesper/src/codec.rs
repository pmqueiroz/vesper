use audio::{CHANNELS, FRAME_LEN, FRAME_SAMPLES, SAMPLE_RATE};
use protocol::StreamId;
use rusty_opus::{Application, OpusDecoder, OpusEncoder};
use std::io;

pub const MAX_PACKET: usize = 1275;

fn codec_error(err: rusty_opus::Error) -> io::Error {
    io::Error::other(format!("opus: {err:?}"))
}

pub struct Encoder {
    inner: OpusEncoder,
    packet: [u8; MAX_PACKET],
}

impl Encoder {
    pub fn new(stream: StreamId) -> io::Result<Self> {
        let (application, bitrate) = match stream {
            StreamId::System => (Application::Audio, 128_000),
            StreamId::Mic => (Application::Voip, 64_000),
        };
        let mut inner = OpusEncoder::new(SAMPLE_RATE as i32, CHANNELS, application).map_err(codec_error)?;
        inner.bitrate_bps = bitrate;
        inner.use_inband_fec = true;
        inner.packet_loss_perc = 5;
        Ok(Self {
            inner,
            packet: [0; MAX_PACKET],
        })
    }

    pub fn encode(&mut self, frame: &[f32; FRAME_LEN]) -> io::Result<&[u8]> {
        let len = self
            .inner
            .encode(frame, FRAME_SAMPLES, &mut self.packet)
            .map_err(codec_error)?;
        Ok(&self.packet[..len])
    }
}

pub struct Decoder {
    inner: OpusDecoder,
}

impl Decoder {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            inner: OpusDecoder::new(SAMPLE_RATE as i32, CHANNELS).map_err(codec_error)?,
        })
    }

    pub fn decode(&mut self, packet: Option<&[u8]>, out: &mut [f32; FRAME_LEN]) {
        let decoded = match packet {
            Some(bytes) => self.inner.decode(bytes, FRAME_SAMPLES, out),
            None => self.inner.decode(&[], FRAME_SAMPLES, out),
        };
        if decoded.is_err() && self.inner.decode(&[], FRAME_SAMPLES, out).is_err() {
            out.fill(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frame_index: usize) -> [f32; FRAME_LEN] {
        let mut frame = [0.0; FRAME_LEN];
        for (i, pair) in frame.as_chunks_mut::<CHANNELS>().0.iter_mut().enumerate() {
            let t = (frame_index * FRAME_SAMPLES + i) as f32 / SAMPLE_RATE as f32;
            pair.fill(0.5 * (2.0 * std::f32::consts::PI * 440.0 * t).sin());
        }
        frame
    }

    fn energy(frame: &[f32]) -> f32 {
        frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32
    }

    #[test]
    fn round_trips_a_tone_for_both_streams() {
        for stream in StreamId::ALL {
            let mut encoder = Encoder::new(stream).unwrap();
            let mut decoder = Decoder::new().unwrap();
            let mut out = [0.0; FRAME_LEN];
            for index in 0..10 {
                let packet = encoder.encode(&tone(index)).unwrap();
                assert!(!packet.is_empty() && packet.len() <= MAX_PACKET);
                decoder.decode(Some(packet), &mut out);
            }
            let expected = energy(&tone(9));
            let actual = energy(&out);
            assert!(
                (actual - expected).abs() < expected * 0.3,
                "{stream:?}: {actual} vs {expected}"
            );
        }
    }

    #[test]
    fn conceals_lost_and_garbage_packets() {
        let mut encoder = Encoder::new(StreamId::System).unwrap();
        let mut decoder = Decoder::new().unwrap();
        let mut out = [0.0; FRAME_LEN];
        for index in 0..5 {
            decoder.decode(Some(encoder.encode(&tone(index)).unwrap()), &mut out);
        }
        decoder.decode(None, &mut out);
        assert!(energy(&out) > 0.0);
        decoder.decode(Some(&[0xFF, 0xFF, 0xFF]), &mut out);
        assert!(out.iter().all(|s| s.is_finite()));
    }
}
