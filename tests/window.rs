//! The window, driven without a screen: every test opens a real file from disk through the same
//! state and view the installed program runs.
use gloss::app::{self, App, Ask, Mode, Next, Panel};
use gloss::chat::Cli;
use gloss::core::claude::Event;
use gloss::core::store::Store;
use gloss::ui;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use std::fs;
use std::path::{Path, PathBuf};

const SAMPLE: &str = "# Zoo\n\nA zebra is here.\n\n## Animals\n\nThe zebra eats. See [the other file](other.md).\n\n- one\n- two zebra\n\n## Plants\n\nGrass grows.\n\n### Trees\n\nAn oak.\n";

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gloss-test-{}-{name}", std::process::id()));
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

fn sample(name: &str) -> (PathBuf, PathBuf, Runtime<App>) {
    let dir = temp(name);
    let file = dir.join("zoo.md");
    fs::write(&file, SAMPLE).unwrap();
    fs::write(dir.join("other.md"), "# Other\n\nSecond file.\n").unwrap();
    let rt = window(&dir, Some(&file));
    (dir, file, rt)
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } }
}

fn plain(key: Key) -> KeyEvent {
    KeyEvent { key, mods: Mods::default() }
}

fn alt(key: Key) -> KeyEvent {
    KeyEvent { key, mods: Mods { alt: true, ..Mods::default() } }
}

fn press(rt: &mut Runtime<App>, ev: KeyEvent) {
    rt.key(ev);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
}

fn click(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("nothing on screen has the key {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
}

fn screen(rt: &Runtime<App>) -> String {
    rt.elements().iter().filter(|e| e.visible[2] > 0.0 && e.visible[3] > 0.0).filter_map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_outline_lists_every_heading_and_a_press_jumps_there() {
    let (_dir, _file, mut rt) = sample("outline");
    let names: Vec<String> = rt.state.doc.headings.iter().map(|h| h.text.clone()).collect();
    assert_eq!(names, ["Zoo", "Animals", "Plants", "Trees"]);
    for i in 0..4 {
        assert!(rt.find(&format!("outline-{i}")).is_some(), "heading {i} is not in the outline");
    }
    click(&mut rt, "outline-2");
    assert_eq!(rt.state.section, Some(2));
}

#[test]
fn find_marks_every_hit_and_steps_through_them() {
    let (_dir, _file, mut rt) = sample("find");
    press(&mut rt, ctrl('f'));
    assert!(rt.state.find_open);
    rt.paste("ZEBRA");
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.hits.len(), 3, "the word is in the file three times");
    assert!(screen(&rt).contains("1 of 3"), "{}", screen(&rt));
    press(&mut rt, plain(Key::Function(3)));
    assert_eq!(rt.state.hit, 1);
    assert!(screen(&rt).contains("2 of 3"));
    press(&mut rt, KeyEvent { key: Key::Function(3), mods: Mods { shift: true, ..Mods::default() } });
    assert_eq!(rt.state.hit, 0);
    press(&mut rt, plain(Key::Escape));
    assert!(!rt.state.find_open);
    assert!(rt.state.hits.is_empty());
}

#[test]
fn the_section_keys_move_and_one_section_can_fill_the_view() {
    let (_dir, _file, mut rt) = sample("sections");
    assert_eq!(rt.state.section, Some(0));
    press(&mut rt, alt(Key::Down));
    assert_eq!(rt.state.section, Some(1));
    press(&mut rt, alt(Key::Down));
    assert_eq!(rt.state.section, Some(2));
    press(&mut rt, alt(Key::Up));
    assert_eq!(rt.state.section, Some(1));
    let whole = screen(&rt);
    assert!(whole.contains("Grass grows."));
    let scale = rt.state.scale();
    press(&mut rt, ctrl('.'));
    assert_eq!(rt.state.focus, Some(1));
    let alone = screen(&rt);
    assert!(alone.contains("The zebra eats."), "{alone}");
    assert!(!alone.contains("Grass grows."), "another section is still on screen");
    assert!(rt.state.scale() > scale, "the section is not drawn larger");
    press(&mut rt, ctrl('.'));
    assert_eq!(rt.state.focus, None);
    assert!(screen(&rt).contains("Grass grows."));
}

#[test]
fn help_lists_every_key_the_window_answers_to() {
    let (_dir, _file, mut rt) = sample("help");
    press(&mut rt, plain(Key::Function(1)));
    assert!(rt.state.help);
    // The list scrolls, so a key can be below the fold: every key must be in the list, the first ones on screen.
    let seen = rt.elements().iter().filter(|e| e.rect[3] > 0.0).filter_map(|e| e.text.clone()).collect::<Vec<_>>().join("\n");
    assert!(screen(&rt).contains(app::KEYS[0].1));
    for (key, what) in app::KEYS {
        assert!(seen.contains(key) && seen.contains(what), "Help does not show: {key} / {what}");
    }
    press(&mut rt, plain(Key::Escape));
    assert!(!rt.state.help);
}

#[test]
fn a_marked_passage_is_still_marked_after_the_file_is_opened_again() {
    let (dir, file, mut rt) = sample("mark");
    let line = rt.elements().into_iter().find(|e| e.text.as_deref().is_some_and(|t| t.contains("Grass grows"))).expect("the paragraph is on screen");
    let [x, y, w, h] = line.rect;
    rt.pointer_down(x + 1.0, y + h / 2.0);
    rt.pointer_move(x + w - 1.0, y + h / 2.0);
    rt.pointer_up(x + w - 1.0, y + h / 2.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.selected_text().is_some_and(|t| t.contains("Grass")), "dragging over the line selected: {:?}", rt.selected_text());
    press(&mut rt, ctrl('h'));
    assert_eq!(rt.state.store.passages(&file).len(), 1, "{}", rt.state.notice);
    drop(rt);
    let again = window(&dir, Some(&file));
    let kept = again.state.store.passages(&file);
    assert_eq!(kept.len(), 1, "the mark was not there after the file was opened again");
    assert!(kept[0].text.contains("Grass"));
}

#[test]
fn the_mark_button_marks_the_selected_words() {
    let (_dir, file, mut rt) = sample("mark-button");
    let line = rt.elements().into_iter().find(|e| e.text.as_deref().is_some_and(|t| t.contains("Grass grows"))).expect("the paragraph is on screen");
    let [x, y, w, h] = line.rect;
    rt.pointer_down(x + 1.0, y + h / 2.0);
    rt.pointer_move(x + w - 1.0, y + h / 2.0);
    rt.pointer_up(x + w - 1.0, y + h / 2.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.selected_text().is_some_and(|t| t.contains("Grass")), "dragging over the line selected: {:?}", rt.selected_text());
    // A press with the pointer, as a reader does it: the press itself must not drop the selection.
    let button = rt.elements().into_iter().find(|e| e.text.as_deref() == Some("Mark")).expect("the Mark button is on screen");
    let [bx, by, bw, bh] = button.rect;
    rt.pointer_down(bx + bw / 2.0, by + bh / 2.0);
    rt.pointer_up(bx + bw / 2.0, by + bh / 2.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.store.passages(&file).len(), 1, "{}", rt.state.notice);
    assert!(rt.state.notice.starts_with("Marked."), "{}", rt.state.notice);
}

#[test]
fn a_link_to_another_markdown_file_opens_it_and_back_returns() {
    let (_dir, file, mut rt) = sample("link");
    rt.update(|s, tx| s.open_link("other.md", tx));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.name, "other.md");
    assert!(screen(&rt).contains("Second file."));
    press(&mut rt, alt(Key::Left));
    assert_eq!(rt.state.path.as_deref(), Some(file.as_path()));
    rt.update(|s, tx| s.open_link("missing.md", tx));
    assert!(rt.state.notice.contains("not there"), "{}", rt.state.notice);
    rt.update(|s, tx| s.open_link("#plants", tx));
    assert_eq!(rt.state.section, Some(2));
}

#[test]
fn an_edit_is_saved_and_is_there_when_the_file_is_opened_again() {
    let (dir, file, mut rt) = sample("edit");
    press(&mut rt, ctrl('e'));
    assert_eq!(rt.state.mode, Mode::Edit);
    assert!(rt.has_focus(), "the editor did not take the keyboard");
    rt.paste("NEW WORDS ");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.dirty);
    assert!(rt.state.source.contains("NEW WORDS"), "the preview text did not follow the edit");
    assert!(screen(&rt).contains("NEW WORDS"), "the preview did not draw the edit");
    assert!(!fs::read_to_string(&file).unwrap().contains("NEW WORDS"), "the file changed before Save");
    press(&mut rt, ctrl('z'));
    assert!(!rt.state.source.contains("NEW WORDS"), "Undo did not take the words out");
    assert!(!rt.state.dirty);
    press(&mut rt, ctrl('y'));
    assert!(rt.state.source.contains("NEW WORDS"), "Redo did not put the words back");
    press(&mut rt, ctrl('s'));
    assert!(!rt.state.dirty, "{}", rt.state.notice);
    assert!(fs::read_to_string(&file).unwrap().contains("NEW WORDS"), "Save did not write the file");
    drop(rt);
    let again = window(&dir, Some(&file));
    assert!(again.state.source.contains("NEW WORDS"));
    assert!(screen(&again).contains("NEW WORDS"));
}

