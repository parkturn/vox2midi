"""PySide6 desktop UI for Vox2MIDI."""
from __future__ import annotations

import sys
from PySide6.QtCore import QTimer, Qt
from PySide6.QtGui import QFont
from PySide6.QtWidgets import (
    QApplication, QComboBox, QFileDialog, QFormLayout, QFrame, QGridLayout,
    QHBoxLayout, QLabel, QMainWindow, QMessageBox, QPushButton, QSlider,
    QVBoxLayout, QWidget, QSpinBox
)

from .audio import AudioInput
from .engine import Engine


STYLESHEET = """
QMainWindow, QWidget { background: #151820; color: #edf0f6; font-family: Inter, Arial; }
QFrame#panel { background: #202631; border: 1px solid #303a49; border-radius: 12px; }
QLabel#muted { color: #9aa6b7; }
QLabel#hero { font-size: 27px; font-weight: 700; }
QLabel#note { font-size: 46px; font-weight: 700; color: #69d6ad; }
QPushButton { background: #2e3a4b; border: 0; border-radius: 8px; padding: 10px 16px; }
QPushButton:hover { background: #3b4b60; }
QPushButton#primary { background: #23966f; font-weight: 700; }
QPushButton#danger { background: #a34852; }
QComboBox, QSpinBox { background: #293342; border: 1px solid #3a4657; border-radius: 6px; padding: 7px; }
QSlider::groove:horizontal { height: 6px; background: #3b4655; border-radius: 3px; }
QSlider::handle:horizontal { background: #69d6ad; width: 14px; margin: -5px 0; border-radius: 7px; }
"""


