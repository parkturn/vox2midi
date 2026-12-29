"""MIDI output, event recording, and Standard MIDI File export."""
from __future__ import annotations

import time
import mido


class MidiRouter:
    def __init__(self):
        self.port = None
        self.port_name = None
        self.active_note = None
        self.events = []
        self.started_at = None

    @staticmethod
    def outputs():
        try:
            return mido.get_output_names()
        except Exception:
            return []

    def open(self, name):
        self.all_notes_off()
        self.close()
        self.port = mido.open_output(name)
        self.port_name = name

    def close(self):
        self.all_notes_off()
        if self.port is not None:
            self.port.close()
        self.port = None
        self.port_name = None

    def begin_take(self):
        self.events = []
        self.started_at = time.perf_counter()

    def _time(self):
        if self.started_at is None:
            self.begin_take()
        return time.perf_counter() - self.started_at

    def note_on(self, note, velocity=90, channel=0):
        note = int(max(0, min(127, note)))
        velocity = int(max(1, min(127, velocity)))
        if self.active_note == note:
            return
        if self.active_note is not None:
            self.note_off(self.active_note, channel)
        if self.port is not None:
            self.port.send(mido.Message("note_on", note=note, velocity=velocity, channel=channel))
        self.active_note = note
        self.events.append((self._time(), "on", note, velocity, channel))

    def note_off(self, note=None, channel=0):
        if note is None:
            note = self.active_note
        if note is None:
            return
        note = int(note)
        if self.port is not None:
            self.port.send(mido.Message("note_off", note=note, velocity=0, channel=channel))
        self.events.append((self._time(), "off", note, 0, channel))
        if self.active_note == note:
            self.active_note = None

    def all_notes_off(self):
        if self.active_note is not None:
            self.note_off(self.active_note)
        if self.port is not None:
            for channel in range(16):
                self.port.send(mido.Message("control_change", channel=channel, control=123, value=0))

    def export(self, path, quantize_beats=0.0, bpm=120.0):
        """Export recorded events; optional quantization grid in beats (e.g. 0.25=16th)."""
        if not self.events:
            raise ValueError("There are no MIDI events to export yet.")
        ticks_per_beat = 480
        seconds_per_beat = 60.0 / max(1.0, float(bpm))
        absolute = []
        for seconds, kind, note, velocity, channel in self.events:
            beats = seconds / seconds_per_beat
            if quantize_beats and quantize_beats > 0:
                beats = round(beats / quantize_beats) * quantize_beats
            ticks = max(0, round(beats * ticks_per_beat))
            msg = mido.Message("note_on" if kind == "on" else "note_off",
                               note=note, velocity=velocity, channel=channel, time=0)
            absolute.append((ticks, msg))
        absolute.sort(key=lambda item: (item[0], 0 if item[1].type == "note_off" else 1))
        track = mido.MidiTrack()
        midi_file = mido.MidiFile(ticks_per_beat=ticks_per_beat)
        midi_file.tracks.append(track)
        track.append(mido.MetaMessage("set_tempo", tempo=mido.bpm2tempo(float(bpm)), time=0))
        previous = 0
        for tick, msg in absolute:
            msg.time = max(0, tick - previous)
            track.append(msg)
            previous = tick
        midi_file.save(path)