#[test]
fn enter_in_the_editor_makes_one_new_line() {
    let (_dir, _file, mut rt) = sample("enter");
    press(&mut rt, ctrl('e'));
    let before = rt.state.edit.text.matches('\n').count();
    press(&mut rt, plain(Key::Enter));
    assert_eq!(rt.state.edit.text.matches('\n').count(), before + 1);
}

#[test]
fn a_new_file_is_written_where_the_reader_says() {
    let (dir, _file, mut rt) = sample("new");
    press(&mut rt, ctrl('n'));
    assert_eq!(rt.state.mode, Mode::Edit);
    assert_eq!(rt.state.path, None);
    assert!(rt.state.source.is_empty());
    rt.paste("# Fresh\n");
    rt.frame(1.0 / 60.0);
    press(&mut rt, ctrl('s'));
    assert!(rt.file_dialog().is_some(), "Save on a new file did not ask where to put it");
    let target = dir.join("fresh.md");
    rt.resolve_file_dialog(Some(target.clone())).unwrap();
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(fs::read_to_string(&target).unwrap(), "# Fresh\n");
    assert!(!rt.state.dirty);
    assert_eq!(rt.state.name, "fresh.md");
}

#[test]
fn closing_or_leaving_with_unsaved_changes_asks_first() {
    let (_dir, file, mut rt) = sample("close");
    press(&mut rt, ctrl('e'));
    rt.paste("x");
    rt.frame(1.0 / 60.0);
    rt.update(app::on_close);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.ask, Some(Ask::Unsaved(Next::Close)));
    assert!(screen(&rt).contains("Save your changes?"), "{}", screen(&rt));
    press(&mut rt, plain(Key::Escape));
    assert_eq!(rt.state.ask, None);
    assert!(rt.state.dirty, "Cancel threw the changes away");
    press(&mut rt, ctrl('n'));
    assert_eq!(rt.state.ask, Some(Ask::Unsaved(Next::New)));
    rt.update(|s, tx| s.answer(Some(true), tx));
    assert!(fs::read_to_string(&file).unwrap().starts_with('x'), "Save in the question did not write the file");
    assert_eq!(rt.state.path, None, "after the save the new file did not open");
}

#[test]
fn a_change_from_another_program_is_loaded_or_asked_about() {
    let (_dir, file, mut rt) = sample("outside");
    fs::write(&file, "# Changed outside\n").unwrap();
    fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
    rt.frame(1.5);
    assert!(rt.state.source.contains("Changed outside"), "the new text was not loaded");
    assert!(rt.state.notice.contains("Another program changed"));
    press(&mut rt, ctrl('e'));
    rt.paste("mine ");
    rt.frame(1.0 / 60.0);
    fs::write(&file, "# Changed again\n").unwrap();
    fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(10)).unwrap();
    rt.frame(1.5);
    assert_eq!(rt.state.ask, Some(Ask::ChangedOnDisk));
    assert!(rt.state.source.contains("mine"), "the reader's text was replaced without asking");
    rt.update(|s, tx| s.answer(Some(true), tx));
    assert!(rt.state.source.contains("Changed again"));
    assert!(!rt.state.dirty);
}

#[test]
fn a_file_deleted_while_open_keeps_its_text_and_save_puts_it_back() {
    let (_dir, file, mut rt) = sample("deleted");
    fs::remove_file(&file).unwrap();
    rt.frame(1.5);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.notice.contains("deleted or moved"), "{}", rt.state.notice);
    assert!(screen(&rt).contains("A zebra is here."));
    press(&mut rt, ctrl('s'));
    assert_eq!(fs::read_to_string(&file).unwrap(), SAMPLE);
}

#[test]
fn an_empty_file_opens_and_says_so() {
    let dir = temp("empty");
    let file = dir.join("empty.md");
    fs::write(&file, "").unwrap();
    let rt = window(&dir, Some(&file));
    assert!(screen(&rt).contains("This file is empty."), "{}", screen(&rt));
}

#[test]
fn broken_markdown_still_draws() {
    let dir = temp("broken");
    let file = dir.join("broken.md");
    fs::write(&file, "# Open [link(\n\n| a | b\n|---\n| 1 | 2 | 3 | 4 |\n\n~~~rust\nfn never_closed() {\n\n> quote\n>> deeper\n* [ ] \n1. \n<div><b>not closed\n\n[^1]: note with no use\n\n**bold never ends\n").unwrap();
    let rt = window(&dir, Some(&file));
    assert!(screen(&rt).contains("never_closed"), "{}", screen(&rt));
}

#[test]
fn a_file_that_is_not_utf8_is_read_and_saved_as_utf8_with_the_same_letters() {
    let dir = temp("latin");
    let file = dir.join("latin.md");
    let bytes: Vec<u8> = b"# Caf\xe9\n\nNa\xefve r\xe9sum\xe9.\n".to_vec();
    fs::write(&file, &bytes).unwrap();
    let mut rt = window(&dir, Some(&file));
    assert!(screen(&rt).contains("Café"), "{}", screen(&rt));
    press(&mut rt, ctrl('e'));
    rt.paste("# X\n\n");
    rt.frame(1.0 / 60.0);
    press(&mut rt, ctrl('s'));
    assert_eq!(fs::read_to_string(&file).unwrap(), "# X\n\n# Café\n\nNaïve résumé.\n", "the letters changed on save");
    assert!(rt.state.notice.contains("as UTF-8"), "the reader was not told the encoding changed: {}", rt.state.notice);
}

#[test]
fn a_path_with_spaces_and_arabic_letters_opens() {
    let dir = temp("arabic").join("مجلد العمل two words");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("ملف اختبار.md");
    fs::write(&file, "# مرحبا\n\nنص عربي. And English.\n").unwrap();
    let rt = window(&dir, Some(&file));
    assert_eq!(rt.state.name, "ملف اختبار.md");
    assert!(screen(&rt).contains("And English."), "{}", screen(&rt));
    assert!(rt.state.problem.is_empty(), "{}", rt.state.problem);
}

#[test]
fn a_file_that_is_not_there_says_so_in_plain_words() {
    let dir = temp("missing");
    let rt = window(&dir, Some(&dir.join("nothing.md")));
    assert!(screen(&rt).contains("The file is not there"), "{}", screen(&rt));
}

#[test]
fn the_score_lists_its_deductions_and_a_press_goes_to_the_line() {
    let dir = temp("score");
    let file = dir.join("weak.md");
    fs::write(&file, "## Late heading\n\nSome text.\n\n#### Skipped level\n\nSee [nothing](missing-file.md).\n\n\x60\x60\x60\ncode with no language\n\x60\x60\x60\n").unwrap();
    let mut rt = window(&dir, Some(&file));
    press(&mut rt, plain(Key::Function(8)));
    assert_eq!(rt.state.panel, Panel::Score);
    let score = rt.state.score.clone().expect("a score");
    assert_eq!(score.parts.len(), 4);
    assert_eq!(score.total, score.parts.iter().map(|p| p.score).sum::<u32>());
    let seen = screen(&rt);
    assert!(seen.contains(&score.total.to_string()) && seen.contains("out of 100"), "{seen}");
    let first = score.parts.iter().flat_map(|p| &p.deductions).next().expect("this file has faults");
    assert!(seen.contains(&first.reason), "the reason is not on screen: {}", first.reason);
    let line = first.line;
    rt.update(move |s, tx| s.jump_line(line, tx));
    assert!(rt.state.target.is_some());
}

#[test]
fn without_claude_the_talk_says_so_in_plain_words_and_the_rest_works() {
    let (_dir, _file, mut rt) = sample("noclaude");
    rt.update(|s, _| s.chat.cli = Cli::Missing);
    press(&mut rt, ctrl('k'));
    assert_eq!(rt.state.panel, Panel::Chat);
    rt.paste("What eats?");
    press(&mut rt, plain(Key::Enter));
    let seen = screen(&rt);
    assert!(seen.contains("What eats?"), "the question is not on screen");
    assert!(seen.contains("Claude is not installed on this computer"), "no plain words about the missing program: {seen}");
    assert!(!rt.state.chat.busy);
    press(&mut rt, ctrl('f'));
    assert!(rt.state.find_open, "Find stopped working after the talk failed");
    press(&mut rt, plain(Key::Function(8)));
    assert!(screen(&rt).contains("out of 100"), "the score stopped working after the talk failed");
}

#[test]
fn an_answer_comes_in_pieces_names_its_sections_and_a_press_goes_there() {
    let (_dir, _file, mut rt) = sample("answer");
    press(&mut rt, ctrl('k'));
    rt.update(|s, _| s.expect_reply("What eats?".into()));
    rt.frame(1.0 / 60.0);
    assert!(screen(&rt).contains("Claude writes the answer."));
    rt.update(|s, _| s.chat_event(Event::Delta("The zebra eats. ".into())));
    rt.frame(1.0 / 60.0);
    let part = screen(&rt);
    assert!(part.contains("The zebra eats."), "the first piece is not on screen before the answer ends");
    assert!(!part.contains("Sections used"), "sections are listed before the answer ended");
    assert!(rt.state.chat.busy);
    rt.update(|s, _| {
        s.chat_event(Event::Delta("See [\u{a7} Plants].".into()));
        s.chat_event(Event::Done { text: "The zebra eats. See [\u{a7} Plants].".into(), is_error: false });
    });
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    assert!(!rt.state.chat.busy);
    assert!(screen(&rt).contains("Sections used"), "the answer does not list the sections it used");
    click(&mut rt, "chat-used-1-2");
    assert_eq!(rt.state.section, Some(2), "a press on the named section did not go there");
}

