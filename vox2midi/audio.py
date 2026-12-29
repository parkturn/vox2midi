"""Microphone capture with a lightweight callback and thread-safe queue."""
from __future__ import annotations

import queue
import numpy as np
import sounddevice as sd


class AudioInput:
    def __init__(self, device=None, samplerate=None, fast=True):
        self.device = device
        info = sd.query_devices(device, "input")
        # Many microphones (44.1 kHz interfaces, Bluetooth headsets) reject 48 kHz.
        self.samplerate = int(samplerate or info["default_samplerate"])
        self.max_channels = int(info["max_input_channels"])
        self.fast = fast
        # Fast streams deliver very small blocks, so this is about a second of audio or more.
        self.blocks: queue.Queue[np.ndarray] = queue.Queue(maxsize=1024)
        self.stream = None
        self.last_level = 0.0
        self.dropped_blocks = 0

    @staticmethod
    def devices():
        apis = sd.query_hostapis()
        found = [(index, dev) for index, dev in enumerate(sd.query_devices())
                 if int(dev.get("max_input_channels", 0)) > 0]
        # Windows lists every microphone once per audio system. The older ones add
        # 100 ms or more, so offer only the fast ones when they are there.
        quick = [item for item in found if apis[item[1]["hostapi"]]["name"] in ("Windows WASAPI", "ASIO")]
        found = quick or found
        # The app selects the first entry: make that the system's default microphone.
        defaults = {api["default_input_device"] for api in apis}
        found.sort(key=lambda item: item[0] not in defaults)
        return [(index, dev["name"]) for index, dev in found]

    @property
    def latency_ms(self):
        """Microphone and driver delay as the audio system reports it, or None if unknown."""
        latency = self.stream.latency if self.stream is not None else 0
        # Some drivers report nonsense (JACK can return a day), so drop the impossible.
        return latency * 1000 if 0 < latency < 2 else None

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
        # Fall back step by step: not every driver accepts the fast setting or mono.
        speeds = ("low", "high") if self.fast else ("high",)
        channel_counts = (1, self.max_channels) if self.max_channels > 1 else (1,)
        error = None
        for latency in speeds:
            for channels in channel_counts:
                try:
                    self._open(latency, channels)
                    return
                except sd.PortAudioError as exc:
                    error = error or exc
        raise error

    def _open(self, latency, channels):
        stream = sd.InputStream(
            device=self.device,
            channels=channels,
            samplerate=self.samplerate,
            blocksize=0,  # let the driver choose: a fixed size can add buffering
            latency=latency,
            dtype="float32",
            callback=self._callback,
        )
        try:
            stream.start()
        except sd.PortAudioError:
            stream.close()
            raise
        self.stream = stream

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
