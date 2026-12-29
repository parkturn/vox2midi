# Vox2MIDI v0.1

A cross-platform desktop prototype that listens to a microphone, estimates a monophonic vocal pitch, corrects it to the nearest semitone, and sends MIDI Note On/Off messages to a virtual or hardware MIDI output.

This is an MVP foundation, not a production-ready polyphonic transcription system.

## Features

- Cross-platform Python desktop UI (macOS and Windows; Linux may also work).
- Microphone selection and live input level.
- Low-latency monophonic pitch tracking, updated every 3 ms.
- Nearest-semitone pitch correction.
- Optional scale-constrained correction (chromatic, major, natural minor).
- MIDI output selection using Mido / python-rtmidi.
- Immediate MIDI monitoring while humming or singing.
- Note-event history and MIDI file export.
- Adjustable pitch range and note stability.
- Exported files are quantized to 1/16 notes at 120 BPM (not yet adjustable in the UI).

## Important limitation

This prototype is monophonic: it follows one dominant pitch at a time. It does not yet separate simultaneous vocal parts or robustly classify beatboxing into kick/snare/hi-hat. The architecture is intentionally structured so those can be added as separate analyzers.

## Requirements

- Python 3.10 to 3.12 recommended. `python-rtmidi` has no prebuilt package for newer versions, so there pip compiles it and needs a C++ compiler (macOS: `xcode-select --install`; Windows: Visual Studio Build Tools).
- A microphone
- A MIDI output:
  - macOS: enable IAC Driver in Audio MIDI Setup.
  - Windows: install a virtual MIDI loopback driver such as loopMIDI.
- Ableton Live (or another DAW) configured to receive MIDI from the virtual port.

## Install

Create and activate a virtual environment:

### macOS
```bash
python3 -m venv .venv
source .venv/bin/activate
python -m pip install --upgrade pip
pip install -e .
vox2midi
```

### Windows PowerShell
```powershell
py -3 -m venv .venv
.venv\Scripts\Activate.ps1
python -m pip install --upgrade pip
pip install -e .
vox2midi
```

### Linux
Install the system libraries first: `sudo apt install libportaudio2 libasound2-dev`.

If `python-rtmidi` fails to install, use Python 3.12 or install a compiler (see Requirements).

### Tests
```bash
pip install -e ".[dev]"
pytest
```

## Ableton setup

### macOS
1. Open **Audio MIDI Setup**.
2. Choose **Window → Show MIDI Studio**.
3. Double-click **IAC Driver** and enable **Device is online**.
4. Create or rename a port to `Vox2MIDI`.
5. In Ableton, open **Settings/Preferences → Link, Tempo & MIDI**.
6. Under MIDI Ports, enable **Track** for the `Vox2MIDI` input.
7. Create a MIDI track, choose `Vox2MIDI` as its input, load an instrument, and arm the track.
8. Set Ableton's **MIDI From** to the Vox2MIDI port and monitor as desired.

### Windows
1. Install and open loopMIDI.
2. Create a port named `Vox2MIDI`.
3. Enable the corresponding MIDI input in Ableton's Link, Tempo & MIDI preferences.
4. Create and arm a MIDI track with an instrument.

For quantized recording, enable Ableton's **Record Quantization** (for example, 1/16) before recording. Vox2MIDI's export function also supports offline grid quantization.

## Usage

1. Launch `vox2midi`.
2. Select your microphone and MIDI output.
3. Choose a pitch range suitable for your voice.
4. Select a correction mode:
   - Chromatic: nearest semitone.
   - Major / Natural minor: nearest note in the selected key.
5. Press **Start** and hum or sing one note at a time.
6. Press **Stop** to close any active MIDI note.
7. Use **Export MIDI** to save a `.mid` file. Notes are snapped to a 1/16 grid at 120 BPM.

## Design notes

- Audio callback does minimal work: it copies mono audio blocks into a thread-safe queue.
- Pitch estimation and MIDI event generation happen on a worker thread.
- The UI polls worker state on a Qt timer.
- Each pitch is judged on 1.5 of its own periods (at least 10 ms), so low notes take longer to recognize than high ones.
- The first note after silence and large leaps are confirmed quickly. A change to a neighboring note waits longer, because it is usually a wobble or slide. The stability setting scales all of these waits.
- The microphone is opened with the driver's low-latency setting, falling back to the slower one if the driver refuses. On Windows only WASAPI and ASIO devices are listed when available.
- Note Off is sent on silence, stop, device changes, and shutdown.

## Troubleshooting

- **No microphone devices, or input level stays at 0%:** check OS microphone permissions and restart the app. On macOS the permission belongs to the app you launched from, such as Terminal.
- **No MIDI outputs:** enable IAC Driver (macOS) or create a loopMIDI port (Windows).
- **No sound in Ableton:** MIDI does not make sound by itself; load an instrument on an armed MIDI track.
- **Notes flicker:** increase stability (ms) and use a quieter environment.
- **Wrong octave:** adjust the minimum/maximum frequency range.
- **Latency feels high:** check the microphone delay shown under the detected note. Set **Microphone speed** to Fast, use a wired interface rather than Bluetooth, and lower the stability setting.
- **Audio crackles or notes drop out:** set **Microphone speed** to Safe.

## Roadmap

1. Pitch bend into notes, so slides sound at once without extra notes.
2. Dedicated low-frequency bass tracker.
3. Drum transient classifier and MIDI drum-map output.
4. Native low-latency audio engine (JUCE/C++) if Python becomes the bottleneck.
5. Optional AI assistant for asynchronous musical edits; never put an LLM in the live note path.
