import pytest

import vox2midi.audio as audio
from vox2midi.audio import AudioInput


class FakeStream:
    latency = 0.01
    opened = []
    accepts = staticmethod(lambda latency, channels: True)

    def __init__(self, latency, channels, **_):
        self.opened.append((latency, channels))
        if not self.accepts(latency, channels):
            raise audio.sd.PortAudioError("refused")

    def start(self):
        pass


@pytest.fixture
def stream(monkeypatch):
    monkeypatch.setattr(audio.sd, "query_devices",
                        lambda *a: {"default_samplerate": 48000.0, "max_input_channels": 2})
    monkeypatch.setattr(audio.sd, "InputStream", FakeStream)
    monkeypatch.setattr(FakeStream, "opened", [])
    return FakeStream


def test_asks_for_fast_microphone(stream):
    AudioInput().start()
    assert stream.opened == [("low", 1)]


def test_safe_setting(stream):
    AudioInput(fast=False).start()
    assert stream.opened == [("high", 1)]


def test_falls_back_when_fast_or_mono_is_refused(stream, monkeypatch):
    monkeypatch.setattr(stream, "accepts", staticmethod(lambda latency, channels: (latency, channels) == ("high", 2)))
    AudioInput().start()
    assert stream.opened[-1] == ("high", 2)


def test_reports_the_error_when_nothing_opens(stream, monkeypatch):
    monkeypatch.setattr(stream, "accepts", staticmethod(lambda *_: False))
    with pytest.raises(audio.sd.PortAudioError):
        AudioInput().start()


def test_impossible_delay_is_not_reported(stream, monkeypatch):
    mic = AudioInput()
    mic.start()
    assert mic.latency_ms == 10
    monkeypatch.setattr(stream, "latency", 89478.483)
    assert mic.latency_ms is None


def listed(monkeypatch, apis, devices):
    monkeypatch.setattr(audio.sd, "query_hostapis", lambda: apis)
    monkeypatch.setattr(audio.sd, "query_devices", lambda: devices)
    return AudioInput.devices()


def test_windows_lists_fast_devices_with_default_first(monkeypatch):
    apis = [{"name": "MME", "default_input_device": 0}, {"name": "Windows WASAPI", "default_input_device": 3}]
    devices = [{"name": "Mapper", "hostapi": 0, "max_input_channels": 2},
               {"name": "Speakers", "hostapi": 1, "max_input_channels": 0},
               {"name": "Webcam", "hostapi": 1, "max_input_channels": 1},
               {"name": "Mic", "hostapi": 1, "max_input_channels": 2}]
    assert listed(monkeypatch, apis, devices) == [(3, "Mic"), (2, "Webcam")]


def test_other_systems_list_everything(monkeypatch):
    apis = [{"name": "Core Audio", "default_input_device": 1}]
    devices = [{"name": "Loopback", "hostapi": 0, "max_input_channels": 2},
               {"name": "Built-in", "hostapi": 0, "max_input_channels": 1}]
    assert listed(monkeypatch, apis, devices) == [(1, "Built-in"), (0, "Loopback")]
