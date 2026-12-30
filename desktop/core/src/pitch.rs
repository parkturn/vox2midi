//! Streaming pitch estimate for one voice, one frame about every 3 ms.
//!
//! Each candidate pitch is judged on only as much recent audio as it needs (1.5 of its
//! own periods), so high notes are not held back by the window low notes require.

const WINDOW_PERIODS: f64 = 1.5;
const MIN_WINDOW_S: f64 = 0.010;
const LEVEL_WINDOW_S: f64 = 0.010;
const HOP_S: f64 = 0.003;
const MIN_CONFIDENCE: f64 = 0.80;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Fractional MIDI note number, or None when no clear pitch was heard.
    pub pitch: Option<f64>,
    /// Loudness (RMS) of the last few milliseconds, where 1.0 is full scale.
    pub level: f64,
}

pub struct PitchTracker {
    rate: f64,
    min_hz: f64,
    max_hz: f64,
    hop: usize,
    level_size: usize,

    // Low-pass filter and decimation. Voice pitch does not need the full rate.
    decimate: usize,
    fir: Vec<f32>,
    raw: Vec<f32>, // last fir.len() input samples, written twice so a full run is contiguous
    raw_at: usize,
    phase: usize,

    first_lag: usize,
    windows: Vec<usize>, // one per lag
    longest: usize,
    audio: Vec<f32>, // history followed by the hop being filled
    size: usize,
    filled: usize,
    energy: Vec<f64>, // running sum of squares over `audio`
    matches: Vec<f64>,
}

impl PitchTracker {
    pub fn new(sample_rate: u32) -> Self {
        Self::with_range(sample_rate, 65.0, 1000.0)
    }

    pub fn with_range(sample_rate: u32, min_hz: f64, max_hz: f64) -> Self {
        let sample_rate = sample_rate as f64;
        let decimate = ((sample_rate / 16000.0).round_ties_even() as usize).max(1);
        let rate = sample_rate / decimate as f64;
        let hop = ((HOP_S * rate).round_ties_even() as usize).max(1);

        // One extra lag on each side so a pitch at the limit still forms a peak.
        let first_lag = ((rate / max_hz) as usize).saturating_sub(1).max(1);
        let last_lag = (rate / min_hz) as usize + 2;
        let windows: Vec<usize> = (first_lag..=last_lag)
            .map(|lag| (lag as f64 * WINDOW_PERIODS).max(MIN_WINDOW_S * rate) as usize)
            .collect();
        let longest = *windows.iter().max().unwrap();
        let size = longest + last_lag;
        let fir = low_pass(decimate);

        Self {
            rate,
            min_hz,
            max_hz,
            hop,
            level_size: ((LEVEL_WINDOW_S * rate).round_ties_even() as usize).max(1),
            decimate,
            raw: vec![0.0; fir.len() * 2],
            fir,
            raw_at: 0,
            phase: 0,
            first_lag,
            matches: vec![0.0; windows.len()],
            windows,
            longest,
            audio: vec![0.0; size + hop],
            size,
            filled: 0,
            energy: vec![0.0; size + 1],
        }
    }

    pub fn hop_seconds(&self) -> f64 {
        self.hop as f64 / self.rate
    }

    /// Add samples of any length. `on_frame` runs once for each finished frame.
    pub fn feed(&mut self, samples: impl IntoIterator<Item = f32>, mut on_frame: impl FnMut(Frame)) {
        let taps = self.fir.len();
        for sample in samples {
            // A driver glitch must not poison the filter's history.
            let sample = if sample.is_finite() { sample } else { 0.0 };
            self.raw[self.raw_at] = sample;
            self.raw[self.raw_at + taps] = sample;
            self.raw_at = (self.raw_at + 1) % taps;
            let keep = self.phase == 0;
            self.phase = (self.phase + 1) % self.decimate;
            if !keep {
                continue;
            }
            self.audio[self.size + self.filled] =
                dot(&self.raw[self.raw_at..self.raw_at + taps], &self.fir);
            self.filled += 1;
            if self.filled == self.hop {
                self.filled = 0;
                self.audio.copy_within(self.hop.., 0);
                on_frame(self.analyze());
            }
        }
    }

    fn analyze(&mut self) -> Frame {
        let n = self.size;
        let audio = &self.audio[..n];
        let mut sum = 0.0;
        for (i, &x) in audio.iter().enumerate() {
            sum += x as f64 * x as f64;
            self.energy[i + 1] = sum;
        }
        let energy = |from: usize, to: usize| self.energy[to] - self.energy[from];
        let level = (energy(n - self.level_size, n) / self.level_size as f64).max(0.0).sqrt();
        debug_assert!(self.longest <= n);

        // Normalized difference: 1.0 means the last window repeats exactly at this lag.
        for (i, &window) in self.windows.iter().enumerate() {
            let lag = self.first_lag + i;
            let start = n - window;
            let shared = dot(&audio[start..], &audio[start - lag..n - lag]) as f64;
            let total = energy(start, n) + energy(start - lag, n - lag);
            self.matches[i] = 2.0 * shared / (total + 1e-9);
        }

        Frame { pitch: self.pick_peak(), level }
    }