#[test]
fn a_stopped_answer_keeps_its_words_and_says_it_was_stopped() {
    let (_dir, _file, mut rt) = sample("stop");
    press(&mut rt, ctrl('k'));
    rt.update(|s, _| {
        s.expect_reply("Tell me all".into());
        s.chat_event(Event::Delta("Half an ans".into()));
    });
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
    let stop: Vec<[f32; 4]> = rt.elements().iter().filter(|e| e.label.as_deref() == Some("Stop")).map(|e| e.visible).collect();
    assert!(stop.len() == 1 && stop[0][2] > 0.0 && stop[0][3] > 0.0, "no Stop control in view while the answer comes: {stop:?}");
    rt.update(|s, _| s.chat_event(Event::Done { text: String::new(), is_error: true }));
    rt.frame(1.0 / 60.0);
    let seen = screen(&rt);
    assert!(seen.contains("Half an ans") && seen.contains("You stopped this answer."), "{seen}");
    assert!(!rt.state.chat.busy);
}

#[test]
fn a_claude_that_is_signed_out_is_reported_in_plain_words() {
    let (_dir, _file, mut rt) = sample("signedout");
    press(&mut rt, ctrl('k'));
    rt.update(|s, _| {
        s.expect_reply("Hi".into());
        s.chat_event(Event::Done { text: "Invalid API key · Please run /login".into(), is_error: true });
    });
    rt.frame(1.0 / 60.0);
    let seen = screen(&rt);
    assert!(!rt.state.chat.busy);
    assert!(!rt.state.chat.problem.is_empty() && seen.contains(&rt.state.chat.problem), "the problem is not on screen: {seen}");
    assert!(seen.to_lowercase().contains("sign"), "the words do not tell the reader to sign in: {seen}");
}

const TOUR: &str = "[[step The zoo]]\n[[show L1-L3]]\n[[mark L3 \"zebra\" term]]\nThe file is about a zoo.\n[[step What eats]]\n[[zoom L5-L10]]\n[[show L7-L7]]\n[[mark L7 \"zebra eats\" claim]]\n[[note L7 \"Look at the verb\"]]\nThe zebra eats.\n[[step What to remember]]\n[[unzoom]]\n[[show L12-L14]]\nGrass grows.\n";

fn frames(rt: &mut Runtime<App>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

#[test]
fn a_tour_moves_the_view_lights_lines_colours_phrases_zooms_and_steps_both_ways() {
    let (_dir, _file, mut rt) = sample("tour");
    let (first, rest) = TOUR.split_at(TOUR.find("[[step What eats]]").unwrap() + 8);
    let (first, rest) = (first.to_string(), rest.to_string());
    rt.update(|s, _| {
        s.store.settings.voice = false;
        s.expect_reply("Give me a tour of the whole file.".into());
        s.begin_lesson("Tour of zoo.md".into());
        s.chat_event(Event::Delta(first));
    });
    frames(&mut rt, 40);
    assert_eq!(rt.state.panel, Panel::Tour);
    let seen = screen(&rt);
    assert!(seen.contains("The zoo") && seen.contains("The file is about a zoo."), "the first step is not on screen while Claude still writes: {seen}");
    assert!(seen.contains("so far"), "the panel does not say that more steps are coming");
    let l = rt.state.lesson.as_ref().unwrap();
    assert_eq!(l.lit, 0..2, "lines 1 to 3 are not lit");
    assert!(l.paints.iter().any(|p| p.phrase == "zebra" && p.row == 1), "the phrase is not coloured");
    assert!(seen.contains("term"), "the panel does not say what the colour means");
    rt.update(|s, _| {
        s.chat_event(Event::Delta(rest));
        s.chat_event(Event::Done { text: TOUR.into(), is_error: false });
    });
    frames(&mut rt, 4);
    assert_eq!(rt.state.lesson.as_ref().unwrap().tour.steps.len(), 3);
    assert!(screen(&rt).contains("Step 1 of 3"));
    press(&mut rt, plain(Key::Function(7)));
    frames(&mut rt, 20);
    let seen = screen(&rt);
    assert!(seen.contains("What eats") && seen.contains("Step 2 of 3"), "{seen}");
    assert_eq!(rt.state.focus, Some(1), "the step did not fill the view with its section");
    assert!(seen.contains("Look at the verb"), "the note of the step is not on screen");
    assert!(!seen.contains("Grass grows."), "the view still shows another section while zoomed");
    press(&mut rt, plain(Key::Function(7)));
    frames(&mut rt, 20);
    assert_eq!(rt.state.focus, None, "the last step did not go back to the whole file");
    assert_eq!(rt.state.lesson.as_ref().unwrap().step, 2);
    assert_eq!(rt.state.section, Some(2));
    press(&mut rt, plain(Key::Function(7)));
    assert_eq!(rt.state.lesson.as_ref().unwrap().step, 2, "Next went past the last step");
    press(&mut rt, KeyEvent { key: Key::Function(7), mods: Mods { shift: true, ..Mods::default() } });
    frames(&mut rt, 20);
    assert_eq!(rt.state.lesson.as_ref().unwrap().step, 1);
    assert_eq!(rt.state.focus, Some(1), "stepping back did not bring the zoom back");
    press(&mut rt, plain(Key::Escape));
    assert!(rt.state.lesson.is_none(), "Esc did not end the tour");
    assert_eq!(rt.state.focus, None);
}

#[test]
fn the_keys_list_starts_inside_the_window() {
    let (_dir, _file, mut rt) = sample("keys-fit");
    press(&mut rt, plain(Key::Function(1)));
    frames(&mut rt, 30);
    let seen = screen(&rt);
    assert!(seen.contains(app::KEYS[0].1), "the first key of the list is cut off above the window");
    assert!(rt.find("help-scroll").is_some(), "the list of keys cannot scroll");
}

#[test]
fn a_long_notice_wraps_inside_the_window() {
    let (_dir, _file, mut rt) = sample("long-notice");
    rt.update(|s, _| s.notice = "The human voice stopped, so the Windows voice speaks. ".repeat(6));
    frames(&mut rt, 4);
    let all = rt.elements();
    let r = all.iter().find(|e| e.key.as_deref() == Some("notice-text")).expect("the notice is not laid out").rect;
    assert!(r[0] + r[2] <= 1180.0 && r[3] > 30.0, "the notice runs past the window edge on one line: {r:?}");
}

// ---- Every element of Markdown, one test each, on fixtures/every-element.md ----

struct Seen {
    text: String,
    h: f32,
    items: Vec<(String, [f32; 4])>,
}

impl Seen {
    fn rect(&self, word: &str) -> [f32; 4] {
        self.items.iter().find(|(t, _)| t.trim_matches(|c: char| c.is_whitespace() || ('\u{2066}'..='\u{2069}').contains(&c)) == word).unwrap_or_else(|| panic!("no text is exactly {word:?} in:\n{:?}", self.items)).1
    }
    fn left(&self, word: &str) -> f32 {
        self.rect(word)[0]
    }
    fn right(&self, word: &str) -> f32 {
        let r = self.rect(word);
        r[0] + r[2]
    }
}

fn every(name: &str) -> Runtime<App> {
    let dir = temp(name);
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join("every-element.md");
    let mut rt = window(&dir, Some(&file));
    rt.state.setup(std::sync::Arc::new(|| {}));
    rt
}

/// What the window draws inside one block of the file.
fn seen_key(rt: &Runtime<App>, key: &str) -> Seen {
    let all = rt.elements();
    let row = all.iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("the block {key} is not laid out"));
    let r = row.rect;
    let inside = |e: &[f32; 4]| e[0] >= r[0] - 0.5 && e[0] + e[2] <= r[0] + r[2] + 0.5 && e[1] >= r[1] - 0.5 && e[1] + e[3] <= r[1] + r[3] + 0.5;
    let items: Vec<(String, [f32; 4])> = all.iter().filter(|e| inside(&e.rect)).filter_map(|e| e.text.clone().map(|t| (t, e.rect))).collect();
    Seen { text: items.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("\n"), h: r[3], items }
}

/// Goes to the block whose source has these words and reads what is drawn there.
fn row_seen(rt: &mut Runtime<App>, at: &str) -> Seen {
    let found = {
        let s = &rt.state;
        s.rows.iter().find(|r| s.source[r.start..r.end].contains(at)).map(|r| (r.key.clone(), r.line))
    };
    let (key, line) = found.unwrap_or_else(|| panic!("no block of the file has: {at}"));
    rt.update(|s, tx| {
        s.jump_line(line, tx);
    });
    frames(rt, 30);
    seen_key(rt, &key)
}

