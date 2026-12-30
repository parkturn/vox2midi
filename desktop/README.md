# Vox2MIDI desktop (Rust and Tauri)

The next version of Vox2MIDI, built beside the Python app until it can replace it. It is a live MIDI controller: hum, and the notes play and record in Ableton Live.

The first time it opens, a short setup has you hum a note, plays what you hum on a built-in sound, and connects Live. After that it listens as soon as it opens. The line is your voice, and the dark blocks are the notes that were sent. **Shrink to strip** keeps a small version on top of Live.

## Use it with Ableton Live

1. Open Vox2MIDI and Live.
2. In Live, open **Settings → Link, Tempo & MIDI** and turn on **Track** for the **Vox2MIDI** input.
3. Arm a MIDI track that has an instrument on it, and hum.

If Vox2MIDI isn't listed in Live, close Live and open it again. If it still isn't, **Not yet** in the setup shows which MIDI ports your computer offers.

On a Mac, and on Windows 11 25H2 or newer, the app creates the Vox2MIDI port itself. On older Windows, first create a port named `Vox2MIDI` in loopMIDI.

**Preview:** on Windows, the port relies on a preview of Microsoft's Windows MIDI Services API, which the installer includes until it is part of Windows. Windows lists a second port, `Vox2MIDI App Side`, which is the end the app plays into. Leave that one off in Live.

## Run it from source

You need [Rust](https://rustup.rs) 1.88 or newer, Node 22 or newer, and [Tauri's system requirements](https://tauri.app/start/prerequisites/). On Linux also install `libasound2-dev`.

```bash
cd desktop
npm install
npm run tauri dev      # run
npm run tauri build    # make an installer (the workflow in .github shows the extra Windows step)
cargo test
```

To let a Windows development build create its own port, run `./get-windows-midi.ps1 x64 target/debug` first.

## Layout

- `core/`: pitch tracking and note decisions. No audio, MIDI or window code, so a plugin could use it too.
- `engine/`: microphone in, MIDI out. The driver's callback only copies samples. A separate thread finds notes, sends MIDI, and only then tells the window.
- `src-tauri/`: the window and the commands it can call.
- `ui/`: the interface, in React. The paper instruments and the voice are drawn on a plain canvas, and `PLAYFUL` in `scene.ts` sets how bouncy they are.

## Check the detector against the Python app

`cargo run --release -p vox2midi-core --example frames -- 44100 45 < audio.f32` prints each frame's pitch, level and note change for raw 32-bit float mono audio.

To run the app without audio hardware on Linux, start `jackd -r -d dummy` and build with `--features jack`.
