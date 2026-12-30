//! The thread that owns the microphone and the MIDI port, and keeps both connected.

use crate::microphone::{self, Listening};
use crate::midi::Output;
use crate::performer::Performer;
use crate::sound::Sound;
use crate::{Event, Settings, Status};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_secs(1);
/// No audio at all for this long means the microphone is gone, whatever the driver says.
const STALL: Duration = Duration::from_secs(1);
/// A working microphone always has some noise, so exact zeros mean something blocks it.
const SILENT_S: f64 = 3.0;

pub(crate) enum Command {
    Apply(Settings),
    /// The driver lost the microphone that was opened as this number.
    Lost(u64),
    Stop,
}

struct Worker {
    settings: Settings,
    errors: Sender<Command>,
    on_event: Box<dyn FnMut(Event) + Send>,
    status: Status,
    listening: Option<Listening>,
    performer: Option<Performer>,
    output: Option<Output>,
    sound: Option<Sound>,
    check_sound: Instant,
    opened: u64,
    heard_at: Instant,
    zeros: usize,
    retry_microphone: Instant,
    retry_output: Instant,
}

pub(crate) fn run(settings: Settings, inbox: Receiver<Command>, errors: Sender<Command>, on_event: Box<dyn FnMut(Event) + Send>) {
    // Best effort: a refused priority only makes the timing less steady on a busy computer.
    let _ = thread_priority::set_current_thread_priority(thread_priority::ThreadPriority::Max);
    let now = Instant::now();
    let mut worker = Worker {
        settings,
        errors,
        on_event,
        status: Status::default(),
        listening: None,
        performer: None,
        output: None,
        sound: None,
        check_sound: now,
        opened: 0,
        heard_at: now,
        zeros: 0,
        retry_microphone: now,
        retry_output: now,
    };
    loop {
        while let Ok(command) = inbox.try_recv() {
            match command {
                Command::Apply(settings) => worker.apply(settings),
                Command::Lost(number) if number == worker.opened => {
                    worker.drop_microphone("The microphone was disconnected. Waiting for it to come back.")
                }
                Command::Lost(_) => {}
                Command::Stop => {
                    worker.release();
                    return;
                }
            }
        }
        worker.connect();
        worker.listen();
        // The audio callback wakes this thread; the timeout only covers retries and stalls.
        std::thread::park_timeout(Duration::from_millis(50));
    }
}

impl Worker {
    fn apply(&mut self, settings: Settings) {
        if let Some(performer) = &mut self.performer {
            performer.set(settings.notes());
        }
        let old = std::mem::replace(&mut self.settings, settings);
        if old.output != self.settings.output {
            self.release();
            self.output = None;
            self.retry_output = Instant::now();
        }
        if old.sound != self.settings.sound {
            self.sound = None;
            self.check_sound = Instant::now();
        }
        if old.microphone != self.settings.microphone {
            self.release();
            self.listening = None;
            self.retry_microphone = Instant::now();
        }
    }

