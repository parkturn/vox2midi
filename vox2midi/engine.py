"""Worker thread: pitch analysis, note-state logic, and MIDI output."""
from __future__ import annotations

import threading
import time
from collections import deque

import numpy as np

from .audio import AudioInput
from .midi import MidiRouter
from .notes import DEFAULT_STABILITY_MS, NoteTracker
from .pitch import PitchTracker, nearest_allowed_note, midi_name


class Engine:
    def __init__(self):
        self.audio = None
        self.midi = MidiRouter()
        self.thread = None
        self.stop_event = threading.Event()
        self.running = False
        self.state_lock = threading.Lock()
        self.current_name = "—"
        self.current_hz = 0.0
        self.level = 0.0
        self.confidence = 0.0
        self.events_view = deque(maxlen=12)
        self.error = None

        self.min_hz = 65.0
        self.max_hz = 1000.0
        self.sensitivity = 0.006
        self.stability_ms = DEFAULT_STABILITY_MS
        self.scale = "Chromatic"
        self.key = "C"
        self.active_note = None
        self.stall_timeout_s = 1.0

    def start(self, input_device, sample_rate=None, fast=True):
        if self.running:
            return
        self.error = None
        self.audio = AudioInput(input_device, sample_rate, fast)
        self.audio.start()
        self.midi.begin_take()
        self.stop_event.clear()
        self.running = True
        self.thread = threading.Thread(target=self._run, daemon=True)
        self.thread.start()

    def _run(self):
        try:
            pitch = PitchTracker(self.audio.samplerate, self.min_hz, self.max_hz)
            notes = NoteTracker(pitch.hop_seconds, self.stability_ms, self.scale, self.key,
                                self.sensitivity)
            last_block_at = None
            while not self.stop_event.is_set():
                block = self.audio.read_block(timeout=0.02)
                if block is None:
                    if last_block_at is not None and time.perf_counter() - last_block_at > self.stall_timeout_s:
                        # Ending the run releases the held note instead of leaving it droning.
                        raise RuntimeError("The microphone stopped sending audio. Press Stop, check it, then start again.")
                    continue
                last_block_at = time.perf_counter()
                for freq, confidence, rms in pitch.feed(block):
                    self._handle_frame(notes, freq, confidence, rms)
        except Exception as exc:
            self.error = str(exc)
        finally:
            try:
                if self.active_note is not None:
                    self.midi.note_off(self.active_note)
            except Exception:
                pass
            self.active_note = None
            self.running = False

    def _handle_frame(self, notes, freq, confidence, rms):
        self.level = rms
        self.confidence = confidence
        self.current_hz = freq or 0.0
        if freq is not None:
            self.current_name = midi_name(nearest_allowed_note(freq, self.scale, self.key))

        change = notes.update(freq, rms)
        if change == "on":
            # Approximate MIDI velocity from input level.
            velocity = int(np.clip(45 + rms * 1700, 45, 120))
            self.midi.note_on(notes.active, velocity)
            self.active_note = notes.active
            self.events_view.appendleft(("ON", midi_name(notes.active)))
        elif change == "off":
            self.midi.note_off(self.active_note)
            self.events_view.appendleft(("OFF", midi_name(self.active_note)))
            self.active_note = None

    def stop(self):
        self.stop_event.set()
        if self.thread is not None:
            self.thread.join(timeout=1.5)
            self.thread = None
        if self.audio is not None:
            self.audio.stop()
            self.audio = None
        self.midi.all_notes_off()
        self.running = False

    def shutdown(self):
        self.stop()
        self.midi.close()
