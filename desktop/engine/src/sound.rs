//! A small built-in instrument, so a first hum can be heard before Live is set up.

use crate::microphone::host;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use rtrb::{Consumer, Producer, RingBuffer};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const BUFFER: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Instrument {
    Keys,
    Strings,
    Lead,
    Pad,
}

struct Voice {
    /// How much triangle, sawtooth and octave above.
    mix: [f32; 3],
    detune: f32,
    attack_s: f32,
    /// How long a held note lasts. Every voice fades by itself, so a note that the microphone
    /// picks up from speakers can't hold itself forever.
    fade_s: f32,
    release_s: f32,
    /// Filter opening in Hz at full volume.
    bright_hz: f32,
}

impl Instrument {
    fn voice(self) -> Voice {
        match self {
            Self::Keys => Voice { mix: [0.9, 0.0, 0.3], detune: 1.003, attack_s: 0.003, fade_s: 1.6, release_s: 0.05, bright_hz: 9000.0 },
            Self::Strings => Voice { mix: [0.2, 0.7, 0.0], detune: 1.007, attack_s: 0.05, fade_s: 5.0, release_s: 0.12, bright_hz: 5000.0 },
            Self::Lead => Voice { mix: [0.0, 0.9, 0.1], detune: 1.004, attack_s: 0.003, fade_s: 4.0, release_s: 0.03, bright_hz: 12000.0 },
            Self::Pad => Voice { mix: [0.8, 0.1, 0.4], detune: 1.006, attack_s: 0.09, fade_s: 6.0, release_s: 0.3, bright_hz: 3000.0 },
        }
    }
}

pub(crate) struct Sound {
    _stream: cpal::Stream,
    messages: Producer<[u8; 3]>,
    device: String,
    lost: Arc<AtomicBool>,
}

impl Sound {
    /// Plays on the computer's default output.
    pub fn open(instrument: Instrument) -> Result<Self, String> {
        let device = host().default_output_device().ok_or("No headphones or speakers were found.")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let mut config: StreamConfig = supported.config();
        let mut sizes = vec![BufferSize::Default];
        if let SupportedBufferSize::Range { min, max } = *supported.buffer_size() {
            sizes.insert(0, BufferSize::Fixed(BUFFER.clamp(min, max)));
        }
        let mut problem = String::new();
        for size in sizes {
            config.buffer_size = size;
            let (messages, inbox) = RingBuffer::new(64);
            let lost = Arc::new(AtomicBool::new(false));
            let synth = Synth::new(config.sample_rate as f32, instrument);
            let stream = match supported.sample_format() {
                SampleFormat::F32 => build::<f32>(&device, config, synth, inbox, lost.clone()),
                SampleFormat::I16 => build::<i16>(&device, config, synth, inbox, lost.clone()),
                SampleFormat::I24 => build::<cpal::I24>(&device, config, synth, inbox, lost.clone()),
                SampleFormat::I32 => build::<i32>(&device, config, synth, inbox, lost.clone()),
                SampleFormat::F64 => build::<f64>(&device, config, synth, inbox, lost.clone()),
                SampleFormat::U16 => build::<u16>(&device, config, synth, inbox, lost.clone()),
                other => return Err(format!("Sound format {other} isn't supported.")),
            };
            match stream.and_then(|s| s.play().map(|()| s)) {
                Ok(stream) => return Ok(Self { _stream: stream, messages, device: id_of(&device), lost }),
                Err(error) => problem = error.to_string(),
            }
        }
        Err(problem)
    }

    /// Takes the same messages as the MIDI port.
    pub fn send(&mut self, message: [u8; 3]) {
        let _ = self.messages.push(message);
    }

    /// Whether the output went away, so nothing can be heard until this is opened again.
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    /// Whether the default output is another one now, for example because headphones were plugged in.
    pub fn moved(&self) -> bool {
        host().default_output_device().is_some_and(|device| id_of(&device) != self.device)
    }
}

fn id_of(device: &cpal::Device) -> String {
    device.id().map(|id| id.to_string()).unwrap_or_default()
}

