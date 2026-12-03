#![cfg_attr(windows, windows_subsystem = "windows")]
//! Gloss: a Markdown reader. "gloss <file.md>" opens the window.
//! "gloss --line 40 <file.md>" opens the file at line 40.
//! "gloss --score <file.md> [--out <report.md>]" writes the score report and opens no window.
//! "gloss --pdf <file.md> <out.pdf>" writes the PDF and opens no window.
//! "gloss --html <file.md> <out.html>" writes the file as one HTML page and opens no window.
//! "gloss --say <text file>" speaks the text in the human voice and opens no window.
//! "gloss --say <text file> <out.wav>" writes the speech to a WAV file instead, with no sound, and prints how long it took.
use gloss::app::{self, App};
use gloss::ui;
use rune::{AppSpec, Waker};
use std::path::Path;

fn init() -> App {
    let (file, line) = app::parse_args(rune::extra_args());
    let mut state = App::new(file);
    state.start_line = line;
    state
}

fn setup(s: &mut App, waker: Waker) {
    s.setup(waker);
}

/// The score of one file as a Markdown report. Exit code 0 when the report was written.
fn score(args: &[String]) -> i32 {
    let Some(file) = args.first() else { return 2 };
    let path = Path::new(file);
    let Ok(loaded) = gloss_core::load::read(path) else { return 1 };
    let doc = gloss_core::doc::Doc::parse(&loaded.text);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let report = gloss_core::score::score(&doc, &loaded.text, path.parent()).to_markdown(&name);
    match args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1)) {
        Some(out) => i32::from(std::fs::write(out, report).is_err()),
        None => {
            print!("{report}");
            0
        }
    }
}

fn say(text: &str, out: Option<&Path>) -> Result<String, String> {
    #[cfg(windows)]
    match out {
        Some(out) => gloss::voice::to_wav(text, out),
        None => gloss::voice::aloud(text).map(|()| "spoken".to_owned()),
    }
    #[cfg(not(windows))]
    {
        let _ = (text, out);
        Err("The human voice needs Windows.".into())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--score") {
        std::process::exit(score(&args[1..]));
    }
    if args.first().map(String::as_str) == Some("--pdf") {
        let done = match (args.get(1), args.get(2)) {
            (Some(src), Some(out)) => app::run_pdf(Path::new(src), Path::new(out)),
            _ => Err("gloss --pdf <file.md> <out.pdf>".into()),
        };
        if let Err(why) = &done {
            eprintln!("{why}");
        }
        std::process::exit(i32::from(done.is_err()));
    }
    if args.first().map(String::as_str) == Some("--html") {
        let done = match (args.get(1), args.get(2)) {
            (Some(src), Some(out)) => app::run_html(Path::new(src), Path::new(out)),
            _ => Err("gloss --html <file.md> <out.html>".into()),
        };
        if let Err(why) = &done {
            eprintln!("{why}");
        }
        std::process::exit(i32::from(done.is_err()));
    }
    if args.first().map(String::as_str) == Some("--say") {
        let done = match args.get(1) {
            Some(src) => std::fs::read_to_string(src).map_err(|e| format!("{src}: {e}")).and_then(|text| say(text.trim(), args.get(2).map(Path::new))),
            None => Err("gloss --say <text file> [<out.wav>]".into()),
        };
        match &done {
            Ok(report) => println!("{report}"),
            Err(why) => eprintln!("{why}"),
        }
        std::process::exit(i32::from(done.is_err()));
    }
    let spec = AppSpec::<App> { on_key: Some(app::on_key), setup: Some(setup), poll: Some(app::poll), min_size: Some(app::MIN_SIZE), ..AppSpec::new("Gloss", app::START_SIZE, init, ui::view) };
    let window = rune::App::new(spec).keep_running().on_close(app::on_close).on_quit(app::on_quit);
    app::keep_handle(window.handle());
    window.run();
}
