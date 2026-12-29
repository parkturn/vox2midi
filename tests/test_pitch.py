import numpy as np
import pytest

from vox2midi.pitch import estimate_pitch, midi_name, nearest_allowed_note


def hum(note, sample_rate=48000, partials=(1, 0.5, 0.25)):
    n = round(sample_rate * 4096 / 48000)
    t = np.arange(n) / sample_rate
    f = 440 * 2 ** ((note - 69) / 12)
    return 0.05 * sum(a * np.sin(2 * np.pi * f * (i + 1) * t) for i, a in enumerate(partials))


@pytest.mark.parametrize("sample_rate", [16000, 44100, 48000])
@pytest.mark.parametrize("partials", [(1,), (1, 0.5, 0.25), (0.5, 1, 0.4)])
def test_detects_every_note_in_vocal_range(sample_rate, partials):
    for note in range(40, 80):
        freq, _, _ = estimate_pitch(hum(note, sample_rate, partials), sample_rate)
        assert freq is not None, midi_name(note)
        assert nearest_allowed_note(freq) == note


def test_silence_has_no_pitch():
    assert estimate_pitch(np.zeros(4096), 48000)[0] is None


def test_scale_correction():
    c_sharp = 440 * 2 ** ((61.2 - 69) / 12)
    assert nearest_allowed_note(c_sharp, "Chromatic") == 61
    assert nearest_allowed_note(c_sharp, "Major", "C") == 62
