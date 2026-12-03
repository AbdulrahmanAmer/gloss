//! Pictures of the window's chrome, drawn without a screen and without a window.
//! Run: GLOSS_SHOTS=<folder> cargo test --release --test shots -- --ignored
//! Each state is drawn dark and light at the size the window starts with. GLOSS_SHOTS_SCALE (1 or 2) is the pixel scale.
use gloss::app::{self, App};
use gloss::core::claude::Event;
use gloss::core::store::Store;
use gloss::ui;
use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use std::fs;
use std::path::PathBuf;

const NOTES: &str = "# Field notes on a quiet reader\n\nA good reader gets out of the way. The page is the hero; every control around it should be calm, close at hand, and easy to ignore until it is needed.\n\n## What the reader needs\n\nMost people open a file to do one of three things: find a fact, follow an argument, or check a number. The window should make all three quick.\n\n- A column narrow enough to read without moving the head\n- An outline that shows where you are\n- Search that marks every match\n\n## Measured\n\n| File | Size | Time to first page |\n|:-----|-----:|-------------------:|\n| notes.md | 12 KB | 41 ms |\n| handbook.md | 2 MB | 587 ms |\n\nThe reader stays under 100 ms for an ordinary file.\n\n## A small example\n\n\x60\x60\x60rust\nfn main() {\n    println!(\"the reader is quiet\");\n}\n\x60\x60\x60\n\n### Why it is short\n\nA short example is read; a long one is skipped.\n\n## What to remember\n\n> The page is the hero.\n\nKeep the chrome quiet and the reader will thank you. See [nothing](missing-file.md).\n";

const TOUR: &str = "[[step The claim]]\n[[show L1-L3]]\n[[mark L3 \"The page is the hero\" claim]]\n[[mark L3 \"calm\" term]]\n[[box L3 \"gets out of the way\"]]\n[[circle L7 \"three things\"]]\n[[underline L7 \"follow an argument\"]]\n[[arrow L3 \"every control around it should be calm\" -> L7 \"The window\"]]\n[[point L7 \"quick\"]]\nThe file opens with its claim: the page matters most, and the controls should stay calm.\n[[step The numbers]]\n[[show L15-L20]]\n[[mark L20 \"100 ms\" number]]\n[[mark L7 \"check a number\" claim]]\n[[note L18 \"The 2 MB file is the slow case\"]]\nTwo files were timed. The ordinary one opens in 41 ms, the large one in 587 ms.\n[[step What to remember]]\n[[show L36-L38]]\nOne line sums it up.\n";

fn frames(rt: &mut Runtime<App>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn press(rt: &mut Runtime<App>, ev: KeyEvent) {
    rt.key(ev);
    frames(rt, 4);
}

fn click(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("nothing on screen has the key {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 4);
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } }
}

fn ctrl_shift(c: char) -> KeyEvent {
    KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, shift: true, ..Mods::default() } }
}

fn plain(key: Key) -> KeyEvent {
    KeyEvent { key, mods: Mods::default() }
}

struct Shooter {
    gpu: Gpu,
    out: PathBuf,
    scale: f32,
    dir: PathBuf,
    made: Vec<String>,
}

