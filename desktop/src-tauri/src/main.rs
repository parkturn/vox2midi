//! The window around the engine. Audio, notes and MIDI all live in `vox2midi-engine`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::ipc::Channel;
use tauri::{LogicalSize, Manager, PhysicalPosition, RunEvent, State, WebviewWindow};
use vox2midi_engine::{Engine, Event, Microphone, OwnPort, Settings};

const STRIP_WIDTH: f64 = 900.0;
const STRIP_HEIGHT: f64 = 100.0;
// The full window's smallest size, as in tauri.conf.json.
const MIN_WIDTH: f64 = 880.0;
const MIN_HEIGHT: f64 = 560.0;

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

/// One line that says what this computer lists, for when Live doesn't show the port.
#[tauri::command(async)]
fn details(app: tauri::AppHandle) -> String {
    let inputs = vox2midi_engine::inputs();
    let inputs = if inputs.is_empty() { "none".into() } else { inputs.join(", ") };
    let version = &app.package_info().version;
    format!("Vox2MIDI {version} on {}. MIDI inputs this computer offers: {inputs}.", vox2midi_engine::system())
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Page {
    MicrophoneSettings,
    LoopMidi,
}

#[tauri::command(async)]
fn open_page(page: Page) -> Result<(), String> {
    let address = match page {
        Page::MicrophoneSettings if cfg!(windows) => "ms-settings:privacy-microphone",
        Page::MicrophoneSettings => "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
        Page::LoopMidi => "https://www.tobias-erichsen.de/software/loopmidi.html",
    };
    open::that_detached(address).map_err(|e| e.to_string())
}

/// Where the full window was before it shrank.
#[derive(Default)]
struct Full(Mutex<Option<Frame>>);

struct Frame {
    size: LogicalSize<f64>,
    position: PhysicalPosition<i32>,
    maximized: bool,
}

/// Turns the window into a small strip that floats over Ableton Live, and back.
#[tauri::command]
fn strip(window: WebviewWindow, full: State<Full>, on: bool) -> tauri::Result<()> {
    let mut full = full.0.lock().unwrap_or_else(PoisonError::into_inner);
    let scale = window.scale_factor()?;
    if on && full.is_none() {
        let maximized = window.is_maximized()?;
        if maximized {
            window.unmaximize()?;
        }
        *full = Some(Frame { size: window.inner_size()?.to_logical(scale), position: window.outer_position()?, maximized });
        window.set_min_size(Some(LogicalSize::new(560.0, STRIP_HEIGHT)))?;
        window.set_decorations(false)?;
        window.set_always_on_top(true)?;
        window.set_size(LogicalSize::new(STRIP_WIDTH, STRIP_HEIGHT))?;
        if let Some(monitor) = window.current_monitor()? {
            let area = monitor.work_area();
            let size = LogicalSize::new(STRIP_WIDTH, STRIP_HEIGHT + 24.0).to_physical::<i32>(monitor.scale_factor());
            window.set_position(PhysicalPosition::new(
                area.position.x + (area.size.width as i32 - size.width) / 2,
                area.position.y + area.size.height as i32 - size.height,
            ))?;
        }
    } else if let Some(Frame { size, position, maximized }) = full.take_if(|_| !on) {
        window.set_always_on_top(false)?;
        window.set_decorations(true)?;
        window.set_min_size(Some(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT)))?;
        window.set_size(size)?;
        window.set_position(position)?;
        if maximized {
            window.maximize()?;
        }
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .manage(Running::default())
        .manage(Full::default())
        .invoke_handler(tauri::generate_handler![start, apply, devices, details, open_page, strip])
        .build(tauri::generate_context!())
        .expect("could not open the window")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                // Ends a held note, so nothing keeps droning in Ableton.
                drop(app.state::<Running>().lock().take());
            }
        });
}