fn check(name: &str, at: &str, wants: &[&str], nots: &[&str]) -> Seen {
    let mut rt = every(name);
    let seen = row_seen(&mut rt, at);
    for w in wants {
        assert!(seen.text.contains(w), "{w:?} is not drawn. The block shows:\n{}", seen.text);
    }
    for n in nots {
        assert!(!seen.text.contains(n), "the signs {n:?} are drawn as text:\n{}", seen.text);
    }
    seen
}

fn picture_height(rt: &mut Runtime<App>, at: &str) -> f32 {
    let key = {
        let s = &rt.state;
        s.rows.iter().find(|r| s.source[r.start..r.end].contains(at)).map(|r| r.key.clone()).unwrap_or_else(|| panic!("no block of the file has: {at}"))
    };
    row_seen(rt, at);
    // The picture is decoded on another thread: the block must grow by itself, without another jump.
    for _ in 0..150 {
        frames(rt, 2);
        let h = seen_key(rt, &key).h;
        if h > 100.0 {
            return h;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    seen_key(rt, &key).h
}

const PARAGRAPH: &str = "A paragraph with";
const HTML_LINE: &str = "Water is H";

#[test]
fn element_front_matter_is_a_table_of_fields() {
    check("el-front", "title: Every element", &["title", "Every element", "owner", "Gloss tests"], &["---", "title:"]);
}

#[test]
fn element_headings_have_six_levels_and_get_smaller() {
    let mut rt = every("el-headings");
    let mut sizes = Vec::new();
    for (at, words) in [("# Every element in one file", "Every element in one file"), ("## Headings", "Headings"), ("### Third level", "Third level"), ("#### Fourth level", "Fourth level"), ("##### Fifth level", "Fifth level"), ("###### Sixth level", "Sixth level")] {
        let seen = row_seen(&mut rt, at);
        assert!(!seen.text.contains('#'), "the heading signs are drawn: {}", seen.text);
        sizes.push(seen.rect(words)[3]);
    }
    assert!(sizes.windows(2).all(|w| w[0] >= w[1]) && sizes[0] > sizes[2] && sizes[0] > sizes[5], "heading heights are not in order: {sizes:?}");
}

#[test]
fn element_bold_and_slanted_words() {
    check("el-bold", PARAGRAPH, &["bold words", "slanted words"], &["**", "*slanted"]);
}

#[test]
fn element_strikethrough() {
    check("el-strike", PARAGRAPH, &["struck words"], &["~~"]);
}

#[test]
fn element_inline_code() {
    check("el-inline-code", PARAGRAPH, &["inline code"], &["\x60"]);
}

#[test]
fn element_links_and_web_addresses() {
    check("el-links", PARAGRAPH, &["link to the direct file", "https://example.com"], &["](", "direct.md"]);
}

#[test]
fn element_footnote_number_in_the_text() {
    check("el-note-ref", PARAGRAPH, &["[1]"], &["[^first]", "gloss:note"]);
}

#[test]
fn element_footnote_text_at_the_end() {
    check("el-note-def", "[^first]: The", &["1.", "The footnote words."], &["[^first]"]);
}

#[test]
fn element_footnote_number_goes_to_its_note() {
    let mut rt = every("el-note-jump");
    assert!(!screen(&rt).contains("The footnote words."), "the note is on screen before the press");
    rt.update(|s, tx| s.open_link("gloss:note/1", tx));
    // The note must still be in view after the pictures above it load and take their room.
    for _ in 0..40 {
        frames(&mut rt, 2);
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    assert!(screen(&rt).contains("The footnote words."), "{}", screen(&rt));
}

#[test]
fn element_bullet_list_with_nested_lists() {
    let seen = check("el-bullets", "- bullet one", &["bullet one", "bullet two", "nested bullet", "nested twice"], &["- bullet", "- nested"]);
    assert!(seen.left("nested twice") > seen.left("nested bullet") && seen.left("nested bullet") > seen.left("bullet two"), "nested items are not moved in: {:?}", seen.items);
}

#[test]
fn element_numbered_list() {
    let seen = check("el-numbers", "1. first step", &["first step", "second step", "step inside a step", "2."], &["1. first"]);
    assert!(seen.left("step inside a step") > seen.left("second step"), "{:?}", seen.items);
}

#[test]
fn element_task_list() {
    check("el-tasks", "- [x] task", &["task that is done", "task that is open"], &["[x]", "[ ]"]);
}

#[test]
fn element_table_with_left_centre_and_right_columns() {
    let s = check("el-table", "| Left name", &["Left name", "Centre count", "Right price", "apple", "pear", "12", "10.80"], &["|", ":--", "--:"]);
    // Each cell fills its column, so the place of the words inside it (left, centre, right) is not in
    // what a test can read. The columns are; the alignment is in the screenshot of this fixture.
    assert!(s.left("apple") < s.left("3") && s.left("3") < s.left("1.20"), "the cells are not in three columns: {:?}", s.items);
    for (a, b) in [("Left name", "pear"), ("Centre count", "12"), ("Right price", "10.80")] {
        assert!((s.left(a) - s.left(b)).abs() < 1.0 && (s.right(a) - s.right(b)).abs() < 1.0, "the column of {a} is not lined up: {:?}", s.items);
    }
    assert!(s.rect("pear")[1] > s.rect("apple")[1] && s.rect("apple")[1] > s.rect("Left name")[1], "the rows are not below each other: {:?}", s.items);
}

#[test]
fn element_code_block() {
    check("el-code", "fn main() {", &["total"], &["\x60\x60\x60"]);
}

#[test]
fn element_quote() {
    check("el-quote", "> A quoted line.", &["A quoted line."], &["> A"]);
}

#[test]
fn element_alert() {
    let seen = check("el-alert", "[!WARNING]", &["The alert words."], &["[!"]);
    assert!(seen.text.to_lowercase().contains("warning"), "the alert does not show its name: {}", seen.text);
}

#[test]
fn element_rule() {
    let mut rt = every("el-rule");
    row_seen(&mut rt, "Words above the rule.");
    let key = {
        let s = &rt.state;
        s.rows.iter().skip(2).find(|r| s.source[r.start..r.end].trim() == "---").map(|r| r.key.clone()).expect("the rule is not a block of its own")
    };
    let seen = seen_key(&rt, &key);
    assert!(seen.h > 0.0 && !seen.text.contains("---"), "the rule is not drawn as a line: h={} text={}", seen.h, seen.text);
}

#[test]
fn element_local_picture() {
    let mut rt = every("el-picture");
    let h = picture_height(&mut rt, "![local picture]");
    assert!(h > 100.0, "the picture is not drawn: its block is {h} high");
    assert!(!row_seen(&mut rt, "![local picture]").text.contains("!["));
}

#[test]
fn element_web_picture_is_drawn_from_the_file_windows_fetched() {
    let dir = temp("el-web-picture");
    let url = format!("https://gloss.invalid/test-{}.png", std::process::id());
    let cached = gloss::web::file_for(&url);
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join("picture.png"), &cached).unwrap();
    let file = dir.join("web.md");
    fs::write(&file, format!("# Web\n\n![web picture]({url})\n")).unwrap();
    let mut rt = window(&dir, Some(&file));
    rt.state.setup(std::sync::Arc::new(|| {}));
    let h = picture_height(&mut rt, "![web picture]");
    let _ = fs::remove_file(&cached);
    assert!(h > 100.0, "the web picture is not drawn: its block is {h} high");
}

#[test]
#[ignore = "uses the network: run by hand with --ignored"]
fn windows_fetches_a_web_picture_to_a_file() {
    let dir = temp("fetch");
    let to = dir.join("logo.png");
    assert!(gloss::web::fetch("https://www.rust-lang.org/logos/rust-logo-128x128.png", &to), "the download did not work");
    assert_eq!(&fs::read(&to).unwrap()[..4], b"\x89PNG");
}

#[test]
fn element_marked_text() {
    let mut rt = every("el-marked");
    let seen = row_seen(&mut rt, "==marked text==");
    assert!(seen.text.contains("marked text") && !seen.text.contains("=="), "{}", seen.text);
    let row = rt.state.rows.iter().find(|r| r.marked == ["marked text"]);
    assert!(row.is_some(), "the block does not list its marked words");
}

#[test]
fn element_small_low_and_high_letters() {
    check("el-sub-sup", HTML_LINE, &["H₂O", "m²"], &["<sub>", "<sup>"]);
}

#[test]
fn element_keyboard_key() {
    check("el-kbd", HTML_LINE, &["Ctrl"], &["<kbd>", "</kbd>"]);
}

#[test]
fn element_emoji_code() {
    check("el-emoji", HTML_LINE, &["🎉"], &[":tada:"]);
}

#[test]
fn element_definition_list() {
    check("el-def-term", "Gloss\n", &["Gloss"], &[]);
    check("el-def", ": A note in the margin.", &["A note in the margin."], &[": A note"]);
}

#[test]
fn element_details() {
    check("el-details", "<summary>", &["Summary line", "Words inside the details."], &["<details>", "<summary>", "</details>"]);
}

#[test]
fn element_other_html_is_shown_as_source() {
    check("el-html", "<table><tr>", &["raw html cell", "td"], &[]);
}

#[test]
fn with_no_file_the_page_offers_open_and_new_and_the_file_buttons_are_off() {
    let dir = temp("no-file");
    let mut rt = window(&dir, None);
    let seen = screen(&rt);
    assert!(seen.contains("No file is open") && seen.contains("Open a file") && seen.contains("New file"), "{seen}");
    // Nothing is said about a file that is not there.
    assert!(!seen.contains("No headings in this file") && !seen.contains("0 words"), "{seen}");
    // A press on a button that needs a file does nothing.
    for label in ["Score", "Ask Claude", "Explain file", "Find", "PDF"] {
        let button = rt.elements().into_iter().find(|e| e.text.as_deref() == Some(label)).unwrap_or_else(|| panic!("no {label} button"));
        let [x, y, w, h] = button.rect;
        rt.pointer_down(x + w / 2.0, y + h / 2.0);
        rt.pointer_up(x + w / 2.0, y + h / 2.0);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.state.panel, Panel::None, "{label} opened a panel with no file");
        assert!(!rt.state.find_open, "{label} opened the find bar with no file");
        assert!(rt.file_dialog().is_none(), "{label} asked for a file name with no file");
    }
    let open = rt.elements().into_iter().find(|e| e.text.as_deref() == Some("Open a file")).unwrap();
    let [x, y, w, h] = open.rect;
    rt.pointer_down(x + w / 2.0, y + h / 2.0);
    rt.pointer_up(x + w / 2.0, y + h / 2.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.file_dialog().is_some(), "Open a file did not ask which file");
    let file = dir.join("zoo.md");
    fs::write(&file, SAMPLE).unwrap();
    rt.resolve_file_dialog(Some(file)).unwrap();
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.name, "zoo.md");
    assert!(!rt.state.no_file());
    press(&mut rt, plain(Key::Function(8)));
    assert_eq!(rt.state.panel, Panel::Score, "with a file open the Score key must work again");
}

