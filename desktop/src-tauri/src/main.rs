//! The window around the engine. Audio, notes and MIDI all live in `vox2midi-engine`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::ipc::Channel;
use tauri::{Manager, RunEvent, State};
use vox2midi_engine::{Engine, Event, Microphone, OwnPort, Settings};

#[derive(Default)]
struct Running(Mutex<Option<Engine>>);

impl Running {
    fn lock(&self) -> MutexGuard<'_, Option<Engine>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Devices {
    microphones: Vec<Microphone>,
    outputs: Vec<String>,
    own_port: OwnPort,
}

/// Starts listening, or starts over when the page reloads.
#[tauri::command(async)]
fn start(running: State<Running>, settings: Settings, on_event: Channel<Event>) {
    let mut engine = running.lock();
    // The old engine must let go of the microphone and MIDI port first.
    drop(engine.take());
    *engine = Some(Engine::start(settings, move |event| drop(on_event.send(event))));
}

#[tauri::command(async)]
fn apply(running: State<Running>, settings: Settings) {
    if let Some(engine) = running.lock().as_ref() {
        engine.apply(settings);
    }
}

#[tauri::command(async)]
fn devices() -> Devices {
    Devices {
        microphones: vox2midi_engine::microphones(),
        outputs: vox2midi_engine::outputs(),
        own_port: vox2midi_engine::own_port(),
    }
}

fn main() {
    tauri::Builder::default()
        .manage(Running::default())
        .invoke_handler(tauri::generate_handler![start, apply, devices])
        .build(tauri::generate_context!())
        .expect("could not open the window")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                // Ends a held note, so nothing keeps droning in Ableton.
                drop(app.state::<Running>().lock().take());
            }
        });
}
