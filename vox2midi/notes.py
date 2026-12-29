"""Turns pitch frames into note starts, changes and ends."""
from __future__ import annotations

from collections import deque

import numpy as np

from .pitch import nearest_allowed_note

# Waits at the default stability setting, tuned on recordings of real singing.
DEFAULT_STABILITY_MS = 45
START_MS = 18       # first note after silence
LEAP_MS = 36        # change of more than about a semitone
STEP_MS = 96        # neighboring note: usually a wobble or slide, so wait longer
SETTLE_MS = 36      # part of a change that must hold steady

SILENCE_MS = 18     # level dropped: the note is over
UNCLEAR_MS = 45     # still loud but no pitch: often a consonant or rasp inside a note
STEADY = 0.5        # semitones the pitch may move while a note is being confirmed
MARGIN = 0.24       # semitones closer to the new note than the held one


class NoteTracker:
    def __init__(self, hop_seconds, stability_ms=DEFAULT_STABILITY_MS,
                 scale="Chromatic", key="C", min_rms=0.006):
        self.scale, self.key, self.min_rms = scale, key, min_rms
        hop_ms = hop_seconds * 1000
        stability = stability_ms / DEFAULT_STABILITY_MS

        def frames(ms, scaled=True):
            return max(2, round(ms * (stability if scaled else 1) / hop_ms))

        self._start, self._leap = frames(START_MS), frames(LEAP_MS)
        self._step, self._settle = frames(STEP_MS), frames(SETTLE_MS)
        self._silence, self._unclear = frames(SILENCE_MS, False), frames(UNCLEAR_MS, False)
        self.active = None
        self._gap = 0
        self._pitches = deque(maxlen=max(self._start, self._settle))
        self._away = 0  # consecutive frames nearer to another note than the held one

    def update(self, frequency, rms):
        """Advance one frame. Returns "on", "off" or None; the held note is in `active`."""
        loud = rms > self.min_rms
        if frequency is None or not loud:
            self._gap += 1
            if self._gap >= 3:
                self._pitches.clear()
                self._away = 0
            if self.active is not None and self._gap >= (self._unclear if loud else self._silence):
                self.active = None
                return "off"
            return None

        self._gap = 0
        pitch = 69.0 + 12.0 * float(np.log2(frequency / 440.0))
        self._pitches.append(pitch)
        if self.active is None:
            note = self._steady_note(self._start)
            if note is None:
                return None
            self.active, self._away = note, 0
            return "on"

        distance = abs(pitch - self.active)
        nearest = nearest_allowed_note(frequency, self.scale, self.key)
        if distance - abs(pitch - nearest) < MARGIN:
            self._away = 0
            return None
        self._away += 1
        if self._away < (self._step if distance < 1.6 else self._leap):
            return None
        note = self._steady_note(self._settle)
        if note is None or note == self.active:
            return None
        self.active, self._away = note, 0
        return "on"

    def _steady_note(self, frames):
        if len(self._pitches) < frames:
            return None
        recent = list(self._pitches)[-frames:]
        if max(recent) - min(recent) > STEADY:
            return None
        frequency = 440.0 * 2 ** ((float(np.median(recent)) - 69.0) / 12.0)
        return nearest_allowed_note(frequency, self.scale, self.key)
