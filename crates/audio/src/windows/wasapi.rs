use super::com::*;
use crate::{CHANNELS, CaptureStream, FRAME_DURATION, FRAME_LEN, FRAME_SAMPLES, PlaybackStream, SAMPLE_RATE};
use std::io;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

const BUFFER_HNS: i64 = 40 * 10_000;
const POLL: Duration = Duration::from_millis(2);

fn stream_format() -> WaveFormatEx {
    let block_align = (CHANNELS * size_of::<f32>()) as u16;
    WaveFormatEx {
        format_tag: WAVE_FORMAT_IEEE_FLOAT,
        channels: CHANNELS as u16,
        samples_per_sec: SAMPLE_RATE,
        avg_bytes_per_sec: SAMPLE_RATE * block_align as u32,
        block_align,
        bits_per_sample: 32,
        cb_size: 0,
    }
}

pub enum Endpoint {
    Speaker,
    Microphone,
    SpeakerLoopback,
}

struct Client {
    client: Com<IAudioClientVtbl>,
}

impl Client {
    fn open(endpoint: &Endpoint) -> io::Result<Self> {
        if matches!(endpoint, Endpoint::SpeakerLoopback) {
            match super::activate::process_loopback_client() {
                Ok(client) => return Self::initialize(client, AUDCLNT_STREAMFLAGS_LOOPBACK),
                Err(err) => eprintln!(
                    "vesper: process loopback unavailable ({err}); capturing the whole output, peer audio will echo back"
                ),
            }
        }
        let enumerator = device_enumerator()?;
        let flow = match endpoint {
            Endpoint::Microphone => E_CAPTURE,
            Endpoint::Speaker | Endpoint::SpeakerLoopback => E_RENDER,
        };
        let mut raw = null_mut();
        let hr =
            unsafe { (enumerator.vtbl().get_default_audio_endpoint)(enumerator.as_raw(), flow, E_CONSOLE, &mut raw) };
        check(hr, "GetDefaultAudioEndpoint")?;
        let device: Com<IMMDeviceVtbl> = unsafe { Com::from_raw(raw)? };

        let mut raw = null_mut();
        let hr =
            unsafe { (device.vtbl().activate)(device.as_raw(), &IID_IAUDIO_CLIENT, CLSCTX_ALL, null_mut(), &mut raw) };
        check(hr, "IMMDevice::Activate")?;
        let client: Com<IAudioClientVtbl> = unsafe { Com::from_raw(raw)? };
        let loopback = if matches!(endpoint, Endpoint::SpeakerLoopback) {
            AUDCLNT_STREAMFLAGS_LOOPBACK
        } else {
            0
        };
        Self::initialize(client, loopback)
    }

    fn initialize(client: Com<IAudioClientVtbl>, extra_flags: u32) -> io::Result<Self> {
        let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | extra_flags;
        let format = stream_format();
        let hr = unsafe {
            (client.vtbl().initialize)(
                client.as_raw(),
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                BUFFER_HNS,
                0,
                &format,
                std::ptr::null(),
            )
        };
        check(hr, "IAudioClient::Initialize")?;
        Ok(Self { client })
    }

    fn buffer_frames(&self) -> io::Result<u32> {
        let mut frames = 0;
        check(
            unsafe { (self.client.vtbl().get_buffer_size)(self.client.as_raw(), &mut frames) },
            "GetBufferSize",
        )?;
        Ok(frames)
    }

    fn service<V>(&self, iid: &Guid) -> io::Result<Com<V>> {
        let mut raw = null_mut();
        check(
            unsafe { (self.client.vtbl().get_service)(self.client.as_raw(), iid, &mut raw) },
            "GetService",
        )?;
        unsafe { Com::from_raw(raw) }
    }

    fn start(&self) -> io::Result<()> {
        check(
            unsafe { (self.client.vtbl().start)(self.client.as_raw()) },
            "IAudioClient::Start",
        )
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        unsafe { (self.client.vtbl().stop)(self.client.as_raw()) };
    }
}

pub struct WasapiPlayback {
    render: Com<IAudioRenderClientVtbl>,
    client: Client,
    buffer_frames: u32,
}