    fn pick_peak(&self) -> Option<f64> {
        let m = &self.matches;
        let is_peak = |i: usize| m[i] >= m[i - 1] && m[i] > m[i + 1];
        let inner = 1..m.len() - 1;
        let best = inner.clone().filter(|&i| is_peak(i)).map(|i| m[i]).fold(0.0, f64::max);
        if best < MIN_CONFIDENCE {
            return None;
        }
        // The earliest near-best peak is the pitch; later ones are octaves below it.
        let enough = (0.93 * best).max(MIN_CONFIDENCE);
        let i = inner.clone().find(|&i| is_peak(i) && m[i] >= enough)?;
        let (a, b, c) = (m[i - 1], m[i], m[i + 1]);
        let curve = a - 2.0 * b + c;
        let shift = if curve.abs() > 1e-9 { (0.5 * (a - c) / curve).clamp(-0.5, 0.5) } else { 0.0 };
        let hz = self.rate / ((self.first_lag + i) as f64 + shift);
        (self.min_hz..=self.max_hz).contains(&hz).then(|| 69.0 + 12.0 * (hz / 440.0).log2())
    }
}

/// Windowed-sinc low-pass filter, cutting just below the decimated rate's limit.
fn low_pass(decimate: usize) -> Vec<f32> {
    use std::f64::consts::PI;
    if decimate == 1 {
        return vec![1.0];
    }
    let taps = 8 * decimate + 1;
    let raw: Vec<f64> = (0..taps)
        .map(|i| {
            let x = PI * 0.8 * (i as f64 - (taps - 1) as f64 / 2.0) / decimate as f64;
            let sinc = if x == 0.0 { 1.0 } else { x.sin() / x };
            sinc * (0.54 - 0.46 * (2.0 * PI * i as f64 / (taps - 1) as f64).cos())
        })
        .collect();
    let total: f64 = raw.iter().sum();
    raw.iter().map(|x| (x / total) as f32).collect()
}

/// Summed in eight lanes so the compiler can use vector instructions.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0.0f32; 8];
    let ((a, a_rest), (b, b_rest)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum();
    for (x, y) in a.iter().zip(b) {
        for i in 0..8 {
            lanes[i] += x[i] * y[i];
        }
    }
    lanes.iter().sum::<f32>() + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{midi_to_hz, Scale};

    fn hum(note: u8, rate: u32, partials: &[f64]) -> Vec<f32> {
        let f = midi_to_hz(note as f64);
        (0..rate as usize * 15 / 100)
            .map(|n| {
                let t = n as f64 / rate as f64;
                let tone = |(i, a): (usize, &f64)| a * (std::f64::consts::TAU * f * (i + 1) as f64 * t).sin();
                0.05 * partials.iter().enumerate().map(tone).sum::<f64>() as f32
            })
            .collect()
    }

    fn frames(tracker: &mut PitchTracker, audio: &[f32], block: usize) -> Vec<Frame> {
        let mut out = Vec::new();
        for part in audio.chunks(block) {
            tracker.feed(part.iter().copied(), |f| out.push(f));
        }
        out
    }

    #[test]
    fn detects_every_note_in_vocal_range() {
        for rate in [16000, 44100, 48000, 96000] {
            for partials in [&[1.0][..], &[1.0, 0.5, 0.25], &[0.5, 1.0, 0.4]] {
                for note in 40..80 {
                    let out = frames(&mut PitchTracker::new(rate), &hum(note, rate, partials), 128);
                    let pitch = out.last().unwrap().pitch;
                    assert_eq!(pitch.map(|p| Scale::CHROMATIC.nearest(p)), Some(note), "{rate} Hz {partials:?}");
                }
            }
        }
    }

    #[test]
    fn bass_range_reaches_low_e() {
        let out = frames(&mut PitchTracker::with_range(48000, 40.0, 400.0), &hum(28, 48000, &[1.0, 0.5, 0.25]), 128);
        assert_eq!(Scale::CHROMATIC.nearest(out.last().unwrap().pitch.unwrap()), 28);
    }

    #[test]
    fn silence_has_no_pitch() {
        let out = frames(&mut PitchTracker::new(48000), &[0.0; 4096], 128);
        assert!(!out.is_empty() && out.iter().all(|f| f.pitch.is_none() && f.level == 0.0));
    }

    #[test]
    fn block_size_does_not_change_the_result() {
        let audio = hum(57, 48000, &[1.0, 0.5, 0.25]);
        let whole = frames(&mut PitchTracker::new(48000), &audio, audio.len());
        for block in [1, 14, 128, 441] {
            assert_eq!(frames(&mut PitchTracker::new(48000), &audio, block), whole);
        }
    }

    #[test]
    fn recovers_after_invalid_samples() {
        let mut tracker = PitchTracker::new(48000);
        frames(&mut tracker, &[f32::NAN, f32::INFINITY], 2);
        let out = frames(&mut tracker, &hum(57, 48000, &[1.0]), 128);
        assert_eq!(out.last().unwrap().pitch.map(|p| p.round()), Some(57.0));
    }
}
