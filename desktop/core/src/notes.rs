//! Turns pitch frames into note starts, changes and ends.

use crate::{Frame, Scale};

// Waits at the default stability setting, tuned on recordings of real singing.
pub const DEFAULT_STABILITY_MS: f64 = 45.0;
const START_MS: f64 = 18.0; // first note after silence
const LEAP_MS: f64 = 36.0; // change of more than about a semitone
const STEP_MS: f64 = 96.0; // neighboring note: usually a wobble or slide, so wait longer
const SETTLE_MS: f64 = 36.0; // part of a change that must hold steady

const SILENCE_MS: f64 = 18.0; // level dropped: the note is over
const UNCLEAR_MS: f64 = 45.0; // still loud but no pitch: often a consonant or rasp inside a note
const STEADY: f64 = 0.5; // semitones the pitch may move while a note is being confirmed
const MARGIN: f64 = 0.24; // semitones closer to the new note than the held one

const HISTORY: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteSettings {
    pub scale: Scale,
    /// Lower is faster, higher is steadier.
    pub stability_ms: f64,
    /// Quieter than this counts as silence.
    pub min_level: f64,
}

impl Default for NoteSettings {
    fn default() -> Self {
        Self { scale: Scale::CHROMATIC, stability_ms: DEFAULT_STABILITY_MS, min_level: 0.006 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// This note starts. If another note was held, it ends now.
    On(u8),
    Off(u8),
}

struct Waits {
    start: usize,
    leap: usize,
    step: usize,
    settle: usize,
    silence: usize,
    unclear: usize,
}

pub struct NoteTracker {
    hop_ms: f64,
    settings: NoteSettings,
    waits: Waits,
    active: Option<u8>,
    gap: usize,
    away: usize, // consecutive frames nearer to another note than the held one
    pitches: [f64; HISTORY],
    len: usize,
}

impl NoteTracker {
    pub fn new(hop_seconds: f64, settings: NoteSettings) -> Self {
        let hop_ms = hop_seconds * 1000.0;
        Self {
            hop_ms,
            settings,
            waits: waits(hop_ms, &settings),
            active: None,
            gap: 0,
            away: 0,
            pitches: [0.0; HISTORY],
            len: 0,
        }
    }

    /// Takes effect from the next frame. A held note keeps sounding until the voice moves.
    pub fn set(&mut self, settings: NoteSettings) {
        self.settings = settings;
        self.waits = waits(self.hop_ms, &settings);
    }

    pub fn active(&self) -> Option<u8> {
        self.active
    }

    /// Ends the held note, for example when the microphone disappears.
    pub fn release(&mut self) -> Option<Change> {
        self.len = 0;
        self.gap = 0;
        self.away = 0;
        self.active.take().map(Change::Off)
    }

    pub fn update(&mut self, frame: Frame) -> Option<Change> {
        let loud = frame.level > self.settings.min_level;
        let Some(pitch) = frame.pitch.filter(|_| loud) else {
            self.gap += 1;
            if self.gap >= 3 {
                self.len = 0;
                self.away = 0;
            }
            let wait = if loud { self.waits.unclear } else { self.waits.silence };
            return if self.gap >= wait { self.active.take().map(Change::Off) } else { None };
        };

        self.gap = 0;
        self.push(pitch);
        let Some(active) = self.active else {
            let note = self.steady_note(self.waits.start)?;
            return Some(self.start(note));
        };

        let distance = (pitch - active as f64).abs();
        let nearest = self.settings.scale.nearest(pitch) as f64;
        if distance - (pitch - nearest).abs() < MARGIN {
            self.away = 0;
            return None;
        }
        self.away += 1;
        if self.away < if distance < 1.6 { self.waits.step } else { self.waits.leap } {
            return None;
        }
        let note = self.steady_note(self.waits.settle)?;
        (note != active).then(|| self.start(note))
    }

    fn start(&mut self, note: u8) -> Change {
        self.active = Some(note);
        self.away = 0;
        Change::On(note)
    }

    fn push(&mut self, pitch: f64) {
        if self.len == HISTORY {
            self.pitches.copy_within(1.., 0);
            self.len -= 1;
        }
        self.pitches[self.len] = pitch;
        self.len += 1;
    }

    fn steady_note(&self, frames: usize) -> Option<u8> {
        let recent = &self.pitches[self.len.checked_sub(frames)?..self.len];
        let mut sorted = [0.0; HISTORY];
        let sorted = &mut sorted[..frames];
        sorted.copy_from_slice(recent);
        sorted.sort_unstable_by(f64::total_cmp);
        if sorted[frames - 1] - sorted[0] > STEADY {
            return None;
        }
        let median = (sorted[(frames - 1) / 2] + sorted[frames / 2]) / 2.0;
        Some(self.settings.scale.nearest(median))
    }
}

fn waits(hop_ms: f64, settings: &NoteSettings) -> Waits {
    let frames = |ms: f64| ((ms / hop_ms).round_ties_even() as usize).clamp(2, HISTORY);
    let scaled = |ms: f64| frames(ms * settings.stability_ms / DEFAULT_STABILITY_MS);
    Waits {
        start: scaled(START_MS),
        leap: scaled(LEAP_MS),
        step: scaled(STEP_MS),
        settle: scaled(SETTLE_MS),
        silence: frames(SILENCE_MS),
        unclear: frames(UNCLEAR_MS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Change::{Off, On};

    const HOP: f64 = 0.003;

    fn frame(pitch: Option<f64>, level: f64) -> Frame {
        Frame { pitch, level }
    }

    /// Feed one pitch (or None for silence) per 3 ms frame; return (ms, change).
    fn play(pitches: impl IntoIterator<Item = Option<f64>>, settings: NoteSettings) -> Vec<(u32, Change)> {
        let mut tracker = NoteTracker::new(HOP, settings);
        (1..)
            .zip(pitches)
            .filter_map(|(i, p)| {
                let level = if p.is_some() { 0.05 } else { 0.0 };
                tracker.update(frame(p, level)).map(|c| (i * 3, c))
            })
            .collect()
    }

    fn run(parts: &[(f64, usize)]) -> Vec<Option<f64>> {
        parts.iter().flat_map(|&(p, n)| vec![Some(p); n]).collect()
    }

    #[test]
    fn note_starts_and_ends_quickly() {
        let mut pitches = run(&[(60.0, 50)]);
        pitches.extend([None; 20]);
        assert_eq!(play(pitches, NoteSettings::default()), [(18, On(60)), (168, Off(60))]);
    }

    #[test]
    fn leap_changes_faster_than_step() {
        assert_eq!(play(run(&[(60.0, 50), (67.0, 50)]), NoteSettings::default())[1], (186, On(67)));
        assert_eq!(play(run(&[(60.0, 50), (61.0, 50)]), NoteSettings::default())[1], (246, On(61)));
    }

    #[test]
    fn wobble_does_not_retrigger() {
        let mut pitches = run(&[(60.0, 20)]);
        for _ in 0..10 {
            pitches.extend([60.0, 60.4, 60.8, 60.8, 60.4, 60.0, 59.4, 59.2, 59.4].map(Some));
        }
        assert_eq!(play(pitches, NoteSettings::default()), [(18, On(60))]);
    }

    #[test]
    fn short_consonant_does_not_retrigger() {
        let mut tracker = NoteTracker::new(HOP, NoteSettings::default());
        let sung = [frame(Some(60.0), 0.05); 10];
        let consonant = [frame(None, 0.05); 10];
        let changes: Vec<_> = [sung, consonant, sung].iter().flatten().filter_map(|f| tracker.update(*f)).collect();
        assert_eq!(changes, [On(60)]);
    }

    #[test]
    fn off_scale_pitch_does_not_flip_between_scale_notes() {
        let mut pitches = run(&[(62.0, 20)]);
        pitches.extend([Some(61.1), Some(60.9)].repeat(100));
        let settings = NoteSettings { scale: Scale::major(0), ..Default::default() };
        assert_eq!(play(pitches, settings), [(18, On(62))]);
    }

    #[test]
    fn stability_scales_the_wait() {
        let settings = NoteSettings { stability_ms: 90.0, ..Default::default() };
        assert_eq!(play(run(&[(60.0, 50)]), settings), [(36, On(60))]);
    }

    #[test]
    fn changing_settings_keeps_the_held_note() {
        let mut tracker = NoteTracker::new(HOP, NoteSettings::default());
        for _ in 0..10 {
            tracker.update(frame(Some(61.0), 0.05));
        }
        tracker.set(NoteSettings { scale: Scale::major(0), ..Default::default() });
        assert_eq!(tracker.active(), Some(61));
        assert_eq!(tracker.release(), Some(Off(61)));
        assert_eq!(tracker.release(), None);
    }
}
