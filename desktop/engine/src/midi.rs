//! Finds or creates the MIDI port that notes are sent to.

#[cfg(windows)]
use crate::windows_port;
use midir::{MidiInput, MidiOutput, MidiOutputConnection};

const NAME: &str = "Vox2MIDI";

/// How notes reach other apps when no port is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OwnPort {
    /// The app creates a port called Vox2MIDI.
    Yes,
    /// The same, but it relies on a Microsoft preview, which people must be told about.
    Preview,
    /// Someone has to create a port first, for example in loopMIDI.
    No,
}

pub fn own_port() -> OwnPort {
    #[cfg(windows)]
    return if windows_port::supported() { OwnPort::Preview } else { OwnPort::No };
    #[cfg(unix)]
    OwnPort::Yes
}

pub fn outputs() -> Vec<String> {
    let Ok(midi) = MidiOutput::new(NAME) else { return Vec::new() };
    let own = own_port() != OwnPort::No;
    // The app's own port shows up in the list too.
    midi.ports().iter().filter_map(|p| midi.port_name(p).ok()).filter(|name| !(own && name.starts_with(NAME))).collect()
}

/// What other apps can listen to, for finding out why one doesn't show Vox2MIDI.
pub fn inputs() -> Vec<String> {
    let Ok(midi) = MidiInput::new(NAME) else { return Vec::new() };
    midi.ports().iter().filter_map(|p| midi.port_name(p).ok()).collect()
}

pub(crate) struct Output {
    connection: MidiOutputConnection,
    pub name: String,
}

impl Output {
    pub fn open(name: Option<&str>) -> Result<Self, String> {
        match name {
            Some(name) => Self::find(name, |port| port == name)?.ok_or(format!("{name} isn't connected.")),
            None => Self::open_own(),
        }
    }

    #[cfg(unix)]
    fn open_own() -> Result<Self, String> {
        use midir::os::unix::VirtualOutput;
        let connection =
            client()?.create_virtual(NAME).map_err(|e| format!("The MIDI port could not be created. {e}"))?;
        Ok(Self { connection, name: NAME.into() })
    }

    #[cfg(windows)]
    fn open_own() -> Result<Self, String> {
        use std::sync::Mutex;
        use std::time::{Duration, Instant};
        /// The last failure. Asking Windows again can take a moment, so don't do it every second.
        static FAILED: Mutex<Option<(Instant, String)>> = Mutex::new(None);
        const AGAIN: Duration = Duration::from_secs(15);

        let app_end = || Self::find(NAME, |port| port.contains(windows_port::APP_END));
        if let Some(output) = app_end()? {
            return Ok(output);
        }
        // A port that someone already set up keeps working as it did.
        let made_by_hand = |port: &str| ["vox2midi", "loopmidi"].iter().any(|n| port.to_lowercase().contains(n));
        if let Some(output) = Self::find(NAME, made_by_hand)? {
            return Ok(output);
        }
        let mut failed = FAILED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, problem)) = &*failed {
            if at.elapsed() < AGAIN {
                return Err(problem.clone());
            }
        }
        let problem = match windows_port::create() {
            Ok(()) => {
                // Windows lists the new port a moment later.
                let started = Instant::now();
                while started.elapsed() < Duration::from_secs(5) {
                    if let Some(output) = app_end()? {
                        return Ok(output);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                "Windows made the MIDI port but doesn't list it. Restarting the computer may help.".into()
            }
            Err(problem) => format!("{problem} You can make one named Vox2MIDI in loopMIDI instead."),
        };
        *failed = Some((Instant::now(), problem.clone()));
        Err(problem)
    }

    fn find(shown_as: &str, wanted: impl Fn(&str) -> bool) -> Result<Option<Self>, String> {
        let midi = client()?;
        let port = midi.ports().into_iter().find(|port| midi.port_name(port).is_ok_and(|name| wanted(&name)));
        let Some(port) = port else { return Ok(None) };
        let connection = midi.connect(&port, NAME).map_err(|e| format!("{shown_as} could not be opened. {e}"))?;
        Ok(Some(Self { connection, name: shown_as.into() }))
    }

    pub fn send(&mut self, message: [u8; 3]) -> Result<(), String> {
        self.connection.send(&message).map_err(|e| format!("{} stopped responding. {e}", self.name))
    }
}

fn client() -> Result<MidiOutput, String> {
    MidiOutput::new(NAME).map_err(|e| format!("MIDI isn't available. {e}"))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// Plays through the app's own port into an ordinary MIDI input, as Live would.
    /// Needs Windows 11 25H2 with the API next to the test; CI sets the variable where it has both.
    #[test]
    fn notes_come_out_of_the_apps_own_port() {
        if std::env::var_os("VOX2MIDI_REQUIRE_OWN_PORT").is_none() {
            return;
        }
        println!("build {}", windows_version::OsVersion::current().build);
        assert_eq!(own_port(), OwnPort::Preview);
        let mut output = Output::open(None).unwrap();

        let input = midir::MidiInput::new("test").unwrap();
        let names: Vec<_> = input.ports().iter().map(|p| input.port_name(p).unwrap()).collect();
        println!("inputs {names:?}, outputs left to choose {:?}", outputs());
        let port = input.ports().into_iter().find(|p| {
            let name = input.port_name(p).unwrap();
            name.starts_with(NAME) && !name.contains(windows_port::APP_END)
        });
        let (sender, heard) = mpsc::channel();
        let port = port.expect("the end for Live is listed");
        let _connection = input.connect(&port, "test", move |_, m, _| drop(sender.send(m.to_vec())), ()).unwrap();
        for message in [[0x90, 60, 100], [0x80, 60, 0]] {
            let sent = std::time::Instant::now();
            output.send(message).unwrap();
            assert_eq!(heard.recv_timeout(Duration::from_secs(2)).unwrap(), message);
            println!("arrived after {:?}", sent.elapsed());
        }
    }
}
