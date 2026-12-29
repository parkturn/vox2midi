"""Low-latency monophonic pitch tracking and note correction."""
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


class PitchTracker:
    """Streaming pitch estimate, one frame about every 3 ms.

    Each candidate pitch is judged on only as much recent audio as it needs (1.5 of
    its own periods), so high notes are not held back by the window low notes require.
    """

    WINDOW_PERIODS = 1.5
    MIN_WINDOW_S = 0.010
    LEVEL_WINDOW_S = 0.010
    HOP_S = 0.003

    def __init__(self, sample_rate, min_hz=65.0, max_hz=1000.0, min_confidence=0.80):
        # Voice pitch does not need the full rate; about 16 kHz keeps each frame cheap.
        self._decimate = max(1, round(sample_rate / 16000))
        self.rate = sample_rate / self._decimate
        self.hop = max(1, round(self.HOP_S * self.rate))
        self.hop_seconds = self.hop / self.rate
        self.min_hz, self.max_hz = min_hz, max_hz
        self.min_confidence = min_confidence

        taps = 8 * self._decimate + 1 if self._decimate > 1 else 1
        t = np.arange(taps) - (taps - 1) / 2
        fir = np.sinc(0.8 * t / self._decimate) * np.hamming(taps)
        self._fir = (fir / fir.sum()).astype(np.float32)
        self._raw = np.zeros(taps - 1, dtype=np.float32)

        # One extra lag on each side so a pitch at the limit still forms a peak.
        self._lags = np.arange(max(1, int(self.rate / max_hz) - 1), int(self.rate / min_hz) + 3)
        windows = np.maximum(self._lags * self.WINDOW_PERIODS,
                             self.MIN_WINDOW_S * self.rate).astype(int)
        self._longest = int(windows.max())
        steps = np.arange(self._longest)
        self._size = self._longest + int(self._lags[-1])
        self._mask = (steps < windows[:, None]).astype(np.float32)
        self._lagged = self._size - 1 - steps - self._lags[:, None]
        self._level_size = max(1, round(self.LEVEL_WINDOW_S * self.rate))
        self._audio = np.zeros(self._size, dtype=np.float32)
        self._pending = np.zeros(0, dtype=np.float32)

    def feed(self, block):
        """Add samples of any length; return a list of (frequency or None, confidence, rms)."""
        raw = np.concatenate([self._raw, np.asarray(block, dtype=np.float32)])
        # Outputs sit at multiples of the decimation step, whatever the block size.
        count = max(0, len(raw) - len(self._fir) + 1)
        used = -(-count // self._decimate) * self._decimate
        if count:
            filtered = np.convolve(raw, self._fir, mode="valid")[::self._decimate]
            self._pending = np.concatenate([self._pending, filtered])
        self._raw = raw[used:]

        frames = []
        while len(self._pending) >= self.hop:
            self._audio = np.concatenate([self._audio[self.hop:], self._pending[:self.hop]])
            self._pending = self._pending[self.hop:]
            frames.append(self._analyze())
        return frames

    def _analyze(self):
        recent = self._audio[-self._level_size:]
        rms = float(np.sqrt(np.mean(recent * recent)))
        now = self._audio[::-1][:self._longest]
        past = self._audio[self._lagged] * self._mask
        # Normalized difference: 1.0 means the last window repeats exactly at this lag.
        energy = self._mask @ (now * now) + np.einsum("ij,ij->i", past, past)
        match = 2 * (past @ now) / (energy + 1e-9)

        middle = match[1:-1]
        peaks = np.where((middle >= match[:-2]) & (middle > match[2:]), middle, 0)
        best = float(peaks.max())
        if best < self.min_confidence:
            return None, max(0.0, best), rms
        # The earliest near-best peak is the pitch; later ones are octaves below it.
        i = int(np.argmax(peaks >= max(0.93 * best, self.min_confidence))) + 1
        a, b, c = match[i - 1:i + 2]
        curve = a - 2 * b + c
        shift = float(np.clip(0.5 * (a - c) / curve, -0.5, 0.5)) if abs(curve) > 1e-9 else 0.0
        frequency = float(self.rate / (self._lags[i] + shift))
        if not self.min_hz <= frequency <= self.max_hz:
            return None, float(b), rms
        return frequency, float(b), rms