class MainWindow(QMainWindow):
    def __init__(self):
        super().__init__()
        self.setWindowTitle("Vox2MIDI")
        self.resize(900, 650)
        self.engine = Engine()
        self._build()
        self.refresh_devices()
        self.timer = QTimer(self)
        self.timer.timeout.connect(self.refresh_status)
        self.timer.start(50)

    def _panel(self):
        frame = QFrame()
        frame.setObjectName("panel")
        return frame

    def _build(self):
        root = QWidget()
        layout = QVBoxLayout(root)
        layout.setContentsMargins(24, 22, 24, 22)
        layout.setSpacing(16)

        header = QHBoxLayout()
        title = QLabel("Vox2MIDI")
        title.setObjectName("hero")
        subtitle = QLabel("Your voice, translated into MIDI.")
        subtitle.setObjectName("muted")
        header.addWidget(title)
        header.addSpacing(12)
        header.addWidget(subtitle)
        header.addStretch()
        self.status = QLabel("● DISCONNECTED")
        self.status.setObjectName("muted")
        header.addWidget(self.status)
        layout.addLayout(header)

        top = self._panel()
        form = QFormLayout(top)
        self.input_combo = QComboBox()
        self.speed_combo = QComboBox()
        self.speed_combo.addItem("Fast", True)
        self.speed_combo.addItem("Safe (if the sound crackles or drops out)", False)
        self.output_combo = QComboBox()
        self.mode_combo = QComboBox()
        self.mode_combo.addItems(["Melody", "Bass"])
        self.scale_combo = QComboBox()
        self.scale_combo.addItems(["Chromatic", "Major", "Natural minor"])
        self.key_combo = QComboBox()
        self.key_combo.addItems(["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"])
        form.addRow("Microphone", self.input_combo)
        form.addRow("Microphone speed", self.speed_combo)
        form.addRow("MIDI output", self.output_combo)
        form.addRow("Input mode", self.mode_combo)
        form.addRow("Pitch correction", self.scale_combo)
        form.addRow("Key", self.key_combo)
        layout.addWidget(top)

        center = QHBoxLayout()
        pitch_panel = self._panel()
        pv = QVBoxLayout(pitch_panel)
        pv.addWidget(QLabel("DETECTED NOTE"))
        self.note_label = QLabel("—")
        self.note_label.setObjectName("note")
        self.note_label.setAlignment(Qt.AlignCenter)
        pv.addWidget(self.note_label)
        self.hz_label = QLabel("Waiting for audio")
        self.hz_label.setObjectName("muted")
        self.hz_label.setAlignment(Qt.AlignCenter)
        pv.addWidget(self.hz_label)
        self.level_label = QLabel("Input level: 0%")
        self.level_label.setObjectName("muted")
        self.level_label.setAlignment(Qt.AlignCenter)
        pv.addWidget(self.level_label)
        center.addWidget(pitch_panel, 2)

        control_panel = self._panel()
        cv = QVBoxLayout(control_panel)
        cv.addWidget(QLabel("PERFORMANCE"))
        self.stability = QSpinBox()
        self.stability.setRange(20, 250)
        self.stability.setValue(45)
        self.stability.setSuffix(" ms")
        self.min_freq = QSpinBox()
        self.min_freq.setRange(40, 300)
        self.min_freq.setValue(65)
        self.min_freq.setSuffix(" Hz")
        self.max_freq = QSpinBox()
        self.max_freq.setRange(300, 1500)
        self.max_freq.setValue(1000)
        self.max_freq.setSuffix(" Hz")
        cv.addWidget(QLabel("Note stability"))
        cv.addWidget(self.stability)
        cv.addWidget(QLabel("Minimum pitch"))
        cv.addWidget(self.min_freq)
        cv.addWidget(QLabel("Maximum pitch"))
        cv.addWidget(self.max_freq)
        self.refresh_button = QPushButton("Refresh devices")
        self.refresh_button.clicked.connect(self.refresh_devices)
        cv.addWidget(self.refresh_button)
        cv.addStretch()
        center.addWidget(control_panel, 1)
        layout.addLayout(center)

        actions = QHBoxLayout()
        self.start_button = QPushButton("Start listening")
        self.start_button.setObjectName("primary")
        self.start_button.clicked.connect(self.start)
        self.stop_button = QPushButton("Stop")
        self.stop_button.setObjectName("danger")
        self.stop_button.clicked.connect(self.stop)
        self.stop_button.setEnabled(False)
        self.export_button = QPushButton("Export MIDI…")
        self.export_button.clicked.connect(self.export_midi)
        actions.addWidget(self.start_button)
        actions.addWidget(self.stop_button)
        actions.addStretch()
        actions.addWidget(self.export_button)
        layout.addLayout(actions)

        events_panel = self._panel()
        ev = QVBoxLayout(events_panel)
        ev.addWidget(QLabel("RECENT MIDI EVENTS"))
        self.events_label = QLabel("No events yet")
        self.events_label.setObjectName("muted")
        self.events_label.setWordWrap(True)
        ev.addWidget(self.events_label)
        layout.addWidget(events_panel)
        layout.addStretch()

        footer = QLabel("Live monitoring sends MIDI immediately. Use Ableton Record Quantization for grid-aligned live recording.")
        footer.setObjectName("muted")
        footer.setWordWrap(True)
        layout.addWidget(footer)
        self.setCentralWidget(root)

    def refresh_devices(self):
        current_in = self.input_combo.currentData() if self.input_combo.count() else None
        self.input_combo.clear()
        try:
            for idx, name in AudioInput.devices():
                self.input_combo.addItem(name, idx)
            if current_in is not None:
                ix = self.input_combo.findData(current_in)
                if ix >= 0:
                    self.input_combo.setCurrentIndex(ix)
        except Exception as exc:
            QMessageBox.warning(self, "Audio devices", str(exc))

        current_out = self.output_combo.currentText()
        self.output_combo.clear()
        try:
            for name in self.engine.midi.outputs():
                self.output_combo.addItem(name)
            ix = self.output_combo.findText(current_out)
            if ix >= 0:
                self.output_combo.setCurrentIndex(ix)
        except Exception:
            pass

    def start(self):
        if self.input_combo.count() == 0:
            QMessageBox.warning(self, "No microphone", "No microphone input device was found.")
            return
        if self.output_combo.count() == 0:
            QMessageBox.warning(self, "No MIDI output", "No MIDI output was found. Enable IAC Driver on macOS or create a loopMIDI port on Windows, then refresh devices.")
            return
        try:
            self.engine.midi.open(self.output_combo.currentText())
            self.engine.scale = self.scale_combo.currentText()
            self.engine.key = self.key_combo.currentText()
            self.engine.stability_ms = self.stability.value()
            self.engine.min_hz = float(self.min_freq.value())
            self.engine.max_hz = float(self.max_freq.value())
            if self.mode_combo.currentText() == "Bass":
                self.engine.min_hz = min(self.engine.min_hz, 40.0)
                self.engine.max_hz = min(self.engine.max_hz, 400.0)
            self.engine.start(self.input_combo.currentData(), fast=self.speed_combo.currentData())
            self.mic_delay_ms = self.engine.audio.latency_ms
            self.start_button.setEnabled(False)
            self.stop_button.setEnabled(True)
            self.status.setText("● LISTENING")
        except Exception as exc:
            self.engine.stop()
            QMessageBox.critical(self, "Could not start", str(exc))

    def stop(self):
        self.engine.stop()
        self.start_button.setEnabled(True)
        self.stop_button.setEnabled(False)
        self.status.setText("● STOPPED")

    def refresh_status(self):
        if self.engine.running:
            self.note_label.setText(self.engine.current_name)
            hz = self.engine.current_hz
            self.hz_label.setText(f"{hz:.1f} Hz  ·  confidence {self.engine.confidence:.2f}" if hz else "Listening for a stable pitch…")
            delay = f"  ·  Microphone delay: {self.mic_delay_ms:.0f} ms" if self.mic_delay_ms else ""
            self.level_label.setText(f"Input level: {min(100, int(self.engine.level * 500))}%{delay}")
            events = list(self.engine.events_view)
            self.events_label.setText("    ".join(f"{kind} {name}" for kind, name in events) or "No MIDI events yet")
        elif self.engine.error:
            self.status.setText("● AUDIO ERROR")
            self.hz_label.setText(self.engine.error)

    def export_midi(self):
        if not self.engine.midi.events:
            QMessageBox.information(self, "Nothing to export", "Record some notes first.")
            return
        path, _ = QFileDialog.getSaveFileName(self, "Export MIDI", "vox2midi-take.mid", "MIDI files (*.mid)")
        if not path:
            return
        try:
            # Export with a default 1/16-note grid at 120 BPM.
            self.engine.midi.export(path, quantize_beats=0.25, bpm=120)
            QMessageBox.information(self, "MIDI exported", f"Saved MIDI file:\n{path}\n\nExport quantization: 1/16 at 120 BPM.")
        except Exception as exc:
            QMessageBox.critical(self, "Export failed", str(exc))

    def closeEvent(self, event):
        self.engine.shutdown()
        event.accept()


def main():
    app = QApplication(sys.argv)
    app.setStyleSheet(STYLESHEET)
    window = MainWindow()
    window.show()
    sys.exit(app.exec())


if __name__ == "__main__":
    main()