    fn connect(&mut self) {
        let now = Instant::now();
        let mut status = self.status.clone();
        if self.output.is_none() && now >= self.retry_output {
            self.retry_output = now + RETRY;
            (status.output, status.output_problem) = match Output::open(self.settings.output.as_deref()) {
                Ok(output) => {
                    let name = output.name.clone();
                    self.output = Some(output);
                    // A note held since before the port was there never reached it. Let it start again.
                    if let Some(performer) = &mut self.performer {
                        performer.release(&mut |_| {}, &mut self.on_event);
                    }
                    (Some(name), None)
                }
                Err(problem) => (None, Some(problem)),
            };
        }
        if self.listening.is_none() && now >= self.retry_microphone {
            self.opened += 1;
            let (number, errors) = (self.opened, self.errors.clone());
            let on_lost = move || drop(errors.send(Command::Lost(number)));
            match microphone::open(self.settings.microphone.as_deref(), std::thread::current(), on_lost) {
                Ok(listening) => {
                    let time = self.performer.as_ref().map_or(0.0, Performer::time);
                    self.performer = Some(Performer::new(listening.sample_rate, self.settings.notes(), time));
                    status.microphone = Some(listening.name.clone());
                    status.microphone_problem = None;
                    status.microphone_delay_ms = None;
                    self.listening = Some(listening);
                    self.zeros = 0;
                }
                Err(problem) => {
                    status.microphone = None;
                    status.microphone_problem = Some(problem);
                }
            }
            // Opening can be slow, so count from when it finished.
            self.heard_at = Instant::now();
            self.retry_microphone = self.heard_at + RETRY;
        }
        if let Some(instrument) = self.settings.sound.filter(|_| now >= self.check_sound) {
            self.check_sound = now + RETRY;
            let held = self.performer.as_ref().and_then(Performer::held);
            // Moving to another output waits for the note to end. A lost one is silent already.
            if self.sound.as_ref().is_none_or(|sound| sound.lost() || (held.is_none() && sound.moved())) {
                self.sound = None;
                self.sound = Sound::open(instrument).ok();
                // Join in on a note that is already being sung.
                if let (Some(sound), Some(note)) = (&mut self.sound, held) {
                    sound.send([0x90, note, 90]);
                }
            }
        }
        status.sound = self.sound.is_some();
        self.report(status);
    }

    fn listen(&mut self) {
        let (Some(listening), Some(performer)) = (&mut self.listening, &mut self.performer) else { return };
        let ready = listening.samples.slots();
        if ready == 0 {
            if self.heard_at.elapsed() > STALL {
                self.drop_microphone("The microphone stopped sending sound. Trying again.");
            }
            return;
        }
        self.heard_at = Instant::now();
        let Ok(chunk) = listening.samples.read_chunk(ready) else { return };
        let mut failed = None;
        let zeros = &mut self.zeros;
        let samples = chunk.into_iter().inspect(|s| *zeros = if *s == 0.0 { *zeros + 1 } else { 0 });
        performer.feed(samples, &mut |m| send(&mut self.output, &mut self.sound, m, &mut failed), &mut self.on_event);

        let mut status = self.status.clone();
        // The driver's figure jitters, so keep the first one.
        status.microphone_delay_ms = status.microphone_delay_ms.or(listening.delay_ms());
        let silent = self.zeros as f64 > SILENT_S * listening.sample_rate as f64;
        status.microphone_problem = silent.then(|| {
            "The microphone is sending no sound at all. Check that it isn't muted and that Vox2MIDI may use it in your system's privacy settings.".into()
        });
        self.output_failed(failed, &mut status);
        self.report(status);
    }

    fn drop_microphone(&mut self, problem: &str) {
        self.release();
        self.listening = None;
        self.retry_microphone = Instant::now();
        let status = Status {
            microphone: None,
            microphone_problem: Some(problem.into()),
            microphone_delay_ms: None,
            ..self.status.clone()
        };
        self.report(status);
    }

    fn release(&mut self) {
        let Some(performer) = &mut self.performer else { return };
        let mut failed = None;
        performer.release(&mut |m| send(&mut self.output, &mut self.sound, m, &mut failed), &mut self.on_event);
        let mut status = self.status.clone();
        self.output_failed(failed, &mut status);
        self.report(status);
    }

    fn output_failed(&mut self, failed: Option<String>, status: &mut Status) {
        if let Some(problem) = failed {
            self.output = None;
            self.retry_output = Instant::now() + RETRY;
            status.output = None;
            status.output_problem = Some(problem);
        }
    }

    fn report(&mut self, status: Status) {
        if status != self.status {
            self.status = status.clone();
            (self.on_event)(Event::Status(status));
        }
    }
}

fn send(output: &mut Option<Output>, sound: &mut Option<Sound>, message: [u8; 3], failed: &mut Option<String>) {
    if let Some(sound) = sound {
        sound.send(message);
    }
    if let Some(Err(problem)) = output.as_mut().map(|o| o.send(message)) {
        *failed = Some(problem);
    }
}
