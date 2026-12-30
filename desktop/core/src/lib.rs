//! Turns a voice into notes. Samples go in, pitch frames and note changes come out.
//!
//! Nothing here knows about microphones, MIDI ports or windows, so the same code can
//! run in the desktop app and, later, in an Ableton plugin. Nothing allocates while
//! audio is running.

mod notes;
mod pitch;
mod scale;

pub use notes::{Change, NoteSettings, NoteTracker, DEFAULT_STABILITY_MS};
pub use pitch::{Frame, PitchTracker};
pub use scale::{midi_to_hz, Scale};
