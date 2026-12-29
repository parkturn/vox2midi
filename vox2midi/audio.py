"""Microphone capture with a lightweight callback and thread-safe queue."""
from __future__ import annotations

import queue
import numpy as np
import sounddevice as sd


class AudioInput:
    def __init__(self, device=None, samplerate=None, blocksize=1024):
        self.device = device
        if samplerate is None:
            # Many microphones (44.1 kHz interfaces, Bluetooth headsets) reject 48 kHz.
            samplerate = sd.query_devices(device, "input")["default_samplerate"]
        self.samplerate = int(samplerate)
        self.blocksize = int(blocksize)
        self.blocks: queue.Queue[np.ndarray] = queue.Queue(maxsize=32)
        self.stream = None
        self.last_level = 0.0
        self.dropped_blocks = 0

    @staticmethod
    def devices():
        result = []
        for index, dev in enumerate(sd.query_devices()):
            if int(dev.get("max_input_channels", 0)) > 0:
                result.append((index, dev["name"]))
        return result

    def _callback(self, indata, frames, time_info, status):
        mono = np.asarray(indata[:, 0], dtype=np.float32).copy()
        self.last_level = float(np.sqrt(np.mean(mono * mono) + 1e-12))
        try:
            self.blocks.put_nowait(mono)
        except queue.Full:
            self.dropped_blocks += 1
            try:
                self.blocks.get_nowait()
                self.blocks.put_nowait(mono)
            except queue.Empty:
                pass

    def start(self):
        self.stop()
        while not self.blocks.empty():
            try:
                self.blocks.get_nowait()
            except queue.Empty:
                break
        self.stream = sd.InputStream(
            device=self.device,
            channels=1,
            samplerate=self.samplerate,
            blocksize=self.blocksize,
            dtype="float32",
            callback=self._callback,
        )
        self.stream.start()

    def read_block(self, timeout=0.01):
        try:
            return self.blocks.get(timeout=timeout)
        except queue.Empty:
            return None

    def stop(self):
        if self.stream is not None:
            try:
                self.stream.stop()
                self.stream.close()
            finally:
                self.stream = None