impl Shooter {
    fn window(&self, name: &str, dark: bool, file: bool, size: (f32, f32)) -> Runtime<App> {
        let dir = self.dir.join(format!("{name}-{dark}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("field-notes.md");
        fs::write(&path, NOTES).unwrap();
        let mut store = Store::open(dir.join("store"));
        if !file {
            for other in ["handbook.md", "release-plan.md", "reading-list.md"] {
                let p = dir.join(other);
                fs::write(&p, "# Other\n").unwrap();
                store.note_recent(&p);
            }
            store.note_recent(&path);
            store.save_settings().unwrap();
        }
        let state = App::with_store(file.then_some(path), store);
        let mut rt = Runtime::new(state, ui::view, size, Env::new(dark, self.scale));
        rt.poll = Some(app::poll);
        rt.on_key = Some(app::on_key);
        rt.frame(0.0);
        // The teacher must not speak while pictures are made.
        rt.update(|s, _| s.store.settings.voice = false);
        frames(&mut rt, 4);
        rt
    }

    fn shoot(&mut self, rt: &mut Runtime<App>, name: &str, dark: bool, size: (f32, f32)) {
        // Let every fade and slide end.
        frames(rt, 90);
        let blend = rt.srgb_blend();
        let format = if blend { OFFSCREEN_FORMAT.remove_srgb_suffix() } else { OFFSCREEN_FORMAT };
        let mut renderer = Renderer::new(&self.gpu.device, format);
        renderer.set_srgb_blend(blend);
        let px = ((size.0 * self.scale).round() as u32, (size.1 * self.scale).round() as u32);
        let target = Offscreen::with_format(&self.gpu.device, px.0, px.1, format);
        renderer.prepare(&self.gpu.device, &self.gpu.queue, &mut rt.text.atlas, &rt.instances, px);
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        renderer.draw(&mut encoder, &target.view, [0.0; 4]);
        target.copy(&mut encoder);
        self.gpu.queue.submit([encoder.finish()]);
        let rgba = target.read(&self.gpu.device);
        let file = format!("{name}-{}.png", if dark { "dark" } else { "light" });
        write_png(&self.out.join(&file), px.0, px.1, &rgba).unwrap();
        self.made.push(file);
    }
}

#[test]
#[ignore = "makes pictures for a design review; needs GLOSS_SHOTS and a GPU adapter"]
fn pictures_of_every_state_of_the_chrome() {
    let Some(out) = std::env::var_os("GLOSS_SHOTS").map(PathBuf::from) else {
        panic!("set GLOSS_SHOTS to the folder the pictures go to");
    };
    let scale: f32 = std::env::var("GLOSS_SHOTS_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let dir = std::env::temp_dir().join(format!("gloss-shots-{}", std::process::id()));
    let mut sh = Shooter { gpu: Gpu::headless(), out, scale, dir: dir.clone(), made: Vec::new() };
    let full = app::START_SIZE;
    for dark in [true, false] {
        // Reading, with the outline.
        let mut rt = sh.window("read", dark, true, full);
        sh.shoot(&mut rt, "01-read", dark, full);

        // A folded section, the Copy row of a code block and a notice line.
        let mut rt = sh.window("fold", dark, true, full);
        let copy = rt.elements().iter().find_map(|e| e.key.clone().filter(|k| k.starts_with("copy-")));
        if let Some(copy) = copy {
            click(&mut rt, &copy);
        }
        rt.update(|s, tx| s.toggle_fold(Some(1), tx));
        sh.shoot(&mut rt, "02-fold-copy-notice", dark, full);

        // Find while reading.
        let mut rt = sh.window("find", dark, true, full);
        press(&mut rt, ctrl('f'));
        rt.paste("reader");
        sh.shoot(&mut rt, "03-find", dark, full);

        // Editing.
        let mut rt = sh.window("edit", dark, true, full);
        press(&mut rt, ctrl('e'));
        sh.shoot(&mut rt, "04-edit", dark, full);

        // Find with the Replace line, while editing.
        let mut rt = sh.window("replace", dark, true, full);
        press(&mut rt, ctrl('e'));
        press(&mut rt, ctrl('r'));
        rt.paste("reader");
        frames(&mut rt, 4);
        click(&mut rt, "replace-field");
        rt.paste("person");
        sh.shoot(&mut rt, "05-find-replace", dark, full);

        // No file, with the files opened before.
        let mut rt = sh.window("nofile", dark, false, full);
        sh.shoot(&mut rt, "06-no-file", dark, full);

        // The command list.
        let mut rt = sh.window("commands", dark, true, full);
        press(&mut rt, ctrl_shift('p'));
        sh.shoot(&mut rt, "07-commands", dark, full);

        // The keys.
        let mut rt = sh.window("keys", dark, true, full);
        press(&mut rt, plain(Key::Function(1)));
        sh.shoot(&mut rt, "08-keys", dark, full);

        // The score.
        let mut rt = sh.window("score", dark, true, full);
        press(&mut rt, plain(Key::Function(8)));
        sh.shoot(&mut rt, "09-score", dark, full);

        // The talk, with an answer that names a section.
        let mut rt = sh.window("talk", dark, true, full);
        press(&mut rt, ctrl('k'));
        rt.update(|s, _| {
            s.expect_reply("How fast does it open a file?".into());
            let answer = "An ordinary file opens in **41 ms**; the 2 MB handbook takes 587 ms. See [\u{a7} Measured].";
            s.chat_event(Event::Delta(answer.into()));
            s.chat_event(Event::Done { text: answer.into(), is_error: false });
        });
        sh.shoot(&mut rt, "10-talk", dark, full);

        // The tour, on a step where the teacher draws. One picture for each window: a second one would lose its letters.
        let mut rt = sh.window("tour", dark, true, full);
        rt.update(|s, _| {
            s.expect_reply("Give me a tour of the whole file.".into());
            s.begin_lesson("Tour of field-notes.md".into());
            s.chat_event(Event::Delta(TOUR.into()));
            s.chat_event(Event::Done { text: TOUR.into(), is_error: false });
        });
        frames(&mut rt, 40);
        sh.shoot(&mut rt, "11-tour-drawing", dark, full);

        // A narrow window: the toolbar buttons go under the band.
        let narrow = (900.0, 700.0);
        let mut rt = sh.window("narrow", dark, true, narrow);
        sh.shoot(&mut rt, "12-narrow", dark, narrow);
    }
    let _ = fs::remove_dir_all(&dir);
    println!("pictures: {}", sh.made.join(" "));
    assert_eq!(sh.made.len(), 24);
}