#[test]
fn with_no_file_the_new_file_button_starts_a_file() {
    let dir = temp("no-file-new");
    let mut rt = window(&dir, None);
    let new = rt.elements().into_iter().find(|e| e.text.as_deref() == Some("New file")).expect("the New file button");
    let [x, y, w, h] = new.rect;
    rt.pointer_down(x + w / 2.0, y + h / 2.0);
    rt.pointer_up(x + w / 2.0, y + h / 2.0);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.mode, Mode::Edit);
    assert!(!rt.state.no_file());
}

/// The toolbar buttons that are cut off or missing in a window this wide, and whether they sit under the band.
fn toolbar_cut(width: f32, edit: bool, outline: bool) -> (Vec<&'static str>, bool) {
    let dir = temp(&format!("toolbar-{width}-{edit}-{outline}"));
    let file = dir.join("zoo.md");
    fs::write(&file, SAMPLE).unwrap();
    let state = App::with_store(Some(file), Store::open(dir.join("store")));
    let mut rt = Runtime::new(state, ui::view, (width, app::MIN_SIZE.1), Env::new(true, 1.0));
    rt.poll = Some(app::poll);
    rt.on_key = Some(app::on_key);
    rt.frame(0.0);
    if edit {
        press(&mut rt, ctrl('e'));
    }
    if !outline {
        press(&mut rt, ctrl('b'));
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
    }
    let all = rt.elements();
    let labels = ["Find", "One section", "Mark", if edit { "Read" } else { "Edit" }, "Save", "Score", "Explain file", "Explain section", "Ask Claude", "PDF", "Keys"];
    let cut = labels
        .into_iter()
        .filter(|label| match all.iter().find(|e| e.text.as_deref() == Some(*label)) {
            Some(e) => e.rect[0] < 0.0 || e.rect[0] + e.rect[2] > width + 0.5 || e.visible[2] + 0.5 < e.rect[2] || e.visible[3] + 0.5 < e.rect[3],
            None => true,
        })
        .collect();
    (cut, rt.find("tools-wrapped").is_some())
}

#[test]
fn no_toolbar_button_is_cut_at_any_window_width() {
    // Every 40 points from the smallest window up, and one point each side of the widths where the rows change.
    let mut widths: Vec<f32> = (0..=22).map(|i| app::MIN_SIZE.0 + i as f32 * 40.0).collect();
    for edge in [app::TWO_ROWS, app::ONE_LINE] {
        // The outline is 280 points wide when it shows; its button takes room in the band when it does not.
        for beside in [app::OUTLINE_BUTTON, 280.0] {
            widths.extend([edge + beside - 1.0, edge + beside, edge + beside + 1.0]);
        }
    }
    let mut under_the_band = Vec::new();
    for width in widths.into_iter().filter(|w| *w >= app::MIN_SIZE.0) {
        for outline in [true, false] {
            let (cut, wrapped) = toolbar_cut(width, true, outline);
            assert!(cut.is_empty(), "at width {width} (outline {outline}, under the band {wrapped}) these are cut: {cut:?}");
            if wrapped && outline {
                under_the_band.push(width);
            }
        }
    }
    assert!(under_the_band.contains(&app::MIN_SIZE.0), "the smallest window should have the buttons under the band");
    // The window the proof pictures use (1560 pixels at 125 percent) had one line before; it must keep it.
    let (cut, wrapped) = toolbar_cut(1248.0, true, true);
    assert!(cut.is_empty() && !wrapped, "at 1248 points: cut {cut:?}, under the band {wrapped}");
    let (cut, wrapped) = toolbar_cut(app::START_SIZE.0, false, true);
    assert!(cut.is_empty() && !wrapped, "the window a first start gets should have the buttons in one line; cut {cut:?}, under the band up to {:?}", under_the_band.iter().cloned().fold(0.0, f32::max));
}

#[test]
fn a_table_wider_than_the_text_column_is_not_cut_at_its_edge() {
    let dir = temp("wide-table");
    let file = dir.join("wide.md");
    let head: Vec<String> = (1..=12).map(|n| format!("Unbreakableheading{n}")).collect();
    let cells: Vec<String> = (1..=12).map(|n| format!("cell{n}")).collect();
    fs::write(&file, format!("# Wide\n\n| {} |\n|{}\n| {} |\n\nAfter the table.\n", head.join(" | "), "---|".repeat(12), cells.join(" | "))).unwrap();
    let mut rt = window(&dir, Some(&file));
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    let all = rt.elements();
    let column = all.iter().find(|e| e.key.as_deref() == Some("doc-rows")).expect("the text column is not laid out");
    let edge = column.rect[0] + column.rect[2];
    let words: Vec<_> = all.iter().filter(|e| e.text.as_deref().is_some_and(|t| t.starts_with("Unbreakableheading") || t.starts_with("cell"))).collect();
    assert!(words.iter().any(|e| e.visible[2] > 0.0), "no word of the table shows");
    // The table has more columns than fit. The last one is out of sight at first ...
    let last = words.iter().find(|e| e.text.as_deref() == Some("cell12")).expect("the last cell is not laid out");
    assert!(last.rect[0] > edge && last.visible[2] <= 0.0, "the table fits; this test needs one that does not: {:?}", last.rect);
    // ... and the table has a frame of its own, inside the text column, that scrolls sideways to it.
    let frame = all.iter().find(|e| e.key.as_deref() == Some("scroll") && e.rect[1] < last.rect[1] + 1.0 && e.rect[1] + e.rect[3] > last.rect[1]).expect("the table has no frame that scrolls sideways: its last columns cannot be reached");
    assert!(frame.rect[0] + frame.rect[2] <= edge + 1.0, "the table's frame is wider than the text column: {:?}", frame.rect);
    // A sideways turn of the wheel over the table, as a trackpad or a tilted wheel gives.
    let (x, y) = (frame.rect[0] + 40.0, last.rect[1] + 4.0);
    let shows = |rt: &Runtime<App>| rt.elements().iter().find(|e| e.text.as_deref() == Some("cell12")).is_some_and(|e| e.visible[2] > 0.0);
    for dx in [-600.0, 600.0] {
        for _ in 0..12 {
            if shows(&rt) {
                break;
            }
            rt.wheel_xy(x, y, dx, 0.0);
            for _ in 0..20 {
                rt.frame(1.0 / 60.0);
            }
        }
    }
    let all = rt.elements();
    let last = all.iter().find(|e| e.text.as_deref() == Some("cell12")).unwrap();
    assert!(last.visible[2] > 0.0 && last.visible[0] + last.visible[2] <= edge + 1.0, "after scrolling the table to its end the last cell does not show inside the column: {:?}", last.visible);
}

#[test]
fn the_voice_is_off_message_goes_away_on_the_next_step_and_at_the_end() {
    let (_dir, _file, mut rt) = sample("tour-notice");
    rt.update(|s, _| {
        s.store.settings.voice = false;
        s.expect_reply("Give me a tour of the whole file.".into());
        s.begin_lesson("Tour of zoo.md".into());
        s.chat_event(Event::Delta(TOUR.into()));
        s.chat_event(Event::Done { text: TOUR.into(), is_error: false });
    });
    frames(&mut rt, 20);
    rt.update(|s, _| s.say_again());
    frames(&mut rt, 4);
    assert!(screen(&rt).contains("The voice is off"), "Say it again with the voice off says nothing to the reader");
    press(&mut rt, plain(Key::Function(7)));
    frames(&mut rt, 30);
    assert!(screen(&rt).contains("Step 2 of 3"));
    assert!(!screen(&rt).contains("The voice is off"), "the message about the voice is still there on the next step");
    rt.update(|s, _| s.say_again());
    frames(&mut rt, 4);
    assert!(screen(&rt).contains("The voice is off"));
    rt.update(|s, _| s.end_lesson());
    frames(&mut rt, 30);
    assert!(!screen(&rt).contains("The voice is off"), "the message about the voice is still there after the tour ended");
}

