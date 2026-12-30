//! The live path from samples to MIDI messages, separate from any device.

use crate::{Event, VoiceFrame};
use vox2midi_core::{Change, NoteSettings, NoteTracker, PitchTracker};

/// About one screen refresh. Sending every 3 ms frame alone would only cost time.
const BATCH_S: f64 = 0.016;

pub(crate) struct Performer {
    pitch: PitchTracker,
    notes: NoteTracker,
    min_level: f64,
    hop: f64,
    time: f64,
    batch: Vec<VoiceFrame>,
}

impl Performer {
    /// `time` continues the clock of an earlier microphone.
    pub fn new(sample_rate: u32, settings: NoteSettings, time: f64) -> Self {
        let pitch = PitchTracker::new(sample_rate);
        let hop = pitch.hop_seconds();
        Self { notes: NoteTracker::new(hop, settings), min_level: settings.min_level, pitch, hop, time, batch: Vec::new() }
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn held(&self) -> Option<u8> {
        self.notes.active()
    }

    pub fn set(&mut self, settings: NoteSettings) {
        self.min_level = settings.min_level;
        self.notes.set(settings);
    }

    pub fn feed(
        &mut self,
        samples: impl IntoIterator<Item = f32>,
        send: &mut dyn FnMut([u8; 3]),
        tell: &mut dyn FnMut(Event),
    ) {
        let Self { pitch, notes, min_level, hop, time, batch } = self;
        pitch.feed(samples, |frame| {
            *time += *hop;
            let held = notes.active();
            let change = notes.update(frame);
            // Room noise can have a pitch too, but it isn't the voice.
            let voice = frame.pitch.filter(|_| frame.level > *min_level);
            batch.push(VoiceFrame { time: *time, pitch: voice, level: frame.level });
            if let Some(change) = change {
                // Approximate how hard the note is played from how loud the voice is.
                let velocity = (45.0 + frame.level * 1700.0).clamp(45.0, 120.0) as u8;
                play(held, change, velocity, *time, send, tell);
            }
            if batch.len() as f64 * *hop >= BATCH_S {
                tell(Event::Voice { frames: std::mem::take(batch) });
            }
        });
    }

    /// Ends the held note.
    pub fn release(&mut self, send: &mut dyn FnMut([u8; 3]), tell: &mut dyn FnMut(Event)) {
        let held = self.notes.active();
        if let Some(change) = self.notes.release() {
            play(held, change, 0, self.time, send, tell);
        }
    }
}

fn play(held: Option<u8>, change: Change, velocity: u8, time: f64, send: &mut dyn FnMut([u8; 3]), tell: &mut dyn FnMut(Event)) {
    // MIDI goes out before the window hears about it.
    if let Some(note) = held {
        send([0x80, note, 0]);
    }
    if let Change::On(note) = change {
        send([0x90, note, velocity]);
    }
    if let Some(note) = held {
        tell(Event::NoteOff { time, note });
    }
    if let Change::On(note) = change {
        tell(Event::NoteOn { time, note, velocity });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(note: f64, seconds: f64) -> Vec<f32> {
        let hz = vox2midi_core::midi_to_hz(note);
        (0..(44100.0 * seconds) as usize)
            .map(|n| 0.05 * (std::f64::consts::TAU * hz * n as f64 / 44100.0).sin() as f32)
            .collect()
    }

    fn perform(audio: &[f32]) -> (Performer, Vec<[u8; 2]>, Vec<Event>) {
        let mut performer = Performer::new(44100, NoteSettings::default(), 0.0);
        let (mut sent, mut told) = (Vec::new(), Vec::new());
        for block in audio.chunks(128) {
            performer.feed(block.iter().copied(), &mut |m| sent.push([m[0], m[1]]), &mut |e| told.push(e));
        }
        (performer, sent, told)
    }

    #[test]
    fn a_change_ends_the_old_note_before_the_new_one() {
        let audio = [tone(57.0, 0.3), tone(64.0, 0.3), vec![0.0; 4410]].concat();
        let (performer, sent, _) = perform(&audio);
        assert_eq!(sent, [[0x90, 57], [0x80, 57], [0x90, 64], [0x80, 64]]);
        assert_eq!(performer.notes.active(), None);
    }

    #[test]
    fn release_ends_the_held_note_once() {
        let (mut performer, mut sent, _) = perform(&tone(57.0, 0.3));
        for _ in 0..2 {
            performer.release(&mut |m| sent.push([m[0], m[1]]), &mut |_| {});
        }
        assert_eq!(sent, [[0x90, 57], [0x80, 57]]);
    }

    #[test]
    fn the_window_gets_every_frame_in_order() {
        let (performer, _, told) = perform(&tone(57.0, 0.5));
        let times: Vec<f64> = told
            .iter()
            .flat_map(|e| if let Event::Voice { frames } = e { frames.clone() } else { vec![] })
            .map(|f| f.time)
            .collect();
        assert!(times.windows(2).all(|w| w[1] > w[0]));
        assert!(performer.time() - times.last().unwrap() < 0.02);
    }
}
