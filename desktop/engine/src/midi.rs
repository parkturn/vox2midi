//! Finds or creates the MIDI port that notes are sent to.

use midir::{MidiOutput, MidiOutputConnection};

const NAME: &str = "Vox2MIDI";

/// Whether this system lets the app create a MIDI port of its own.
pub const HAS_OWN_PORT: bool = cfg!(unix);

pub fn outputs() -> Vec<String> {
    let Ok(midi) = MidiOutput::new(NAME) else { return Vec::new() };
    midi.ports().iter().filter_map(|p| midi.port_name(p).ok()).filter(|name| !is_own(name)).collect()
}

/// The app's own port also shows up in the list on Linux and Mac.
fn is_own(name: &str) -> bool {
    HAS_OWN_PORT && name.starts_with(NAME)
}

pub(crate) struct Output {
    connection: MidiOutputConnection,
    pub name: String,
}

impl Output {
    pub fn open(name: Option<&str>) -> Result<Self, String> {
        let midi = MidiOutput::new(NAME).map_err(|e| format!("MIDI isn't available. {e}"))?;
        #[cfg(unix)]
        if name.is_none() {
            use midir::os::unix::VirtualOutput;
            let connection = midi.create_virtual(NAME).map_err(|e| format!("The MIDI port could not be created. {e}"))?;
            return Ok(Self { connection, name: NAME.into() });
        }
        let ports = midi.ports();
        let found = ports.iter().find_map(|port| {
            let port_name = midi.port_name(port).ok()?;
            let wanted = match name {
                Some(name) => port_name == name,
                None => ["vox2midi", "loopmidi"].iter().any(|n| port_name.to_lowercase().contains(n)),
            };
            wanted.then_some((port, port_name))
        });
        let Some((port, port_name)) = found else {
            return Err(match name {
                Some(name) => format!("{name} isn't connected."),
                None => "No MIDI port was found. Create one named Vox2MIDI in loopMIDI.".into(),
            });
        };
        let connection = midi.connect(port, NAME).map_err(|e| format!("{port_name} could not be opened. {e}"))?;
        Ok(Self { connection, name: port_name })
    }

    pub fn send(&mut self, message: [u8; 3]) -> Result<(), String> {
        self.connection.send(&message).map_err(|e| format!("{} stopped responding. {e}", self.name))
    }
}
