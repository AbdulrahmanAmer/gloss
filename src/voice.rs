//! The human voice: the Phonon 31m speech model, run on this computer by the ptts library and played by rodio on the
//! sound device the user chose in Windows. One thread owns the model. It speaks the last text it was given: a new text, or a hush,
//! cuts the one that plays. The files are in the folder "voice" next to gloss.exe; without them the Windows voice speaks.
use ptts::checkpoint::{Checkpoint, ResolveOptions};
use ptts::preprocess::Lang;
use ptts::synth::{DeviceKind, Quant, Synth};
use rodio::{ChannelCount, SampleRate};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Seconds of speech made before the first of it is played. The first pieces of a text come a little slower than
/// they play, and with nothing in hand the sound would stop for a moment right after it starts.
const CUSHION: f32 = 0.25;

enum Msg {
    Say(String),
    Hush,
}

/// The way to the thread that speaks, made at the first text. None: the voice files are not installed.
static WORKER: OnceLock<Option<Sender<Msg>>> = OnceLock::new();
/// Why the voice stopped for good, kept until `fault` hands it out.
static FAULT: Mutex<Option<String>> = Mutex::new(None);

/// The folder of the voice files, when it is there.
fn folder() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("voice");
    dir.join("config.json").is_file().then_some(dir)
}

/// Says the text and returns at once. False: this voice cannot speak (not installed, or it failed), so the caller
/// uses the Windows voice.
pub fn say(text: &str) -> bool {
    let start = || {
        let dir = folder()?;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("voice".into()).spawn(move || worker(&dir, &rx)).ok()?;
        Some(tx)
    };
    // The thread ends when the voice fails, and a send to an ended thread fails.
    WORKER.get_or_init(start).as_ref().is_some_and(|tx| tx.send(Msg::Say(text.to_owned())).is_ok())
}

/// Stops the voice, when it has spoken before.
pub fn hush() {
    if let Some(Some(tx)) = WORKER.get() {
        let _ = tx.send(Msg::Hush);
    }
}

/// Why the voice stopped for good, told once.
pub fn fault() -> Option<String> {
    FAULT.lock().ok()?.take()
}

fn load(dir: &Path) -> Result<Synth, String> {
    let checkpoint = Checkpoint::resolve(dir, ResolveOptions { quant: Quant::Q80, weights: None }).map_err(|e| e.to_string())?;
    let mut tts = checkpoint.builder(Lang::En).device(DeviceKind::Cpu).build().map_err(|e| e.to_string())?;
    checkpoint.register_voices(&mut tts);
    // ptts only warns about a voice file it cannot read, and then speaks in a voice made by chance.
    if tts.default_voice().is_none() {
        return Err(format!("No voice file could be read in {}.", dir.display()));
    }
    Ok(tts)
}

fn worker(dir: &Path, rx: &Receiver<Msg>) {
    let run = || {
        let tts = load(dir)?;
        let mut waiting = None;
        while let Some(mut msg) = waiting.take().or_else(|| rx.recv().ok()) {
            // Only the last thing asked for matters.
            while let Ok(newer) = rx.try_recv() {
                msg = newer;
            }
            if let Msg::Say(text) = msg {
                waiting = speak(&tts, &text, rx)?;
            }
        }
        Ok(())
    };
    if let Err(why) = run()
        && let Ok(mut fault) = FAULT.lock()
    {
        *fault = Some(why);
    }
}