#[test]
fn try_again_asks_the_failed_question_once_more() {
    let (_dir, _file, mut rt) = sample("tryagain");
    press(&mut rt, ctrl('k'));
    rt.update(|s, _| {
        // A program that is not there: the second try fails at once, so no real Claude is started by this test.
        s.chat.cli = Cli::At(PathBuf::from("no-such-folder/claude.exe"));
        s.expect_reply("What eats?".into());
        s.chat_event(Event::Done { text: "Not logged in · Please run /login".into(), is_error: true });
    });
    rt.frame(1.0 / 60.0);
    let seen = screen(&rt);
    assert!(seen.contains("Claude is signed out.") && seen.contains("press Try again"), "the signed-out words are not on screen: {seen}");
    assert!(rt.find("chat-try-again").is_some(), "the message tells the reader to press Try again, and there is no such button");
    click(&mut rt, "chat-try-again");
    let seen = screen(&rt);
    assert!(seen.contains("Gloss could not start Claude"), "Try again did not put the question to Claude again: {seen}");
    assert_eq!(rt.state.chat.turns.iter().filter(|t| t.text == "What eats?").count(), 1, "the question is in the talk twice");
    assert!(!rt.state.chat.busy);
}

fn long_file(dir: &Path) -> PathBuf {
    let file = dir.join("long.md");
    let text: String = (0..300).map(|i| format!("Paragraph {i} has some words in it to read.\n\n")).collect();
    fs::write(&file, text).unwrap();
    file
}

#[test]
fn the_line_option_opens_the_file_at_that_line() {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(app::parse_args(&args(&["--line", "14", "zoo.md"])), (Some(PathBuf::from("zoo.md")), Some(14)));
    assert_eq!(app::parse_args(&args(&["zoo.md", "--line", "7"])), (Some(PathBuf::from("zoo.md")), Some(7)));
    assert_eq!(app::parse_args(&args(&["zoo.md"])), (Some(PathBuf::from("zoo.md")), None));
    assert_eq!(app::parse_args(&args(&["--line", "zoo.md"])), (Some(PathBuf::from("zoo.md")), None));
    let dir = temp("line");
    let file = dir.join("zoo.md");
    fs::write(&file, SAMPLE).unwrap();
    let mut state = App::with_store(Some(file), Store::open(dir.join("store")));
    state.start_line = Some(14);
    let mut rt = Runtime::new(state, ui::view, (1180.0, 820.0), Env::new(true, 1.0));
    rt.poll = Some(app::poll);
    rt.on_key = Some(app::on_key);
    rt.frame(0.0);
    frames(&mut rt, 4);
    let row = rt.state.target.expect("the line asked for is not lit");
    assert_eq!(rt.state.rows[row].line, 14, "line 14 holds: Grass grows.");
    assert_eq!(rt.state.start_line, None);
}

#[test]
fn the_outline_says_how_long_the_file_takes_to_read() {
    let (_dir, _file, rt) = sample("minutes");
    assert!(screen(&rt).contains("about 1 min to read"), "{}", screen(&rt));
    let dir = temp("minutes-long");
    let rt = window(&dir, Some(&long_file(&dir)));
    assert_eq!(rt.state.doc.word_count, 2700);
    assert_eq!(rt.state.minutes(), 14, "2700 words at 200 a minute");
    assert!(screen(&rt).contains("about 14 min to read"), "{}", screen(&rt));
}

#[test]
fn forward_goes_again_to_the_file_the_reader_went_back_from() {
    let (_dir, _file, mut rt) = sample("forward");
    press(&mut rt, alt(Key::Right));
    assert!(rt.state.notice.contains("no later file"), "{}", rt.state.notice);
    rt.update(|s, tx| s.open_link("other.md", tx));
    frames(&mut rt, 4);
    assert_eq!(rt.state.name, "other.md");
    press(&mut rt, alt(Key::Left));
    assert_eq!(rt.state.name, "zoo.md");
    press(&mut rt, alt(Key::Right));
    assert_eq!(rt.state.name, "other.md");
    press(&mut rt, alt(Key::Left));
    assert_eq!(rt.state.name, "zoo.md");
    assert_eq!(rt.state.forward.len(), 1);
    rt.update(|s, tx| s.open_link("other.md", tx));
    frames(&mut rt, 4);
    assert!(rt.state.forward.is_empty(), "a new link starts a new way forward");
}

#[test]
fn a_file_opens_again_where_the_reader_left_it() {
    let dir = temp("place");
    let file = long_file(&dir);
    let other = dir.join("other.md");
    fs::write(&other, "# Other\n\nSecond file.\n").unwrap();
    let mut rt = window(&dir, Some(&file));
    assert_eq!(rt.state.top_line, 1);
    rt.update(|s, tx| s.jump_line(401, tx));
    frames(&mut rt, 30);
    let left_at = rt.state.top_line;
    assert!((380..=401).contains(&left_at), "the view is near line 401, top line {left_at}");
    let to = other.clone();
    rt.update(move |s, tx| s.leave(Next::Go(to, false), tx));
    frames(&mut rt, 30);
    assert_eq!(rt.state.name, "other.md");
    assert_eq!(rt.state.top_line, 1);
    let to = file.clone();
    rt.update(move |s, tx| s.leave(Next::Go(to, false), tx));
    frames(&mut rt, 30);
    let again = rt.state.top_line;
    assert!(again.abs_diff(left_at) <= 4, "left at line {left_at}, opened again at line {again}");
    assert_eq!(rt.state.target, None, "no row is lit: the reader did not jump");
    // The place is on disk: a new window on the same file starts there too.
    rt.update(app::on_quit);
    let mut rt = window(&dir, Some(&file));
    frames(&mut rt, 30);
    assert!(rt.state.top_line.abs_diff(left_at) <= 4, "a new window opened at line {}, the reader left at {left_at}", rt.state.top_line);
}

#[test]
fn f9_changes_the_colours_and_the_choice_is_kept() {
    use gloss::core::store::Theme;
    let (dir, _file, mut rt) = sample("theme");
    assert_eq!(rt.state.store.settings.theme, Theme::System);
    press(&mut rt, plain(Key::Function(9)));
    assert_eq!(rt.state.store.settings.theme, Theme::Light);
    assert!(screen(&rt).contains("Colours: light."), "{}", screen(&rt));
    assert_eq!(Store::open(dir.join("store")).settings.theme, Theme::Light);
    press(&mut rt, plain(Key::Function(9)));
    assert_eq!(rt.state.store.settings.theme, Theme::Dark);
    press(&mut rt, plain(Key::Function(9)));
    assert_eq!(rt.state.store.settings.theme, Theme::System);
}

fn width_of(rt: &Runtime<App>, key: &str) -> f32 {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("nothing on screen has the key {key}")).rect[2]
}

#[test]
fn the_text_column_gets_wider_and_narrower() {
    let dir = temp("width");
    let mut rt = window(&dir, Some(&long_file(&dir)));
    let normal = width_of(&rt, "doc-rows");
    press(&mut rt, ctrl('['));
    press(&mut rt, ctrl('['));
    frames(&mut rt, 4);
    let narrow = width_of(&rt, "doc-rows");
    assert!(narrow < normal - 100.0, "normal {normal}, two steps narrower {narrow}");
    assert!(screen(&rt).contains("Column width 80%."), "{}", screen(&rt));
    press(&mut rt, ctrl(']'));
    press(&mut rt, ctrl(']'));
    frames(&mut rt, 90);
    assert!((width_of(&rt, "doc-rows") - normal).abs() < 1.0, "back at the normal width {normal}: {}", width_of(&rt, "doc-rows"));
    assert_eq!(Store::open(dir.join("store")).settings.width, 1.0);
}

#[test]
fn f11_asks_for_full_screen_and_again_for_a_window() {
    // The headless window has no screen to fill: this holds the key and the notice. The real window is proof/10.
    let (_dir, _file, mut rt) = sample("full");
    press(&mut rt, plain(Key::Function(11)));
    assert!(rt.state.full_screen);
    assert!(screen(&rt).contains("Full screen. Press F11"), "{}", screen(&rt));
    press(&mut rt, plain(Key::Function(11)));
    assert!(!rt.state.full_screen);
}

#[test]
fn with_no_file_open_the_files_opened_before_are_one_press_away() {
    let dir = temp("recent");
    let file = dir.join("zoo.md");
    fs::write(&file, SAMPLE).unwrap();
    let gone = dir.join("gone.md");
    fs::write(&gone, "x").unwrap();
    let mut store = Store::open(dir.join("store"));
    store.note_recent(&file);
    store.note_recent(&gone);
    store.save_settings().unwrap();
    fs::remove_file(&gone).unwrap();
    let mut rt = window(&dir, None);
    let seen = screen(&rt);
    assert!(seen.contains("Files you opened before") && seen.contains("zoo.md"), "{seen}");
    assert!(!seen.contains("gone.md"), "a file that is no longer on disk is listed: {seen}");
    click(&mut rt, "recent-0");
    assert_eq!(rt.state.name, "zoo.md");
    assert!(rt.state.problem.is_empty());
}

