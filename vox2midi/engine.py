"""Worker thread: pitch analysis, note-state logic, and MIDI output."""
from __future__ import annotations

import threading
import time
from collections import deque

import numpy as np

from .audio import AudioInput
from .midi import MidiRouter
from .pitch import estimate_pitch, nearest_allowed_note, midi_name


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
        self.sensitivity = 0.008
        self.stability_ms = 45
        self.scale = "Chromatic"
        self.key = "C"
        self.last_candidate = None
        self.candidate_since = 0.0
        self.last_note_time = 0.0
        self.silence_since = None
        self.silence_release_ms = 90
        self.active_note = None

    def start(self, input_device, sample_rate=48000, blocksize=1024):
        if self.running:
            return
        self.error = None
        self.audio = AudioInput(input_device, sample_rate, blocksize)
        self.audio.start()
        self.midi.begin_take()
        self.stop_event.clear()
        self.running = True
        self.thread = threading.Thread(target=self._run, daemon=True)
        self.thread.start()

    def _run(self):
        try:
            # Analyze a rolling frame so each callback block has enough cycles for bass notes.
            history = np.zeros(4096, dtype=np.float32)
            while not self.stop_event.is_set():
                block = self.audio.read_block(timeout=0.02)
                if block is None:
                    continue
                n = min(len(block), len(history))
                history[:-n] = history[n:]
                history[-n:] = block[-n:]
                freq, confidence, rms = estimate_pitch(
                    history, self.audio.samplerate,
                    self.min_hz, self.max_hz, self.sensitivity
                )
                now = time.perf_counter()
                self.level = rms
                self.confidence = confidence
                self.current_hz = freq or 0.0

                if freq is None:
                    self.last_candidate = None
                    if self.active_note is not None:
                        if self.silence_since is None:
                            self.silence_since = now
                        elif (now - self.silence_since) * 1000 >= self.silence_release_ms:
                            self.midi.note_off(self.active_note)
                            self.events_view.appendleft(("OFF", midi_name(self.active_note)))
                            self.active_note = None
                    continue

                self.silence_since = None
                note = nearest_allowed_note(freq, self.scale, self.key)
                self.current_name = midi_name(note)

                if note != self.last_candidate:
                    self.last_candidate = note
                    self.candidate_since = now
                    continue

                stable_ms = (now - self.candidate_since) * 1000
                if stable_ms >= self.stability_ms and note != self.active_note:
                    # Approximate MIDI velocity from input level.
                    velocity = int(np.clip(45 + rms * 1700, 45, 120))
                    self.midi.note_on(note, velocity)
                    self.active_note = note
                    self.last_note_time = now
                    self.events_view.appendleft(("ON", midi_name(note)))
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
