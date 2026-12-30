//! Listens to a microphone and plays the notes it hears on a MIDI port.
//!
//! The audio driver's callback only copies samples into a ring buffer and wakes the
//! worker thread. The worker finds the notes, sends MIDI at once, and then tells the
//! window, so a slow window can never hold a note back.

mod microphone;
mod midi;
mod performer;
mod sound;
#[cfg(windows)]
mod windows_port;
mod worker;

use serde::{Deserialize, Serialize};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use vox2midi_core::{NoteSettings, Scale};

pub use microphone::{microphones, Microphone};
pub use midi::{inputs, outputs, own_port, OwnPort};
pub use sound::Instrument;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Id of the microphone, or None for the system default.
    pub microphone: Option<String>,
    /// Name of a MIDI port. None is Vox2MIDI's own port, or where Windows can't create
    /// one, the first loopback port found.
    pub output: Option<String>,
    /// Pitch class of the key, 0 = C.
    pub key: u8,
    pub scale: ScaleKind,
    /// 0 is quickest, 100 is steadiest.
    pub response: u8,
    /// Also play the notes on a built-in instrument.
    pub sound: Option<Instrument>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScaleKind {
    #[default]
    All,
    Major,
    Minor,
}

impl Default for Settings {
    fn default() -> Self {
        Self { microphone: None, output: None, key: 0, scale: ScaleKind::All, response: 50, sound: None }
    }
}

impl Settings {
    fn notes(&self) -> NoteSettings {
        NoteSettings {
            scale: match self.scale {
                ScaleKind::All => Scale::CHROMATIC,
                ScaleKind::Major => Scale::major(self.key),
                ScaleKind::Minor => Scale::natural_minor(self.key),
            },
            // 20 ms to 100 ms, passing the tuned default (45 ms) in the middle.
            stability_ms: 20.0 * 5f64.powf(self.response.min(100) as f64 / 100.0),
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Event {
    /// What is connected, sent whenever it changes.
    Status(Status),
    /// Raw pitch for drawing the voice, in small batches. Times are seconds of audio heard.
    Voice { frames: Vec<VoiceFrame> },
    NoteOn { time: f64, note: u8, velocity: u8 },
    NoteOff { time: f64, note: u8 },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub microphone: Option<String>,
    pub microphone_problem: Option<String>,
    /// Delay before the sound reaches the app, when the driver reports a believable one.
    pub microphone_delay_ms: Option<f64>,
    pub output: Option<String>,
    pub output_problem: Option<String>,
    /// Whether the built-in instrument is playing.
    pub sound: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct VoiceFrame {
    pub time: f64,
    /// Fractional MIDI note number.
    pub pitch: Option<f64>,
    pub level: f64,
}

pub struct Engine {
    commands: Sender<worker::Command>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// Starts listening. `on_event` runs on the worker thread, so it must return quickly.
    pub fn start(settings: Settings, on_event: impl FnMut(Event) + Send + 'static) -> Self {
        let (commands, inbox) = mpsc::channel();
        let errors = commands.clone();
        let thread = std::thread::Builder::new()
            .name("vox2midi".into())
            .spawn(move || worker::run(settings, inbox, errors, Box::new(on_event)))
            .expect("could not start the listening thread");
        Self { commands, thread: Some(thread) }
    }

    pub fn apply(&self, settings: Settings) {
        self.send(worker::Command::Apply(settings));
    }

    fn send(&self, command: worker::Command) {
        let _ = self.commands.send(command);
        if let Some(thread) = &self.thread {
            thread.thread().unpark();
        }
    }
}

impl Drop for Engine {
    /// Ends the held note before the port closes.
    fn drop(&mut self) {
        self.send(worker::Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The operating system, with the build number that decides what Windows can do.
pub fn system() -> String {
    #[cfg(windows)]
    return format!("Windows build {}", windows_version::OsVersion::current().build);
    #[cfg(not(windows))]
    std::env::consts::OS.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_passes_the_tuned_default_in_the_middle() {
        let at = |response| Settings { response, ..Default::default() }.notes().stability_ms.round();
        assert_eq!((at(0), at(50), at(100)), (20.0, 45.0, 100.0));
    }

    #[test]
    fn settings_accept_missing_fields() {
        let settings: Settings = serde_json::from_str(r#"{"scale":"minor","key":9}"#).unwrap();
        assert_eq!(settings.notes().scale, Scale::natural_minor(9));
        assert_eq!(settings.response, 50);
    }
}
