//! Runs the detector over raw 32-bit float mono audio, to compare it with the Python app.
//! usage: frames <sample rate> <stability ms> < audio.f32 > frames.tsv
//! Each line: pitch (or nan), level, note change ("on 60", "off 60" or empty).

use std::io::{Read, Write};
use vox2midi_core::{Change, NoteSettings, NoteTracker, PitchTracker};

fn main() {
    let mut args = std::env::args().skip(1);
    let rate: u32 = args.next().and_then(|a| a.parse().ok()).expect("sample rate");
    let stability_ms: f64 = args.next().and_then(|a| a.parse().ok()).expect("stability in ms");
    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes).unwrap();
    let audio: Vec<f32> = bytes.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b)).collect();

    let mut pitch = PitchTracker::new(rate);
    let mut notes = NoteTracker::new(pitch.hop_seconds(), NoteSettings { stability_ms, ..Default::default() });
    let mut out = Vec::new();
    let started = std::time::Instant::now();
    pitch.feed(audio.iter().copied(), |f| {
        let change = notes.update(f);
        out.push((f, change));
    });
    let spent = started.elapsed().as_secs_f64();
    eprintln!("{:.1} us per frame", spent * 1e6 / out.len().max(1) as f64);

    let mut stdout = std::io::BufWriter::new(std::io::stdout().lock());
    for (f, change) in out {
        let change = match change {
            Some(Change::On(n)) => format!("on {n}"),
            Some(Change::Off(n)) => format!("off {n}"),
            None => String::new(),
        };
        writeln!(stdout, "{}\t{}\t{change}", f.pitch.unwrap_or(f64::NAN), f.level).unwrap();
    }
}
