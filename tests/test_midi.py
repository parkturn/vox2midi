import mido

from vox2midi.midi import MidiRouter


def exported(tmp_path, events, **kwargs):
    router = MidiRouter()
    router.begin_take()
    router.events = events
    path = tmp_path / "take.mid"
    router.export(str(path), **{"quantize_beats": 0.25, "bpm": 120, **kwargs})
    tick, out = 0, []
    for msg in mido.MidiFile(str(path)).tracks[0]:
        tick += msg.time
        if msg.type in ("note_on", "note_off"):
            out.append((tick, msg.type, msg.note))
    return out


def test_short_note_does_not_hang(tmp_path):
    events = [(0.0, "on", 60, 90, 0), (0.05, "off", 60, 0, 0)]
    assert exported(tmp_path, events) == [(0, "note_on", 60), (120, "note_off", 60)]


def test_slide_on_same_grid_step_keeps_longer_note(tmp_path):
    events = [(0.0, "on", 60, 90, 0), (0.05, "off", 60, 0, 0),
              (0.05, "on", 62, 90, 0), (0.5, "off", 62, 0, 0)]
    assert exported(tmp_path, events) == [(0, "note_on", 62), (480, "note_off", 62)]


def test_legato_notes_do_not_overlap(tmp_path):
    events = [(0.0, "on", 60, 90, 0), (0.5, "off", 60, 0, 0),
              (0.5, "on", 62, 90, 0), (1.0, "off", 62, 0, 0)]
    assert exported(tmp_path, events) == [
        (0, "note_on", 60), (480, "note_off", 60), (480, "note_on", 62), (960, "note_off", 62)]


def test_held_note_is_closed(tmp_path):
    out = exported(tmp_path, [(0.0, "on", 60, 90, 0)])
    assert [kind for _, kind, _ in out] == ["note_on", "note_off"]


def test_unquantized_timing(tmp_path):
    events = [(0.1, "on", 60, 90, 0), (0.3, "off", 60, 0, 0)]
    assert exported(tmp_path, events, quantize_beats=0) == [(96, "note_on", 60), (288, "note_off", 60)]