/// Speaks one text to its end, unless a message comes first: that message is handed back.
fn speak(tts: &Synth, text: &str, rx: &Receiver<Msg>) -> Result<Option<Msg>, String> {
    let stream = tts.stream(text).map_err(|e| e.to_string())?;
    let rate = SampleRate::new(stream.sample_rate()).ok_or("The voice model gave no sample rate.")?;
    let mut device = rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| format!("Windows could not open a sound device. {e}"))?;
    device.log_on_drop(false);
    let player = rodio::Player::connect_new(device.mixer());
    let (made, pieces) = mpsc::channel();
    player.append(Speech { pieces, piece: Vec::new().into_iter(), rate });
    // The cushion is kept here and handed over in one piece. Until then the sound thread plays silence.
    // (A paused Player would not do: rodio starts every sound unpaused and looks at the pause only every 5 ms.)
    let mut cushion = Some(Vec::with_capacity((CUSHION * rate.get() as f32) as usize + 4096));
    for chunk in stream {
        if let Ok(msg) = rx.try_recv() {
            // Silence first: ending the stream waits for the model to finish the piece it is on.
            player.stop();
            return Ok(Some(msg));
        }
        let chunk = chunk.map_err(|e| e.to_string())?;
        match &mut cushion {
            Some(held) => {
                held.extend(chunk);
                if held.len() as f32 >= CUSHION * rate.get() as f32 {
                    let _ = made.send(cushion.take().unwrap_or_default());
                }
            }
            None => _ = made.send(chunk),
        }
    }
    // All of it is made. The sound thread plays what is left and ends the speech when no piece is left.
    if let Some(held) = cushion {
        let _ = made.send(held);
    }
    drop(made);
    while !player.empty() {
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(msg) => return Ok(Some(msg)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(None)
}

/// The speech of one text while it is made, as rodio wants a sound: one sample at a time. The sound thread takes
/// them, so this never waits: when the next piece is not made yet it gives silence.
struct Speech {
    pieces: Receiver<Vec<f32>>,
    piece: std::vec::IntoIter<f32>,
    rate: SampleRate,
}

impl Iterator for Speech {
    type Item = rodio::Sample;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(sample) = self.piece.next() {
                return Some(sample);
            }
            match self.pieces.try_recv() {
                Ok(piece) => self.piece = piece.into_iter(),
                Err(TryRecvError::Empty) => return Some(0.0),
                Err(TryRecvError::Disconnected) => return None,
            }
        }
    }
}

impl rodio::Source for Speech {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::MIN
    }
    fn sample_rate(&self) -> SampleRate {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

fn installed() -> Result<Synth, String> {
    load(&folder().ok_or("The voice files are not installed: there is no folder \"voice\" with config.json next to gloss.exe.")?)
}

/// Speaks the text aloud and returns when it has ended. "gloss --say <text file>" uses it.
pub fn aloud(text: &str) -> Result<(), String> {
    // No message ever comes, so nothing cuts the text.
    let (_quiet, rx) = mpsc::channel();
    speak(&installed()?, text, &rx).map(|_| ())
}

/// Writes the text as speech to a WAV file, with no sound, and says how long each part took.
/// "gloss --say <text file> <out.wav>" uses it: the same model and the same stream as the voice in the window.
pub fn to_wav(text: &str, out: &Path) -> Result<String, String> {
    let start = Instant::now();
    let tts = installed()?;
    let loaded = start.elapsed().as_secs_f32();
    let start = Instant::now();
    let rate = tts.sample_rate() as f32;
    let (mut pcm, mut first, mut pauses, mut paused) = (Vec::new(), None, 0, 0.0);
    for chunk in tts.stream(text).map_err(|e| e.to_string())? {
        let now = start.elapsed().as_secs_f32();
        // Played aloud, the sound made so far would end at this moment. A piece that comes later than that is a pause.
        if let Some(first) = first
            && now > first + paused + pcm.len() as f32 / rate
        {
            pauses += 1;
            paused = now - first - pcm.len() as f32 / rate;
        }
        pcm.extend(chunk.map_err(|e| e.to_string())?);
        if first.is_none() && pcm.len() as f32 >= CUSHION * rate {
            first = Some(start.elapsed().as_secs_f32());
        }
    }
    let made = start.elapsed().as_secs_f32();
    ptts::wav::write_wav_file(out, &pcm, tts.sample_rate()).map_err(|e| e.to_string())?;
    let speech = pcm.len() as f32 / rate;
    Ok(format!(
        "model loaded in {loaded:.2} s; first sound after {:.2} s; {speech:.2} s of speech made in {made:.2} s; played aloud it would pause {pauses} times, {paused:.2} s in all; wrote {}",
        first.unwrap_or(made),
        out.display()
    ))
}
