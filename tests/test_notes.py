from vox2midi.notes import NoteTracker

HOP = 0.003


def play(pitches, **settings):
    """Feed one MIDI pitch (or None for silence) per 3 ms frame; return (ms, change, note)."""
    tracker, out = NoteTracker(HOP, **settings), []
    for i, pitch in enumerate(pitches):
        hz = None if pitch is None else 440 * 2 ** ((pitch - 69) / 12)
        change = tracker.update(hz, 0.0 if pitch is None else 0.05)
        if change:
            out.append((round((i + 1) * HOP * 1000), change, tracker.active))
    return out


def test_note_starts_and_ends_quickly():
    assert play([60] * 50 + [None] * 20) == [(18, "on", 60), (168, "off", None)]


def test_leap_changes_faster_than_step():
    leap = play([60] * 50 + [67] * 50)[1]
    step = play([60] * 50 + [61] * 50)[1]
    assert (leap[2], step[2]) == (67, 61)
    assert leap[0] - 150 == 36 and step[0] - 150 == 96


def test_wobble_and_short_dropout_do_not_retrigger():
    wobble = [60, 60.4, 60.8, 60.8, 60.4, 60, 59.4, 59.2, 59.4] * 10
    assert play([60] * 20 + wobble + [60] * 20) == [(18, "on", 60)]
    tracker = NoteTracker(HOP)
    changes = [tracker.update(261.6, 0.05) for _ in range(10)]
    changes += [tracker.update(None, 0.05) for _ in range(10)]  # loud but pitchless, 30 ms
    changes += [tracker.update(261.6, 0.05) for _ in range(10)]
    assert [c for c in changes if c] == ["on"]


def test_off_scale_pitch_does_not_flip_between_scale_notes():
    pitches = [62] * 20 + [61.1, 60.9] * 100
    assert [e[2] for e in play(pitches, scale="Major", key="C")] == [62]


def test_stability_scales_the_wait():
    assert play([60] * 50, stability_ms=90)[0][0] == 36
