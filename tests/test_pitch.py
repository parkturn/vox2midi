import numpy as np
import pytest

from vox2midi.pitch import PitchTracker, midi_name, nearest_allowed_note


def hum(note, sample_rate=48000, partials=(1, 0.5, 0.25), seconds=0.15):
    t = np.arange(round(sample_rate * seconds)) / sample_rate
    f = 440 * 2 ** ((note - 69) / 12)
    return 0.05 * sum(a * np.sin(2 * np.pi * f * (i + 1) * t) for i, a in enumerate(partials))


@pytest.mark.parametrize("sample_rate", [16000, 44100, 48000, 96000])
@pytest.mark.parametrize("partials", [(1,), (1, 0.5, 0.25), (0.5, 1, 0.4)])
def test_detects_every_note_in_vocal_range(sample_rate, partials):
    for note in range(40, 80):
        freq, _, _ = PitchTracker(sample_rate).feed(hum(note, sample_rate, partials))[-1]
        assert freq is not None, midi_name(note)
        assert nearest_allowed_note(freq) == note


def test_bass_range_reaches_low_e():
    freq, _, _ = PitchTracker(48000, 40, 400).feed(hum(28))[-1]
    assert nearest_allowed_note(freq) == 28


def test_silence_has_no_pitch():
    assert all(freq is None for freq, _, _ in PitchTracker(48000).feed(np.zeros(4096)))


@pytest.mark.parametrize("size", [1, 14, 128, 441, 4096])
def test_block_size_does_not_change_the_result(size):
    audio = hum(57)
    whole = PitchTracker(48000).feed(audio)
    tracker = PitchTracker(48000)
    parts = [f for i in range(0, len(audio), size) for f in tracker.feed(audio[i:i + size])]
    assert len(parts) == len(whole)
    np.testing.assert_allclose([f[0] or 0 for f in parts], [f[0] or 0 for f in whole], rtol=1e-3)


def test_scale_correction():
    c_sharp = 440 * 2 ** ((61.2 - 69) / 12)
    assert nearest_allowed_note(c_sharp, "Chromatic") == 61
    assert nearest_allowed_note(c_sharp, "Major", "C") == 62