#[test]
fn a_file_dropped_on_the_window_opens() {
    let (dir, _file, mut rt) = sample("drop");
    rt.drop_files(vec![dir.join("other.md")], None);
    frames(&mut rt, 4);
    assert_eq!(rt.state.name, "other.md");
    rt.drop_files(vec![dir.clone()], None);
    frames(&mut rt, 4);
    assert_eq!(rt.state.name, "other.md");
    assert!(rt.state.notice.contains("not a folder"), "{}", rt.state.notice);
}

fn ctrl_shift(c: char) -> KeyEvent {
    KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, shift: true, ..Mods::default() } }
}

fn type_in(rt: &mut Runtime<App>, words: &str) {
    rt.paste(words);
    frames(rt, 4);
}

#[test]
fn the_command_list_finds_a_command_by_its_words_and_enter_runs_it() {
    use gloss::core::store::Theme;
    let (_dir, _file, mut rt) = sample("palette");
    press(&mut rt, ctrl_shift('p'));
    assert!(rt.state.palette.is_some());
    let seen = screen(&rt);
    assert!(seen.contains("Find in this file") && seen.contains("Ctrl+F"), "{seen}");
    assert_eq!(rt.state.palette_list().len(), app::COMMANDS.len(), "with nothing typed every command is listed");
    press(&mut rt, plain(Key::Down));
    assert_eq!(rt.state.palette.as_ref().unwrap().pick, 1);
    press(&mut rt, plain(Key::Up));
    press(&mut rt, plain(Key::Up));
    assert_eq!(rt.state.palette.as_ref().unwrap().pick, app::COMMANDS.len() - 1, "Up from the first goes to the last");
    type_in(&mut rt, "colours change");
    assert_eq!(rt.state.palette_list().len(), 1, "{:?}", rt.state.palette_list());
    assert_eq!(rt.state.palette.as_ref().unwrap().pick, 0);
    press(&mut rt, plain(Key::Enter));
    assert!(rt.state.palette.is_none(), "the list closes when a command runs");
    assert_eq!(rt.state.store.settings.theme, Theme::Light);
    // A press on a row runs it too.
    press(&mut rt, ctrl_shift('p'));
    type_in(&mut rt, "score");
    click(&mut rt, "cmd-0");
    assert_eq!(rt.state.panel, Panel::Score);
    // Words no command has.
    press(&mut rt, ctrl_shift('p'));
    type_in(&mut rt, "zzzz");
    assert!(screen(&rt).contains("No command has these words."), "{}", screen(&rt));
    press(&mut rt, plain(Key::Enter));
    press(&mut rt, ctrl_shift('p'));
    press(&mut rt, plain(Key::Escape));
    assert!(rt.state.palette.is_none());
}

#[test]
fn the_command_list_opens_a_file_opened_before() {
    let (_dir, _file, mut rt) = sample("palette-recent");
    rt.update(|s, tx| s.open_link("other.md", tx));
    frames(&mut rt, 4);
    assert_eq!(rt.state.name, "other.md");
    press(&mut rt, ctrl_shift('p'));
    type_in(&mut rt, "again zoo");
    assert_eq!(rt.state.palette_list().len(), 1, "{:?}", rt.state.palette_list());
    press(&mut rt, plain(Key::Enter));
    assert_eq!(rt.state.name, "zoo.md");
}

#[test]
fn every_command_of_the_list_has_its_own_name_and_a_key_that_help_lists() {
    let mut names: Vec<&str> = app::COMMANDS.iter().map(|c| c.0).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), app::COMMANDS.len(), "two commands have the same name");
    for (name, key, _) in app::COMMANDS {
        assert!(app::KEYS.iter().any(|(k, _)| k == key || k.split(" or ").any(|part| part == *key)), "the key {key} of the command {name} is not in the Keys list");
    }
}

#[test]
fn the_file_is_saved_as_an_html_page() {
    let (dir, _file, mut rt) = sample("html");
    let out = dir.join("page");
    let to = out.clone();
    rt.update(move |s, _tx| {
        assert!(s.write_html(&to));
    });
    frames(&mut rt, 4);
    let html = fs::read_to_string(dir.join("page.html")).expect("no page.html was written");
    assert!(html.contains("<title>zoo</title>") && html.contains("<h2>") && html.contains("Grass grows.") && html.contains("<a href=\"other.md\">"), "{html}");
    assert!(screen(&rt).contains("HTML page saved: page.html"), "{}", screen(&rt));
    // The command line way writes the same page.
    let cli = dir.join("cli.html");
    app::run_html(&dir.join("zoo.md"), &cli).unwrap();
    let from_cli = fs::read_to_string(&cli).unwrap();
    assert!(from_cli.contains("Grass grows.") && from_cli.contains("<base href=\"file:///"), "{from_cli}");
    assert!(app::run_html(&dir.join("missing.md"), &cli).is_err());
}

#[test]
fn a_code_block_has_a_copy_button_that_copies_the_code() {
    let mut rt = every("copy");
    let clip = rune::clipboard::memory();
    rt.use_clipboard(&clip);
    let key = {
        let s = &rt.state;
        let r = s.rows.iter().find(|r| s.source[r.start..r.end].starts_with("```")).expect("the fixture has no code block");
        let line = r.line;
        let key = format!("copy-{}-0", r.key);
        rt.update(|s, tx| s.jump_line(line, tx));
        key
    };
    frames(&mut rt, 30);
    click(&mut rt, &key);
    assert!(screen(&rt).contains("Code copied."), "{}", screen(&rt));
    let copied = clip.text().map(|t| t.to_string()).unwrap_or_default();
    assert!(copied.contains("fn main()"), "the clipboard holds: {copied:?}");
}

fn select(rt: &mut Runtime<App>, words: &str) {
    let at = rt.state.edit.text.find(words).unwrap_or_else(|| panic!("the editor has no: {words}"));
    let end = at + words.len();
    rt.update(move |s, _tx| s.edit.set_selection(at, end));
    frames(rt, 2);
}

#[test]
fn while_editing_the_format_keys_put_marks_around_the_selected_words() {
    let (_dir, _file, mut rt) = sample("format");
    press(&mut rt, ctrl('e'));
    assert_eq!(rt.state.mode, Mode::Edit);
    select(&mut rt, "zebra");
    press(&mut rt, ctrl('b'));
    assert!(rt.state.edit.text.contains("A **zebra** is here."), "{}", rt.state.edit.text);
    assert!(rt.state.dirty);
    assert!(rt.state.sidebar.is_open(), "Ctrl+B is bold while editing, the outline stays");
    press(&mut rt, ctrl('b'));
    assert!(rt.state.edit.text.contains("A zebra is here."), "the same key takes the marks away: {}", rt.state.edit.text);
    select(&mut rt, "eats");
    press(&mut rt, ctrl('i'));
    assert!(rt.state.edit.text.contains("The zebra *eats*."), "{}", rt.state.edit.text);
    press(&mut rt, ctrl('z'));
    assert!(rt.state.edit.text.contains("The zebra eats."), "one Undo takes the italic away: {}", rt.state.edit.text);
    select(&mut rt, "oak");
    press(&mut rt, ctrl('l'));
    assert!(rt.state.edit.text.contains("An [oak]()."), "{}", rt.state.edit.text);
    let (a, b) = rt.state.edit.range();
    assert_eq!((a, &rt.state.edit.text[a - 1..a + 1]), (b, "()"), "the caret waits where the address goes");
    select(&mut rt, "Grass");
    press(&mut rt, ctrl('2'));
    assert!(rt.state.edit.text.contains("\n## Grass grows.\n"), "{}", rt.state.edit.text);
    assert!(rt.state.doc.headings.iter().any(|h| h.text == "Grass grows."), "the result beside the editor has the new heading");
    select(&mut rt, "Grass");
    press(&mut rt, ctrl('3'));
    assert!(rt.state.edit.text.contains("\n### Grass grows.\n"), "{}", rt.state.edit.text);
    select(&mut rt, "Grass");
    press(&mut rt, ctrl('3'));
    assert!(rt.state.edit.text.contains("\nGrass grows.\n"), "the same level again makes a plain line: {}", rt.state.edit.text);
    // While reading, Ctrl+B is the outline.
    press(&mut rt, ctrl('e'));
    press(&mut rt, ctrl('b'));
    assert!(!rt.state.sidebar.is_open());
}

