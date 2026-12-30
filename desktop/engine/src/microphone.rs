//! Opens microphones with the smallest buffer the driver accepts.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use rtrb::{Consumer, Producer, RingBuffer};
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::Thread;

/// 2.7 ms at 48 kHz.
const FAST_BUFFER: u32 = 128;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Microphone {
    pub id: String,
    pub name: String,
}

pub(crate) struct Listening {
    _stream: cpal::Stream,
    pub samples: Consumer<f32>,
    pub sample_rate: u32,
    pub name: String,
    delay_us: Arc<AtomicU32>,
}

impl Listening {
    pub fn delay_ms(&self) -> Option<f64> {
        let ms = self.delay_us.load(Ordering::Relaxed) as f64 / 1000.0;
        // Some drivers report nonsense, so drop the impossible.
        (ms > 0.0 && ms < 2000.0).then_some(ms)
    }
}

pub(crate) fn host() -> cpal::Host {
    #[cfg(all(target_os = "linux", feature = "jack"))]
    if let Ok(host) = cpal::host_from_id(cpal::HostId::Jack) {
        return host;
    }
    cpal::default_host()
}

fn name_of(device: &cpal::Device) -> String {
    device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "Microphone".into())
}

pub fn microphones() -> Vec<Microphone> {
    let Ok(devices) = host().input_devices() else { return Vec::new() };
    devices
        .filter_map(|d| Some(Microphone { id: d.id().ok()?.to_string(), name: name_of(&d) }))
        .collect()
}

/// `on_lost` runs once the driver says the microphone is gone.
pub(crate) fn open(
    id: Option<&str>,
    worker: Thread,
    on_lost: impl Fn() + Clone + Send + 'static,
) -> Result<Listening, String> {
    let host = host();
    let device = match id {
        Some(id) => id.parse().ok().and_then(|id| host.device_by_id(&id)).ok_or("That microphone isn't connected.")?,
        None => host.default_input_device().ok_or("No microphone was found.")?,
    };
    let supported = device.default_input_config().map_err(explain)?;
    let mut config: StreamConfig = supported.config();
    let mut sizes = vec![BufferSize::Default];
    if let SupportedBufferSize::Range { min, max } = *supported.buffer_size() {
        sizes.insert(0, BufferSize::Fixed(FAST_BUFFER.clamp(min, max)));
    }

    let mut problem = String::new();
    for size in sizes {
        config.buffer_size = size;
        let (producer, samples) = RingBuffer::new(config.sample_rate as usize);
        let delay_us = Arc::new(AtomicU32::new(0));
        let feed = Feed { producer, worker: worker.clone(), delay_us: delay_us.clone(), channels: config.channels.into(), inputs: LouderInput::default() };
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, feed, on_lost.clone()),
            SampleFormat::I16 => build::<i16>(&device, config, feed, on_lost.clone()),
            SampleFormat::F64 => build::<f64>(&device, config, feed, on_lost.clone()),
            SampleFormat::I24 => build::<cpal::I24>(&device, config, feed, on_lost.clone()),
            SampleFormat::I32 => build::<i32>(&device, config, feed, on_lost.clone()),
            SampleFormat::U16 => build::<u16>(&device, config, feed, on_lost.clone()),
            other => return Err(format!("This microphone uses a sound format ({other}) that isn't supported yet.")),
        };
        match stream.and_then(|s| s.play().map(|()| s)) {
            Ok(stream) => {
                let name = name_of(&device);
                return Ok(Listening { _stream: stream, samples, sample_rate: config.sample_rate, name, delay_us });
            }
            Err(error) => problem = explain(error),
        }
    }
    Err(problem)
}

struct Feed {
    producer: Producer<f32>,
    worker: Thread,
    delay_us: Arc<AtomicU32>,
    channels: usize,
    inputs: LouderInput,
}

/// Follows whichever of the first two inputs has the singer, since audio interfaces often
/// have the microphone in input 2. Later inputs can carry the computer's own playback.
#[derive(Default)]
struct LouderInput {
    power: [f32; 2],
    current: usize,
}

impl LouderInput {
    fn choose(&mut self, frames: impl Iterator<Item = [f32; 2]>) -> usize {
        for frame in frames {
            for (power, x) in self.power.iter_mut().zip(frame) {
                // Averages over about 1000 samples (20 ms).
                *power += (x * x - *power) * 0.001;
            }
        }
        // Only a clear difference (10 dB) switches, so a stereo microphone stays on one side.
        let other = 1 - self.current;
        if self.power[other] > 1e-6 && self.power[other] > 10.0 * self.power[self.current] {
            self.current = other;
        }
        self.current
    }
}

fn build<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut feed: Feed,
    on_lost: impl Fn() + Send + 'static,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    device.build_input_stream(
        config,
        move |data: &[T], info: &cpal::InputCallbackInfo| {
            let samples = || data.chunks_exact(feed.channels).map(|f| [0, 1].map(|c| f.get(c).map_or(0.0, |s| f32::from_sample_(*s))));
            let input = feed.inputs.choose(samples());
            for frame in samples() {
                // When the worker is a full second behind, losing audio is all that's left.
                let _ = feed.producer.push(frame[input]);
            }
            let at = info.timestamp();
            let delay = at.callback.saturating_duration_since(at.capture).as_micros();
            feed.delay_us.store(delay.min(u32::MAX as u128) as u32, Ordering::Relaxed);
            feed.worker.unpark();
        },
        move |error: cpal::Error| {
            // Others, such as a short dropout, leave the stream running.
            if matches!(error.kind(), ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated | ErrorKind::HostUnavailable) {
                on_lost();
            }
        },
        None,
    )
}

fn explain(error: cpal::Error) -> String {
    match error.kind() {
        ErrorKind::PermissionDenied => {
            "Vox2MIDI isn't allowed to use the microphone. Allow it in your system's privacy settings.".into()
        }
        ErrorKind::DeviceBusy => "Another app is using this microphone.".into(),
        _ => format!("The microphone could not be opened. {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_input_with_the_singer() {
        let hum = |a: f32, b: f32| (0..4800).map(move |n| (n as f32 * 0.03).sin()).map(move |x| [a * x, b * x]);
        let mut inputs = LouderInput::default();
        assert_eq!(inputs.choose(hum(0.0, 0.0)), 0);
        assert_eq!(inputs.choose(hum(0.04, 0.05)), 0);
        assert_eq!(inputs.choose(hum(0.0001, 0.05)), 1);
        assert_eq!(inputs.choose(hum(0.0, 0.0)), 1);
        assert_eq!(inputs.choose(hum(0.05, 0.0001)), 0);
    }
}
