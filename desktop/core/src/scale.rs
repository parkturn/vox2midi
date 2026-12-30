//! Which notes a sung pitch may become.

/// A set of allowed pitch classes, as seen from C.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale {
    allowed: [bool; 12],
}

impl Scale {
    pub const CHROMATIC: Scale = Scale { allowed: [true; 12] };

    pub fn major(key: u8) -> Self {
        Self::from_steps(key, &[0, 2, 4, 5, 7, 9, 11])
    }

    pub fn natural_minor(key: u8) -> Self {
        Self::from_steps(key, &[0, 2, 3, 5, 7, 8, 10])
    }

    fn from_steps(key: u8, steps: &[u8]) -> Self {
        let mut allowed = [false; 12];
        for step in steps {
            allowed[(key as usize + *step as usize) % 12] = true;
        }
        Self { allowed }
    }

    /// The allowed MIDI note closest to a fractional one. On a tie the lower note wins.
    pub fn nearest(&self, pitch: f64) -> u8 {
        let base = pitch.clamp(0.0, 127.0) as i32;
        let mut best: Option<i32> = None;
        // No scale here has a gap wider than two semitones, so this always finds a note.
        for note in (base - 2).max(0)..=(base + 3).min(127) {
            let closer = best.is_none_or(|b| (note as f64 - pitch).abs() < (b as f64 - pitch).abs());
            if self.allowed[note as usize % 12] && closer {
                best = Some(note);
            }
        }
        best.unwrap_or(base) as u8
    }
}

pub fn midi_to_hz(pitch: f64) -> f64 {
    440.0 * ((pitch - 69.0) / 12.0).exp2()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_to_the_scale() {
        assert_eq!(Scale::CHROMATIC.nearest(61.2), 61);
        assert_eq!(Scale::major(0).nearest(61.2), 62);
        assert_eq!(Scale::natural_minor(9).nearest(61.2), 62);
        assert_eq!(Scale::major(2).nearest(61.2), 61);
    }

    #[test]
    fn stays_inside_the_midi_range() {
        assert_eq!(Scale::CHROMATIC.nearest(-5.0), 0);
        assert_eq!(Scale::CHROMATIC.nearest(140.0), 127);
    }
}