#[test]
fn replace_changes_one_match_then_all_and_one_undo_brings_them_back() {
    let (_dir, _file, mut rt) = sample("replace");
    press(&mut rt, ctrl('r'));
    assert!(!rt.state.find_open && rt.state.notice.contains("while you edit"), "{}", rt.state.notice);
    press(&mut rt, ctrl('e'));
    press(&mut rt, ctrl('r'));
    assert!(rt.state.find_open);
    type_in(&mut rt, "ZEBRA");
    assert_eq!(rt.state.hits.len(), 3);
    click(&mut rt, "replace-field");
    type_in(&mut rt, "horse");
    assert_eq!(rt.state.replace.text, "horse");
    assert_eq!(rt.state.find.text, "ZEBRA", "the words typed for Replace did not go into Find");
    click(&mut rt, "replace-one");
    let count = |rt: &Runtime<App>, w: &str| rt.state.edit.text.matches(w).count();
    assert_eq!((count(&rt, "zebra"), count(&rt, "horse")), (2, 1), "{}", rt.state.edit.text);
    assert!(rt.state.edit.text.contains("A horse is here."), "the first match after the caret is the one changed");
    assert_eq!(rt.state.edit.selected(), "zebra", "the next match is selected");
    assert!(screen(&rt).contains("Replaced 1. 2 more in the file."), "{}", screen(&rt));
    click(&mut rt, "replace-all");
    assert_eq!((count(&rt, "zebra"), count(&rt, "horse")), (0, 3), "{}", rt.state.edit.text);
    assert!(rt.state.source.contains("two horse"), "the result beside the editor has the new words");
    assert!(screen(&rt).contains("Replaced 2."), "{}", screen(&rt));
    press(&mut rt, ctrl('z'));
    assert_eq!((count(&rt, "zebra"), count(&rt, "horse")), (2, 1), "one Undo brings back all that Replace all changed");
    click(&mut rt, "replace-all");
    click(&mut rt, "replace-all");
    assert!(screen(&rt).contains("No match to replace."), "{}", screen(&rt));
    assert_eq!(app::find_ci("Ünï ÜNÏ", "ünï", 1), Some((6, 11)), "letters outside ASCII match whatever their case");
}

#[test]
fn while_editing_the_result_follows_the_caret() {
    let dir = temp("sync");
    let mut rt = window(&dir, Some(&long_file(&dir)));
    press(&mut rt, ctrl('e'));
    frames(&mut rt, 10);
    assert_eq!(rt.state.top_line, 1, "opening the editor does not move the result");
    let at = rt.state.edit.text.find("Paragraph 200 ").unwrap();
    rt.update(move |s, _tx| s.edit.set_caret(at));
    frames(&mut rt, 30);
    let top = rt.state.top_line;
    assert!((380..=401).contains(&top), "the caret is on line 401, the result shows from line {top}");
}

#[test]
fn a_section_folds_down_to_its_heading_and_opens_again() {
    let (_dir, _file, mut rt) = sample("fold");
    let all = rt.state.rows.len();
    assert_eq!(rt.state.drawn(), all);
    rt.update(|s, tx| s.jump(1, tx));
    frames(&mut rt, 30);
    press(&mut rt, plain(Key::Function(4)));
    // A folded part leaves with a short fade: wait for it to end.
    frames(&mut rt, 30);
    assert!(rt.state.folded.contains(&1));
    assert_eq!(rt.state.drawn(), all - 2, "the paragraph and the list of Animals are folded away");
    let seen = screen(&rt);
    assert!(!seen.contains("The zebra eats") && seen.contains("Grass grows.") && seen.contains("Animals"), "{seen}");
    assert!(seen.contains("This section is folded: 2 parts are hidden."), "{seen}");
    // The button under the heading opens it.
    click(&mut rt, "fold-1");
    assert!(rt.state.folded.is_empty());
    assert!(screen(&rt).contains("The zebra eats"));
    // A section with a section inside it folds both; going to the inner heading opens the fold.
    rt.update(|s, tx| s.toggle_fold(Some(2), tx));
    frames(&mut rt, 30);
    assert_eq!(rt.state.drawn(), all - 3);
    assert!(!screen(&rt).contains("An oak."));
    click(&mut rt, "outline-3");
    assert!(rt.state.folded.is_empty(), "a jump to a folded heading opens what hides it");
    assert!(screen(&rt).contains("An oak."));
    // Find looks in folded parts too and opens the one its match is in.
    rt.update(|s, tx| s.toggle_fold(Some(2), tx));
    frames(&mut rt, 30);
    press(&mut rt, ctrl('f'));
    type_in(&mut rt, "oak");
    assert_eq!(rt.state.hits.len(), 1);
    assert!(rt.state.folded.is_empty(), "the match is in a folded section and it stayed folded");
    press(&mut rt, plain(Key::Escape));
    // Shift+F4 opens every fold.
    rt.update(|s, tx| {
        s.toggle_fold(Some(1), tx);
        s.toggle_fold(Some(3), tx);
    });
    frames(&mut rt, 30);
    assert_eq!(rt.state.folded.len(), 2);
    press(&mut rt, KeyEvent { key: Key::Function(4), mods: Mods { shift: true, ..Mods::default() } });
    assert!(rt.state.folded.is_empty());
    assert_eq!(rt.state.drawn(), all);
}

#[test]
fn the_page_keys_move_the_reader_through_the_file() {
    let dir = temp("pagekeys");
    let mut rt = window(&dir, Some(&long_file(&dir)));
    frames(&mut rt, 4);
    assert_eq!(rt.state.top_line, 1);
    press(&mut rt, plain(Key::PageDown));
    frames(&mut rt, 60);
    let one = rt.state.top_line;
    assert!(one > 1, "Page Down did not move the file: line {one}");
    press(&mut rt, plain(Key::PageDown));
    frames(&mut rt, 60);
    let two = rt.state.top_line;
    assert!(two > one, "the second Page Down: {one} then {two}");
    press(&mut rt, plain(Key::PageUp));
    frames(&mut rt, 60);
    assert!(rt.state.top_line < two, "Page Up: {two} then {}", rt.state.top_line);
    press(&mut rt, plain(Key::End));
    frames(&mut rt, 90);
    assert!(rt.state.top_line > 500, "End: line {}", rt.state.top_line);
    press(&mut rt, plain(Key::Home));
    frames(&mut rt, 90);
    assert_eq!(rt.state.top_line, 1, "Home goes to the top");
    // While editing the keys belong to the editor.
    press(&mut rt, ctrl('e'));
    frames(&mut rt, 10);
    let mut taken = true;
    rt.update(|s, tx| taken = app::on_key(s, &plain(Key::PageDown), tx));
    assert!(!taken, "Page Down is the editor's while editing");
}

#[test]
fn mark_on_a_file_not_saved_yet_says_what_to_do() {
    let (_dir, _file, mut rt) = sample("marknew");
    press(&mut rt, ctrl('n'));
    frames(&mut rt, 4);
    rt.update(|s, tx| s.mark_selection(tx));
    frames(&mut rt, 2);
    assert!(screen(&rt).contains("Save the file first (Ctrl+S). Marks are kept with a saved file."), "{}", screen(&rt));
}

#[test]
fn the_teacher_draws_on_the_page_and_a_clear_wipes_it() {
    let (_dir, _file, mut rt) = sample("draw");
    // Paints, in order: underline 0, box 1, arrow start 2, arrow end 3, pointer 4.
    let tour = "[[step Look]]\n[[show L1-L7]]\n[[underline L7 \"eats\"]]\n[[box L3 \"is here\"]]\n[[arrow L3 \"zebra\" -> L7 \"zebra\"]]\n[[point L7 \"other file\"]]\nLook.\n[[step Next]]\n[[clear]]\n[[show L13-L13]]\nDone.\n";
    rt.update(|s, _| {
        s.store.settings.voice = false;
        s.expect_reply("Give me a tour of the whole file.".into());
        s.begin_lesson("Tour of zoo.md".into());
        s.chat_event(Event::Delta(tour.into()));
        s.chat_event(Event::Done { text: tour.into(), is_error: false });
    });
    frames(&mut rt, 40);
    let drawn = |rt: &Runtime<App>, key: &str| rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect);
    let (eats, line) = (rt.find("tour-0-0").unwrap(), drawn(&rt, "draw-underline-0").expect("no line is drawn under the phrase"));
    assert!((line[0] + line[2] / 2.0 - eats.0).abs() < 2.0 && line[1] > eats.1 && line[1] < eats.1 + 20.0, "the line {line:?} is not under the phrase at {eats:?}");
    let (file, tip) = (rt.find("tour-4").unwrap(), drawn(&rt, "draw-point-4").expect("no pointer is drawn"));
    assert!((tip[0] + tip[2] / 2.0 - file.0).abs() < 2.0 && tip[1] > file.1 && tip[1] < file.1 + 20.0, "the pointer {tip:?} is not at the phrase at {file:?}");
    let (from, to, arrow) = (rt.find("tour-2").unwrap(), rt.find("tour-3").unwrap(), drawn(&rt, "draw-arrow-2").expect("no arrow is drawn"));
    assert!(arrow[1] < from.1 + 20.0 && arrow[1] + arrow[3] > to.1 - 20.0 && arrow[0] < from.0.min(to.0) && arrow[0] + arrow[2] > from.0.max(to.0), "the arrow {arrow:?} does not run from {from:?} to {to:?}");
    press(&mut rt, plain(Key::Function(7)));
    frames(&mut rt, 40);
    assert!(drawn(&rt, "draw-underline-0").is_none() && drawn(&rt, "draw-arrow-2").is_none() && drawn(&rt, "draw-point-4").is_none(), "what step 1 drew is still there after the board was cleared");
}
