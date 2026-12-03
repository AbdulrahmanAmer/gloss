//! Timing of the window on a two-megabyte file. It is in its own file so that it runs alone: the other
//! window tests run side by side and their load made this one fail on a busy machine.
use gloss::app::{self, App};
use gloss::core::store::Store;
use gloss::ui;
use rune::{Env, Runtime};
use std::fs;
use std::path::{Path, PathBuf};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gloss-speed-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn window(dir: &Path, file: Option<&Path>) -> Runtime<App> {
    let state = App::with_store(file.map(Path::to_path_buf), Store::open(dir.join("store")));
    let mut rt = Runtime::new(state, ui::view, (1180.0, 820.0), Env::new(true, 1.0));
    rt.poll = Some(app::poll);
    rt.on_key = Some(app::on_key);
    rt.frame(0.0);
    rt
}

fn screen(rt: &Runtime<App>) -> String {
    rt.elements().iter().filter(|e| e.visible[2] > 0.0 && e.visible[3] > 0.0).filter_map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_two_megabyte_file_opens_in_time() {
    let dir = temp("big");
    let file = dir.join("big.md");
    let mut text = String::new();
    let mut n = 0;
    while text.len() < 2 * 1024 * 1024 {
        n += 1;
        text.push_str(&format!("## Part {n}\n\nLine with **bold**, a [link](https://example.com) and some code.\n\n| a | b |\n|---|---|\n| {n} | x |\n\n- item\n- item\n\n"));
    }
    fs::write(&file, &text).unwrap();
    // The quickest of up to three opens: other busy programs on the machine must not fail this.
    let start = std::time::Instant::now();
    let mut rt = window(&dir, Some(&file));
    let mut took = start.elapsed();
    for _ in 0..2 {
        if took.as_millis() < 1500 {
            break;
        }
        let start = std::time::Instant::now();
        rt = window(&dir, Some(&file));
        took = took.min(start.elapsed());
    }
    assert!(screen(&rt).contains("Part 1"));
    assert!(took.as_millis() < 1500, "opening took {took:?}");
    let one = std::time::Instant::now();
    rt.update(|s, _| s.notice = "x".into());
    rt.frame(1.0 / 60.0);
    assert!(one.elapsed().as_millis() < 100, "one redraw of the window took {:?}", one.elapsed());
    let start = std::time::Instant::now();
    let last = rt.state.doc.headings.len() - 1;
    rt.update(move |s, tx| s.jump(last, tx));
    for i in 0..30 {
        let frame = std::time::Instant::now();
        rt.frame(1.0 / 60.0);
        assert!(frame.elapsed().as_millis() < 150, "frame {i} of the jump to the last section stalled for {:?}", frame.elapsed());
    }
    assert!(screen(&rt).contains(&format!("Part {}", last + 1)), "the last section is not on screen after the jump");
    assert!(start.elapsed().as_millis() < 1500, "the jump to the last section took {:?}", start.elapsed());
    assert_eq!(rt.state.section, Some(last));
}
