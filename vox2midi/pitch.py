"""Simple monophonic autocorrelation pitch detector and note correction."""
from __future__ import annotations

import numpy as np

NOTE_NAMES = ("C", "C#", "D", "D#", "E", "F",
              "F#", "G", "G#", "A", "A#", "B")

SCALES = {
    "Chromatic": set(range(12)),
    "Major": {0, 2, 4, 5, 7, 9, 11},
    "Natural minor": {0, 2, 3, 5, 7, 8, 10},
}


def midi_name(note: int) -> str:
    octave = (int(note) // 12) - 1
    return f"{NOTE_NAMES[int(note) % 12]}{octave}"


def nearest_allowed_note(frequency: float, scale="Chromatic", key="C") -> int:
    midi_float = 69.0 + 12.0 * np.log2(max(frequency, 1e-6) / 440.0)
    allowed = SCALES.get(scale, SCALES["Chromatic"])
    key_pc = NOTE_NAMES.index(key) if key in NOTE_NAMES else 0
    candidates = range(max(0, int(midi_float) - 2), min(127, int(midi_float) + 3) + 1)
    return min(
        (n for n in candidates if ((n - key_pc) % 12) in allowed),
        key=lambda n: abs(n - midi_float),
    )


def estimate_pitch(samples: np.ndarray, sample_rate: int,
                   min_hz=65.0, max_hz=1000.0,
                   min_rms=0.008, min_confidence=0.60):
    """Return (frequency, confidence, rms), or (None, confidence, rms)."""
    x = np.asarray(samples, dtype=np.float32)
    if x.size < 512:
        return None, 0.0, 0.0

    x = x - float(np.mean(x))
    rms = float(np.sqrt(np.mean(x * x) + 1e-12))
    if rms < min_rms:
        return None, 0.0, rms

    # Hann window suppresses frame-edge artifacts.
    x = x * np.hanning(len(x)).astype(np.float32)
    corr = np.correlate(x, x, mode="full")[len(x) - 1:]
    if corr[0] <= 1e-12:
        return None, 0.0, rms
    corr /= corr[0]

    min_lag = max(1, int(sample_rate / max_hz))
    max_lag = min(len(corr) - 2, int(sample_rate / min_hz))
    if max_lag <= min_lag:
        return None, 0.0, rms

    # Find the first strong local maximum after the zero-lag region.
    region = corr[min_lag:max_lag + 1]
    local = np.where((region[1:-1] > region[:-2]) &
                     (region[1:-1] >= region[2:]))[0] + 1
    if local.size:
        candidates = local + min_lag
        # Favor the earliest plausible peak to reduce octave errors.
        strong = candidates[corr[candidates] >= min_confidence]
        lag = int(strong[0] if strong.size else candidates[np.argmax(corr[candidates])])
    else:
        lag = int(np.argmax(region) + min_lag)

    confidence = float(corr[lag])
    if confidence < min_confidence:
        return None, confidence, rms

    # Parabolic interpolation around the correlation peak.
    if 1 <= lag < len(corr) - 1:
        a, b, c = corr[lag - 1], corr[lag], corr[lag + 1]
        denom = a - 2 * b + c
        shift = 0.5 * (a - c) / denom if abs(denom) > 1e-9 else 0.0
    else:
        shift = 0.0

    refined_lag = lag + float(np.clip(shift, -0.5, 0.5))
    frequency = sample_rate / refined_lag
    if not min_hz <= frequency <= max_hz:
        return None, confidence, rms
    return float(frequency), confidence, rms
