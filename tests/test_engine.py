"""Run the engine against a fake microphone and MIDI port."""
import time

import numpy as np

import vox2midi.engine as engine_module
from vox2midi.engine import Engine


class FakeMic:
    samplerate = 44100

    def __init__(self, *args):
        self.n = 0
        self.stalled = False

    def start(self):
        pass

    def stop(self):
        pass

    def read_block(self, timeout):
        time.sleep(0.005)
        if self.stalled:
            return None
        t = np.arange(self.n, self.n + 1024) / self.samplerate
        self.n += 1024
        return (0.05 * np.sin(2 * np.pi * 220 * t)).astype(np.float32)


class FakePort:
    def __init__(self):
        self.sent = []

    def send(self, msg):
        if msg.type != "control_change":
            self.sent.append((msg.type, msg.note))

    def close(self):
        pass


def wait_for(condition):
    deadline = time.time() + 3
    while not condition() and time.time() < deadline:
        time.sleep(0.01)
    assert condition()


def started(monkeypatch):
    monkeypatch.setattr(engine_module, "AudioInput", FakeMic)
    engine = Engine()
    engine.stall_timeout_s = 0.1
    engine.midi.port = FakePort()
    engine.start(None)
    wait_for(lambda: engine.midi.port.sent)
    return engine


def test_hum_sends_note_and_stop_releases_it(monkeypatch):
    engine = started(monkeypatch)
    engine.stop()
    assert engine.midi.port.sent == [("note_on", 57), ("note_off", 57)]


def test_microphone_dropout_releases_note(monkeypatch):
    engine = started(monkeypatch)
    engine.audio.stalled = True
    wait_for(lambda: not engine.running)
    assert engine.midi.port.sent == [("note_on", 57), ("note_off", 57)]
    assert "microphone" in engine.error
    engine.stop()