impl WasapiPlayback {
    pub fn open() -> io::Result<Self> {
        let client = Client::open(&Endpoint::Speaker)?;
        let buffer_frames = client.buffer_frames()?;
        if buffer_frames < FRAME_SAMPLES as u32 {
            return Err(io::Error::other("WASAPI render buffer smaller than one frame"));
        }
        let render = client.service(&IID_IAUDIO_RENDER_CLIENT)?;
        client.start()?;
        Ok(Self {
            render,
            client,
            buffer_frames,
        })
    }
}

impl PlaybackStream for WasapiPlayback {
    fn write_frame(&mut self, frame: &[f32; FRAME_LEN]) -> io::Result<()> {
        let client = &self.client.client;
        loop {
            let mut padding = 0;
            check(
                unsafe { (client.vtbl().get_current_padding)(client.as_raw(), &mut padding) },
                "GetCurrentPadding",
            )?;
            if self.buffer_frames - padding >= FRAME_SAMPLES as u32 {
                break;
            }
            std::thread::sleep(POLL);
        }
        let mut data = null_mut();
        let render = self.render.vtbl();
        check(
            unsafe { (render.get_buffer)(self.render.as_raw(), FRAME_SAMPLES as u32, &mut data) },
            "GetBuffer",
        )?;
        unsafe { std::ptr::copy_nonoverlapping(frame.as_ptr(), data as *mut f32, FRAME_LEN) };
        check(
            unsafe { (render.release_buffer)(self.render.as_raw(), FRAME_SAMPLES as u32, 0) },
            "ReleaseBuffer",
        )
    }
}

pub struct WasapiCapture {
    capture: Com<IAudioCaptureClientVtbl>,
    _client: Client,
    staged: Vec<f32>,
    fill_silence: bool,
    last_frame: Instant,
}

impl WasapiCapture {
    pub fn open(endpoint: Endpoint) -> io::Result<Self> {
        let fill_silence = matches!(endpoint, Endpoint::SpeakerLoopback);
        let client = Client::open(&endpoint)?;
        let capture = client.service(&IID_IAUDIO_CAPTURE_CLIENT)?;
        client.start()?;
        Ok(Self {
            capture,
            _client: client,
            staged: Vec::with_capacity(FRAME_LEN * 4),
            fill_silence,
            last_frame: Instant::now(),
        })
    }

    fn drain_packets(&mut self) -> io::Result<()> {
        let vtbl = self.capture.vtbl();
        let raw = self.capture.as_raw();
        loop {
            let mut next = 0;
            check(
                unsafe { (vtbl.get_next_packet_size)(raw, &mut next) },
                "GetNextPacketSize",
            )?;
            if next == 0 {
                return Ok(());
            }
            let (mut data, mut frames, mut flags) = (null_mut(), 0u32, 0u32);
            let hr = unsafe { (vtbl.get_buffer)(raw, &mut data, &mut frames, &mut flags, null_mut(), null_mut()) };
            check(hr, "IAudioCaptureClient::GetBuffer")?;
            let samples = frames as usize * CHANNELS;
            if flags & AUDCLNT_BUFFERFLAGS_SILENT != 0 || data.is_null() {
                self.staged.resize(self.staged.len() + samples, 0.0);
            } else {
                self.staged
                    .extend_from_slice(unsafe { std::slice::from_raw_parts(data as *const f32, samples) });
            }
            check(
                unsafe { (vtbl.release_buffer)(raw, frames) },
                "IAudioCaptureClient::ReleaseBuffer",
            )?;
        }
    }
}

impl CaptureStream for WasapiCapture {
    fn read_frame(&mut self, frame: &mut [f32; FRAME_LEN]) -> io::Result<()> {
        loop {
            self.drain_packets()?;
            if self.staged.len() >= FRAME_LEN {
                frame.copy_from_slice(&self.staged[..FRAME_LEN]);
                self.staged.drain(..FRAME_LEN);
                self.last_frame = Instant::now();
                return Ok(());
            }
            if self.fill_silence && self.last_frame.elapsed() >= FRAME_DURATION * 2 {
                frame.fill(0.0);
                self.last_frame += FRAME_DURATION;
                return Ok(());
            }
            std::thread::sleep(POLL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_format_matches_c_layout() {
        assert_eq!(size_of::<WaveFormatEx>(), 18);
        let format = stream_format();
        assert_eq!({ format.block_align }, 8);
        assert_eq!({ format.avg_bytes_per_sec }, 384_000);
    }
}