fn build<T>(device: &cpal::Device, config: StreamConfig, mut synth: Synth, mut inbox: Consumer<[u8; 3]>, lost: Arc<AtomicBool>) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            while let Ok(message) = inbox.pop() {
                synth.play(message);
            }
            for frame in data.chunks_mut(channels) {
                frame.fill(T::from_sample_(synth.next()));
            }
        },
        move |error: cpal::Error| {
            // Others, such as a short dropout, leave the stream running.
            if matches!(error.kind(), ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated | ErrorKind::HostUnavailable) {
                lost.store(true, Ordering::Relaxed);
            }
        },
        None,
    )
}

/// Plays one note at a time, like the voice that controls it.
struct Synth {
    voice: Voice,
    rate: f32,
    held: Option<u8>,
    target_hz: f32,
    hz: f32,
    phases: [f32; 2],
    /// Where the volume is heading, and how loud it is now.
    goal: f32,
    volume: f32,
    filter: [f32; 2],
}

impl Synth {
    fn new(rate: f32, instrument: Instrument) -> Self {
        Self { voice: instrument.voice(), rate, held: None, target_hz: 220.0, hz: 220.0, phases: [0.0; 2], goal: 0.0, volume: 0.0, filter: [0.0; 2] }
    }

    fn play(&mut self, [kind, note, velocity]: [u8; 3]) {
        if kind & 0xF0 == 0x90 {
            self.target_hz = vox2midi_core::midi_to_hz(note as f64) as f32;
            if self.volume < 0.001 {
                self.hz = self.target_hz;
            }
            self.goal = 0.1 + 0.25 * velocity as f32 / 127.0;
            self.held = Some(note);
        } else if self.held == Some(note) {
            self.held = None;
            self.goal = 0.0;
        }
    }

    fn next(&mut self) -> f32 {
        let Voice { mix, detune, attack_s, fade_s, release_s, bright_hz } = self.voice;
        let toward = |seconds: f32| 1.0 / (seconds * self.rate);
        self.hz += (self.target_hz - self.hz) * toward(0.006);
        self.volume += (self.goal - self.volume) * toward(if self.goal > self.volume { attack_s } else { release_s });
        self.goal -= self.goal * toward(fade_s);
        let mut wave = 0.0;
        for (phase, detune) in self.phases.iter_mut().zip([1.0, detune]) {
            *phase = (*phase + self.hz * detune / self.rate).fract();
            let shapes = [4.0 * (*phase - 0.5).abs() - 1.0, 2.0 * *phase - 1.0, (TAU * 2.0 * *phase).sin()];
            wave += mix.iter().zip(shapes).map(|(m, s)| m * s).sum::<f32>() * 0.5;
        }
        // Louder notes are brighter, and every note gets darker as it fades.
        let open = 1.0 - (-TAU * (500.0 + bright_hz * self.volume) / self.rate).exp();
        self.filter[0] += (wave - self.filter[0]) * open;
        self.filter[1] += (self.filter[0] - self.filter[1]) * open;
        self.filter[1] * self.volume
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loudest(synth: &mut Synth, seconds: f32) -> f32 {
        (0..(48000.0 * seconds) as usize).map(|_| synth.next().abs()).fold(0.0, f32::max)
    }

    #[test]
    fn notes_sound_at_once_change_without_a_gap_and_end() {
        let mut synth = Synth::new(48000.0, Instrument::Keys);
        assert_eq!(loudest(&mut synth, 0.1), 0.0);
        synth.play([0x90, 60, 100]);
        let first = loudest(&mut synth, 0.02);
        assert!((0.1..0.6).contains(&first), "{first}");
        // A late Note Off for the old note must not cut the new one.
        synth.play([0x90, 64, 100]);
        synth.play([0x80, 60, 0]);
        loudest(&mut synth, 0.1);
        assert!(loudest(&mut synth, 0.05) > 0.1);
        synth.play([0x80, 64, 0]);
        loudest(&mut synth, 0.5);
        assert!(loudest(&mut synth, 0.1) < 0.001);
    }

    #[test]
    fn a_held_note_fades() {
        for instrument in [Instrument::Keys, Instrument::Strings, Instrument::Lead, Instrument::Pad] {
            let mut synth = Synth::new(48000.0, instrument);
            synth.play([0x90, 60, 127]);
            let peak = loudest(&mut synth, 1.0);
            assert!((0.1..0.6).contains(&peak), "{instrument:?} {peak}");
            loudest(&mut synth, 30.0);
            assert!(loudest(&mut synth, 0.1) < 0.003);
        }
    }
}
