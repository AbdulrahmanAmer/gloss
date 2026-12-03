//! What the window knows and what each command does.
use gloss_core::doc::Doc;
use gloss_core::load::{self, Encoding};
use gloss_core::score::{self, Score};
use gloss_core::store::{Passage, Store, Theme};
use rune::{AppHandle, FileDialogOptions, Image, ImageCache, Key, KeyEvent, TextEdit, Tx, Waker};
use rune_kit::shell::{self, PaneState};
use rune_kit::{Case, markdown};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// Every key the window answers to. Help draws this list, and on_key handles each entry.
pub const KEYS: &[(&str, &str)] = &[
    ("Ctrl+F", "Find in this file"),
    ("Enter or F3", "Next match"),
    ("Shift+F3", "Previous match"),
    ("Alt+Down", "Next section"),
    ("Alt+Up", "Previous section"),
    ("Ctrl+.", "Show only this section, larger. Again: whole file"),
    ("Ctrl+H", "Mark the selected words. Again on the same words: remove the mark"),
    ("Ctrl+=", "Larger text"),
    ("Ctrl+-", "Smaller text"),
    ("Ctrl+0", "Normal text size"),
    ("Ctrl+]", "Wider text column"),
    ("Ctrl+[", "Narrower text column"),
    ("F9", "Change the colours: like Windows, light, dark"),
    ("F11", "Full screen. Again: back to a window"),
    ("Alt+Left", "Back to the file you came from"),
    ("Alt+Right", "Forward again, to the file you went back from"),
    ("Ctrl+E", "Edit the file, with the result beside it. Again: read only"),
    ("Ctrl+S", "Save"),
    ("Ctrl+Z", "Undo, while you edit"),
    ("Ctrl+Y", "Redo, while you edit"),
    ("Ctrl+N", "New file"),
    ("Ctrl+O", "Open a file"),
    ("Ctrl+P", "Save as PDF"),
    ("F8", "Score this file. Again: hide the score"),
    ("Ctrl+K", "Ask Claude about this file. Again: hide the talk"),
    ("F5", "Explain this file: Claude gives a tour, step by step, and speaks"),
    ("Shift+F5", "Explain only the section you are in"),
    ("F7", "Next step of the tour"),
    ("Shift+F7", "Previous step of the tour"),
    ("Ctrl+W", "Close the window"),
    ("Ctrl+B", "Show or hide the outline. While you edit: bold"),
    ("Ctrl+Shift+B", "Show or hide the outline, also while you edit"),
    ("Ctrl+I", "Italic, while you edit"),
    ("Ctrl+L", "Link, while you edit"),
    ("Ctrl+1, Ctrl+2, Ctrl+3", "Heading of level 1, 2 or 3, while you edit. Again: plain line"),
    ("Ctrl+R", "Replace, while you edit"),
    ("Page Down, Page Up", "One screen down or up, while you read"),
    ("Home, End", "The top or the end of the file, while you read"),
    ("F4", "Fold the section you are in. Again: open it"),
    ("Shift+F4", "Open every folded section"),
    ("Ctrl+Shift+P", "Every command, by name"),
    ("Ctrl+Shift+E", "Save as an HTML page"),
    ("F1", "This list"),
    ("Esc", "Close what is open. While Claude answers: stop the answer. In a tour: end the tour"),
];

/// A command the reader can run by name from the command list (Ctrl+Shift+P).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Find,
    Section,
    Edit,
    Save,
    New,
    Open,
    Pdf,
    Html,
    Score,
    ExplainFile,
    ExplainSection,
    Ask,
    Outline,
    Colours,
    Wider,
    Narrower,
    Larger,
    Smaller,
    NormalSize,
    FullScreen,
    NextSection,
    PrevSection,
    Back,
    Forward,
    Keys,
    Close,
    Fold,
    UnfoldAll,
    Replace,
    /// Open one of the files opened before, by its place in the list.
    Recent(usize),
}

/// Every command of the list: its name, its key, what it runs.
pub const COMMANDS: &[(&str, &str, Cmd)] = &[
    ("Find in this file", "Ctrl+F", Cmd::Find),
    ("Show one section, larger, or the whole file", "Ctrl+.", Cmd::Section),
    ("Edit the file, or go back to reading", "Ctrl+E", Cmd::Edit),
    ("Save", "Ctrl+S", Cmd::Save),
    ("New file", "Ctrl+N", Cmd::New),
    ("Open a file", "Ctrl+O", Cmd::Open),
    ("Save as PDF", "Ctrl+P", Cmd::Pdf),
    ("Save as an HTML page", "Ctrl+Shift+E", Cmd::Html),
    ("Score this file", "F8", Cmd::Score),
    ("Explain this file", "F5", Cmd::ExplainFile),
    ("Explain this section", "Shift+F5", Cmd::ExplainSection),
    ("Ask Claude about this file", "Ctrl+K", Cmd::Ask),
    ("Show or hide the outline", "Ctrl+B", Cmd::Outline),
    ("Change the colours: like Windows, light, dark", "F9", Cmd::Colours),
    ("Wider text column", "Ctrl+]", Cmd::Wider),
    ("Narrower text column", "Ctrl+[", Cmd::Narrower),
    ("Larger text", "Ctrl+=", Cmd::Larger),
    ("Smaller text", "Ctrl+-", Cmd::Smaller),
    ("Normal text size", "Ctrl+0", Cmd::NormalSize),
    ("Full screen, or back to a window", "F11", Cmd::FullScreen),
    ("Next section", "Alt+Down", Cmd::NextSection),
    ("Previous section", "Alt+Up", Cmd::PrevSection),
    ("Back to the file you came from", "Alt+Left", Cmd::Back),
    ("Forward again", "Alt+Right", Cmd::Forward),
    ("Show every key", "F1", Cmd::Keys),
    ("Fold or open the section you are in", "F4", Cmd::Fold),
    ("Open every folded section", "Shift+F4", Cmd::UnfoldAll),
    ("Replace, while you edit", "Ctrl+R", Cmd::Replace),
    ("Close the window", "Ctrl+W", Cmd::Close),
];

/// The command list while it is open.
pub struct Palette {
    pub query: TextEdit,
    pub pick: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Read,
    Edit,
}

/// The smallest window. The toolbar buttons wrap under the band when they do not fit in it (a test holds this at every width).
pub const MIN_SIZE: (f32, f32) = (720.0, 480.0);
/// The window a first start gets: wide enough for the toolbar buttons in one line.
pub const START_SIZE: (f32, f32) = (1280.0, 780.0);
/// The toolbar band (the part of the window right of the outline) holds its buttons in one line when it has this much room.
pub const ONE_LINE: f32 = 920.0;
/// Under the band, the buttons take two rows when there is this much room, and three below it.
pub const TWO_ROWS: f32 = 540.0;
/// The room the outline button takes in the band when the outline is hidden.
pub const OUTLINE_BUTTON: f32 = 64.0;

/// What the reader asked for while the file had changes that were not saved.
#[derive(Clone, PartialEq, Debug)]
pub enum Next {
    Close,
    New,
    Open,
    /// Open this file; true when the file on screen goes on the Back list.
    Go(PathBuf, bool),
    Reload,
    /// The file the reader came from.
    Back,
    /// The file the reader went back from.
    Forward,
}

/// A question the window waits on.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    Unsaved(Next),
    ChangedOnDisk,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    None,
    Score,
    Chat,
    Tour,
}

/// News from a worker thread.
pub enum Msg {
    Pdf(Result<PathBuf, String>),
    /// A web picture arrived.
    Picture,
}

thread_local! {
    static HANDLE: RefCell<Option<AppHandle<App>>> = const { RefCell::new(None) };
}

/// Keeps the window's handle so a close with unsaved changes can bring the window back to ask.
pub fn keep_handle(handle: AppHandle<App>) {
    HANDLE.with(|c| *c.borrow_mut() = Some(handle));
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// One top-level block of the file: one row of the reading pane.
pub struct Row {
    pub key: String,
    /// Byte range of the block's source lines.
    pub start: usize,
    pub end: usize,
    /// First source line, 1-based.
    pub line: usize,
    /// What is drawn, when the source of the block cannot be drawn as it is (footnotes, front matter, alerts ...).
    pub shown: Option<String>,
    /// Phrases the source marks with ==signs==.
    pub marked: Vec<String>,
}

/// One search match: the row it is in and the byte ranges inside that row's source.
pub struct Hit {
    pub row: usize,
    pub ranges: Vec<Range<usize>>,
}

/// The pictures a file shows, decoded once each.
pub struct Pictures {
    cache: ImageCache,
    base: RefCell<PathBuf>,
    seen: RefCell<HashMap<String, Option<Image>>>,
    /// Web pictures that were asked for.
    asked: RefCell<std::collections::HashSet<String>>,
    /// Pictures that are not decoded yet. The rows are drawn again when one is.
    waiting: RefCell<Vec<Image>>,
    inbox: Arc<Mutex<Vec<Msg>>>,
}

impl Pictures {
    pub fn get(&self, src: &str) -> Option<Image> {
        if let Some(known) = self.seen.borrow().get(src) {
            return known.clone();
        }
        let lower = src.to_ascii_lowercase();
        let image = if lower.starts_with("http://") || lower.starts_with("https://") {
            let file = crate::web::file_for(src);
            if !file.is_file() {
                // Windows fetches it on another thread. The page is drawn again when it is here.
                if self.asked.borrow_mut().insert(src.to_string()) {
                    let (url, inbox) = (src.to_string(), self.inbox.clone());
                    std::thread::spawn(move || {
                        let part = file.with_extension("part");
                        if crate::web::fetch(&url, &part) && std::fs::rename(&part, &file).is_ok() {
                            inbox.lock().unwrap().push(Msg::Picture);
                        }
                    });
                }
                return None;
            }
            Some(self.cache.file(file, 0.0, 1.0))
        } else {
            let clean = src.split(['?', '#']).next().unwrap_or(src).replace("%20", " ");
            let path = self.base.borrow().join(clean);
            path.is_file().then(|| self.cache.file(path, 0.0, 1.0))
        };
        if let Some(i) = image.as_ref().filter(|i| !i.is_ready()) {
            self.waiting.borrow_mut().push(i.clone());
        }
        self.seen.borrow_mut().insert(src.to_string(), image.clone());
        image
    }

    /// True once, when a picture that was not decoded is decoded now.
    pub fn arrived(&self) -> bool {
        let mut waiting = self.waiting.borrow_mut();
        let before = waiting.len();
        waiting.retain(|i| !i.is_ready());
        waiting.len() != before
    }
}

pub struct App {
    pub path: Option<PathBuf>,
    pub name: String,
    pub source: String,
    pub encoding: Encoding,
    pub crlf: bool,
    /// Plain words about a file that could not be read; empty when all is well.
    pub problem: String,
    pub doc: Doc,
    pub rows: Vec<Row>,
    /// Goes up whenever the rows on screen change.
    pub version: u64,
    pub sidebar: PaneState,
    pub store: Store,
    pub find: TextEdit,
    pub find_open: bool,
    pub hits: Vec<Hit>,
    pub hit: usize,
    /// The heading the top of the view is under.
    pub section: Option<usize>,
    /// The heading whose section alone is shown, larger.
    pub focus: Option<usize>,
    pub help: bool,
    /// One line for the reader about the last command.
    pub notice: String,
    pub pictures: Option<Rc<Pictures>>,
    /// Files the reader came from through links.
    pub back: Vec<PathBuf>,
    pub mode: Mode,
    /// The source while it is edited.
    pub edit: TextEdit,
    /// The text as it is on disk.
    pub saved: String,
    pub dirty: bool,
    /// When the file on disk was last changed, as far as this window knows.
    pub disk: Option<SystemTime>,
    pub last_check: f64,
    pub ask: Option<Ask>,
    /// What to do once a Save that was asked for is done.
    pub pending: Option<Next>,
    pub panel: Panel,
    pub inspector: PaneState,
    pub score: Option<Score>,
    /// The heading a jump went to, and whether it has come into view yet. It stays the current section until the reader scrolls it away.
    pub pinned: Option<(usize, bool)>,
    /// The talk with Claude.
    pub chat: crate::chat::Chat,
    /// The tour that is open.
    pub lesson: Option<crate::teach::Lesson>,
    /// The row a jump landed on.
    pub target: Option<usize>,
    /// The last jump: its row, when it was made and how many times it was aimed again. Pictures that load
    /// after a jump take room above the row and push it out of view; the jump is then aimed again.
    pub jumped: Option<(usize, std::time::Instant, u8)>,
    /// The row of the last jump is no longer among the rows on screen.
    pub jump_lost: bool,
    pub inbox: Arc<Mutex<Vec<Msg>>>,
    pub waker: Option<Waker>,
    /// Plain words about work that is running now; empty when none is.
    pub working: String,
    pub titled: bool,
    /// Files the reader went back from: Alt+Right goes to them again.
    pub forward: Vec<PathBuf>,
    /// The line asked for on the command line (--line N); taken once the window is up.
    pub start_line: Option<usize>,
    /// The line this file was last read at; the view goes there once, without lighting the row.
    pub restore: Option<usize>,
    /// The line at the top of the view.
    pub top_line: usize,
    pub full_screen: bool,
    /// Files opened before that are still on disk; shown when no file is open.
    pub recent: Vec<PathBuf>,
    pub palette: Option<Palette>,
    /// The words that take the place of the found ones, while editing.
    pub replace: TextEdit,
    /// The headings whose sections are folded.
    pub folded: BTreeSet<usize>,
    /// The rows the folded sections hide, in order.
    hide: Vec<Range<usize>>,
    /// Where the caret of the editor was last seen, and the row of the result it is in.
    caret_seen: Option<(usize, usize)>,
}

/// The first place at or after `from` where `needle` is in `hay`, whatever the case of the letters.
pub fn find_ci(hay: &str, needle: &str, from: usize) -> Option<(usize, usize)> {
    let n: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    let mut from = from;
    while from < hay.len() && !hay.is_char_boundary(from) {
        from += 1;
    }
    if n.is_empty() || from > hay.len() {
        return None;
    }
    for (at, _) in hay[from..].char_indices() {
        let start = from + at;
        let mut k = 0;
        'word: for (i, c) in hay[start..].char_indices() {
            for lc in c.to_lowercase() {
                if n.get(k) != Some(&lc) {
                    break 'word;
                }
                k += 1;
            }
            if k == n.len() {
                return Some((start, start + i + c.len_utf8()));
            }
        }
    }
    None
}

/// The file and the line from the command line: "gloss [--line N] <file.md>".
pub fn parse_args(args: &[String]) -> (Option<PathBuf>, Option<usize>) {
    let (mut file, mut line) = (None, None);
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--line" {
            if let Some(n) = args.get(i + 1).and_then(|n| n.parse::<usize>().ok()) {
                line = Some(n.max(1));
                i += 1;
            }
        } else if !a.starts_with("--") && file.is_none() {
            file = Some(PathBuf::from(a));
        }
        i += 1;
    }
    (file, line)
}

fn rows_of(source: &str, doc: &Doc) -> Vec<Row> {
    let mut starts = vec![0usize];
    starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
    let at = |line0: usize| starts.get(line0).copied().unwrap_or(source.len());
    let notes = gloss_core::draw::notes(&doc.blocks);
    doc.blocks
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let start = at(b.line.saturating_sub(1));
            let end = at(b.end_line).max(start);
            let (shown, marked) = gloss_core::draw::drawable(b, &source[start..end], &notes).map_or((None, Vec::new()), |d| (Some(d.text), d.marked));
            Row { key: format!("b{i}"), start, end, line: b.line, shown, marked }
        })
        .collect()
}

impl App {
    pub fn new(path: Option<PathBuf>) -> App {
        App::with_store(path, Store::open(Store::default_dir()))
    }

    pub fn with_store(path: Option<PathBuf>, store: Store) -> App {
        let mut inspector = PaneState::new(360.0).range(300.0, 560.0);
        inspector.set_open(false);
        let mut sidebar = PaneState::new(280.0).range(200.0, 520.0);
        sidebar.set_open(store.settings.outline_open);
        let mut app = App {
            path: None,
            name: "Gloss".into(),
            source: String::new(),
            encoding: Encoding::Utf8,
            crlf: false,
            problem: String::new(),
            doc: Doc::default(),
            rows: Vec::new(),
            version: 0,
            sidebar,
            store,
            find: TextEdit::new(""),
            find_open: false,
            hits: Vec::new(),
            hit: 0,
            section: None,
            focus: None,
            help: false,
            notice: String::new(),
            pictures: None,
            back: Vec::new(),
            mode: Mode::Read,
            edit: TextEdit::new(""),
            saved: String::new(),
            dirty: false,
            disk: None,
            last_check: 0.0,
            ask: None,
            pending: None,
            panel: Panel::None,
            inspector,
            score: None,
            target: None,
            jumped: None,
            jump_lost: false,
            pinned: None,
            chat: crate::chat::Chat::default(),
            lesson: None,
            inbox: Arc::default(),
            waker: None,
            working: String::new(),
            titled: false,
            forward: Vec::new(),
            start_line: None,
            restore: None,
            top_line: 1,
            full_screen: false,
            recent: Vec::new(),
            palette: None,
            replace: TextEdit::new(""),
            folded: BTreeSet::new(),
            hide: Vec::new(),
            caret_seen: None,
        };
        if path.is_none() {
            app.list_recent();
        }
        match path {
            Some(p) => {
                app.open(&p);
                app.restore = app.store.place(&p);
            }
            None => app.problem = "No file is open. Press Ctrl+O to open a Markdown file, or Ctrl+N to start a new one. You can also double-click a Markdown file.".into(),
        }
        app
    }

    pub fn setup(&mut self, waker: Waker) {
        let base = self.folder();
        self.waker = Some(waker.clone());
        self.pictures = Some(Rc::new(Pictures { cache: ImageCache::new(waker), base: RefCell::new(base), seen: RefCell::default(), asked: RefCell::default(), waiting: RefCell::default(), inbox: self.inbox.clone() }));
    }

    fn folder(&self) -> PathBuf {
        self.path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default()
    }

    /// Reads the file and shows it. A file that cannot be read leaves the window open with the reason in plain words.
    pub fn open(&mut self, path: &Path) {
        self.keep_place();
        if self.path.as_deref() != Some(path) {
            self.top_line = 1;
        }
        self.forget_talk();
        self.name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Gloss".into());
        self.path = Some(path.to_path_buf());
        let text = match load::read(path) {
            Ok(loaded) => {
                self.encoding = loaded.encoding;
                self.crlf = loaded.crlf;
                self.problem.clear();
                self.store.note_recent(path);
                let _ = self.store.save_settings();
                loaded.text
            }
            Err(e) => {
                self.problem = format!("Gloss cannot read {}. {}.", path.display(), plain_io(&e));
                String::new()
            }
        };
        if let Some(p) = &self.pictures {
            *p.base.borrow_mut() = self.folder();
            p.seen.borrow_mut().clear();
        }
        self.saved = text.clone();
        self.dirty = false;
        self.disk = mtime(path);
        self.mode = Mode::Read;
        self.edit = TextEdit::new("");
        self.ask = None;
        self.focus = None;
        self.section = None;
        self.folded.clear();
        self.reparse(text);
    }

    /// Takes a new text for the file on screen and keeps the reader's place.
    pub fn reparse(&mut self, text: String) {
        if self.lesson.is_some() {
            self.end_lesson();
        }
        self.doc = Doc::parse(&text);
        self.rows = rows_of(&text, &self.doc);
        self.source = text;
        let count = self.doc.headings.len();
        self.folded.retain(|h| *h < count);
        self.refold();
        self.focus = self.focus.filter(|h| *h < count);
        self.section = match self.section {
            Some(h) if h < count => Some(h),
            _ if count > 0 => Some(0),
            _ => None,
        };
        self.target = None;
        if self.panel == Panel::Score {
            self.score = Some(score::score(&self.doc, &self.source, self.path.as_ref().and_then(|p| p.parent())));
        }
        self.search();
    }

    /// The files opened before that are still on disk, without the one on screen.
    fn list_recent(&mut self) {
        let here = self.path.as_ref().map(|p| p.to_string_lossy().to_lowercase());
        self.recent = self.store.settings.recent.iter().filter(|r| Some(r.to_lowercase()) != here).map(PathBuf::from).filter(|p| p.is_file()).take(8).collect();
    }

    pub fn open_palette(&mut self) {
        self.list_recent();
        let mut query = TextEdit::new("");
        query.focused = true;
        self.help = false;
        self.palette = Some(Palette { query, pick: 0 });
    }

    /// The commands that have every word the reader typed, in the order of the list.
    pub fn palette_list(&self) -> Vec<(String, &'static str, Cmd)> {
        let typed = self.palette.as_ref().map(|p| p.query.text.to_lowercase()).unwrap_or_default();
        let words: Vec<&str> = typed.split_whitespace().collect();
        let nofile = self.no_file();
        let needs_file = |c: Cmd| !matches!(c, Cmd::New | Cmd::Open | Cmd::Outline | Cmd::Colours | Cmd::FullScreen | Cmd::Keys | Cmd::Close | Cmd::Recent(_) | Cmd::Edit);
        let mut all: Vec<(String, &'static str, Cmd)> = COMMANDS.iter().filter(|c| !(nofile && needs_file(c.2))).map(|(name, key, cmd)| ((*name).to_string(), *key, *cmd)).collect();
        for (i, p) in self.recent.iter().enumerate() {
            all.push((format!("Open again: {}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()), "", Cmd::Recent(i)));
        }
        all.retain(|(name, key, _)| {
            let hay = format!("{} {}", name.to_lowercase(), key.to_lowercase());
            words.iter().all(|w| hay.contains(w))
        });
        all
    }

    pub fn palette_move(&mut self, step: isize, tx: &mut Tx) {
        let count = self.palette_list().len() as isize;
        if let Some(p) = &mut self.palette
            && count > 0 {
                p.pick = (p.pick as isize + step).rem_euclid(count) as usize;
                tx.scroll_into_view(format!("cmd-{}", p.pick));
            }
    }

    /// Runs the command at this place of the list, or the picked one, and closes the list.
    pub fn palette_run(&mut self, at: Option<usize>, tx: &mut Tx) {
        let list = self.palette_list();
        let Some(p) = self.palette.take() else { return };
        if let Some((_, _, cmd)) = list.get(at.unwrap_or(p.pick)) {
            self.run(*cmd, tx);
        }
    }

    pub fn toggle_outline(&mut self) {
        self.sidebar.toggle();
        self.store.settings.outline_open = self.sidebar.is_open();
        let _ = self.store.save_settings();
    }

    pub fn run(&mut self, cmd: Cmd, tx: &mut Tx) {
        match cmd {
            Cmd::Find => self.open_find(),
            Cmd::Section => self.toggle_focus(tx),
            Cmd::Edit => self.toggle_edit(tx),
            Cmd::Save => self.save(tx),
            Cmd::New => self.leave(Next::New, tx),
            Cmd::Open => self.leave(Next::Open, tx),
            Cmd::Pdf => self.pdf(tx),
            Cmd::Html => self.export_html(tx),
            Cmd::Score => self.toggle_score(),
            Cmd::ExplainFile => self.explain(true),
            Cmd::ExplainSection => self.explain(false),
            Cmd::Ask => self.toggle_chat(),
            Cmd::Outline => self.toggle_outline(),
            Cmd::Colours => self.next_theme(),
            Cmd::Wider => self.widen(0.1),
            Cmd::Narrower => self.widen(-0.1),
            Cmd::Larger => self.zoom(self.store.settings.zoom + 0.1),
            Cmd::Smaller => self.zoom(self.store.settings.zoom - 0.1),
            Cmd::NormalSize => self.zoom(1.0),
            Cmd::FullScreen => self.toggle_full_screen(tx),
            Cmd::NextSection => self.go_section(1, tx),
            Cmd::PrevSection => self.go_section(-1, tx),
            Cmd::Back => self.go_back(tx),
            Cmd::Forward => self.go_forward(tx),
            Cmd::Keys => self.help = true,
            Cmd::Close => self.leave(Next::Close, tx),
            Cmd::Fold => self.toggle_fold(None, tx),
            Cmd::UnfoldAll => self.unfold_all(),
            Cmd::Replace => self.open_replace(),
            Cmd::Recent(i) => {
                if let Some(p) = self.recent.get(i).cloned() {
                    self.leave(Next::Go(p, false), tx);
                }
            }
        }
    }

    /// Asks where to save, then writes the file as one HTML page.
    pub fn export_html(&mut self, tx: &mut Tx) {
        if self.no_file() || !self.problem.is_empty() {
            self.notice = "Open a file first.".into();
            return;
        }
        let base = self.path.clone().unwrap_or_else(|| PathBuf::from(&self.name));
        let name = base.with_extension("html").file_name().map(|n| n.to_string_lossy().into_owned());
        let directory = base.parent().filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf);
        let options = FileDialogOptions { title: "Save the HTML page as".into(), directory, file_name: name, ..Default::default() }.filter("HTML page", &["html", "htm"]);
        tx.save_file(options, |s: &mut App, result, _tx: &mut Tx| match result {
            Ok(Some(out)) => {
                s.write_html(&out);
            }
            Ok(None) => {}
            Err(e) => s.notice = format!("Windows could not show the Save window. {e}"),
        });
    }

    /// Writes the text on screen as one HTML page. True when the page is on disk.
    pub fn write_html(&mut self, out: &Path) -> bool {
        let out = if out.extension().is_none() { out.with_extension("html") } else { out.to_path_buf() };
        let title = Path::new(&self.name).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let folder = self.path.as_ref().and_then(|p| p.parent());
        match std::fs::write(&out, gloss_core::html::page(&self.source, &title, folder)) {
            Ok(()) => {
                let part = |p: Option<&std::ffi::OsStr>| p.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.notice = format!("HTML page saved: {} in the folder {}.", part(out.file_name()), part(out.parent().and_then(|p| p.file_name())));
                true
            }
            Err(e) => {
                self.notice = format!("The HTML page was not saved. {}.", plain_io(&e));
                false
            }
        }
    }

    /// Writes down the line this file is read at, so the next open starts there.
    pub fn keep_place(&mut self) {
        if self.restore.is_some() || !self.problem.is_empty() {
            return;
        }
        if let Some(p) = self.path.clone() {
            let _ = self.store.set_place(&p, self.top_line);
        }
    }

    /// Minutes to read the file at 200 words a minute; at least one when it has words.
    pub fn minutes(&self) -> usize {
        self.doc.word_count.div_ceil(200)
    }

    pub fn title(&self) -> String {
        if self.path.is_none() && !self.dirty {
            return "Gloss".into();
        }
        format!("{}{} - Gloss", if self.dirty { "* " } else { "" }, self.name)
    }

    /// True when the window was started without a file and none was opened or begun since.
    pub fn no_file(&self) -> bool {
        self.path.is_none() && !self.problem.is_empty()
    }

    /// Edit mode on or off. The text and its unsaved changes stay either way.
    pub fn toggle_edit(&mut self, tx: &mut Tx) {
        match self.mode {
            Mode::Read => {
                if self.path.is_some() && !self.problem.is_empty() {
                    self.notice = "This file could not be read, so there is nothing to edit.".into();
                    return;
                }
                if self.path.is_none() {
                    self.name = "Untitled.md".into();
                    self.problem.clear();
                }
                self.edit = TextEdit::new(self.source.clone());
                self.edit.set_caret(0);
                self.edit.focused = true;
                self.caret_seen = Some((0, 0));
                self.mode = Mode::Edit;
                tx.focus("editor", false);
            }
            Mode::Edit => {
                self.mode = Mode::Read;
                self.edit.focused = false;
            }
        }
        self.notice.clear();
        self.version += 1;
    }

    /// The text in the editor changed.
    pub fn edited(&mut self, tx: &mut Tx) {
        let was = self.dirty;
        self.dirty = self.edit.text != self.saved;
        self.reparse(self.edit.text.clone());
        if was != self.dirty {
            tx.set_title(self.title());
        }
    }

    fn editing(&mut self) -> bool {
        if self.mode != Mode::Edit {
            self.notice = "This works while you edit. Press Ctrl+E first.".into();
        }
        self.mode == Mode::Edit
    }

    /// While editing: puts the marks around the selected words, or takes them away when they are there.
    pub fn wrap(&mut self, left: &str, right: &str, tx: &mut Tx) {
        if !self.editing() {
            return;
        }
        let (a, b) = self.edit.range();
        let sel = self.edit.selected().to_owned();
        let (before, after) = (&self.edit.text[..a], &self.edit.text[b..]);
        // One star inside two is bold, not italic: leave it.
        let single_in_double = left == "*" && before.ends_with("**") && !before.ends_with("***");
        if before.ends_with(left) && after.starts_with(right) && !single_in_double {
            self.edit.set_selection(a - left.len(), b + right.len());
            self.edit.insert(&sel);
            self.edit.set_selection(a - left.len(), a - left.len() + sel.len());
        } else {
            self.edit.insert(&format!("{left}{sel}{right}"));
            self.edit.set_selection(a + left.len(), a + left.len() + sel.len());
        }
        self.edited(tx);
    }

    /// While editing: makes the selected words a link and puts the caret where the address goes.
    pub fn link(&mut self, tx: &mut Tx) {
        if !self.editing() {
            return;
        }
        let (a, _) = self.edit.range();
        let sel = self.edit.selected().to_owned();
        self.edit.insert(&format!("[{sel}]()"));
        self.edit.set_caret(if sel.is_empty() { a + 1 } else { a + sel.len() + 3 });
        self.edited(tx);
    }

    /// While editing: makes the line of the caret a heading of this level, or a plain line when it is one already.
    pub fn heading(&mut self, level: usize, tx: &mut Tx) {
        if !self.editing() {
            return;
        }
        let (a, _) = self.edit.range();
        let text = &self.edit.text;
        let start = text[..a].rfind('\n').map_or(0, |i| i + 1);
        let end = text[a..].find('\n').map_or(text.len(), |i| a + i);
        let line = text[start..end].trim_end_matches('\r');
        let end = start + line.len();
        let hashes = line.chars().take_while(|c| *c == '#').count();
        let had = (1..=6).contains(&hashes) && line[hashes..].starts_with(' ');
        let body = if had { line[hashes..].trim_start() } else { line };
        let new = if had && hashes == level { body.to_owned() } else { format!("{} {body}", "#".repeat(level)) };
        self.edit.set_selection(start, end);
        self.edit.insert(&new);
        self.edited(tx);
    }

    /// Opens Find with the Replace line. Replace changes the source, so it needs the editor.
    pub fn open_replace(&mut self) {
        if self.editing() {
            self.open_find();
        }
    }

    fn matches_left(&self, query: &str) -> usize {
        let mut n = 0;
        let mut from = 0;
        while let Some((_, end)) = find_ci(&self.edit.text, query, from) {
            n += 1;
            from = end;
        }
        n
    }

    /// Changes the match at the caret, or the next one, and selects the one after it.
    pub fn replace_one(&mut self, tx: &mut Tx) {
        if !self.editing() {
            return;
        }
        let query = self.find.text.trim().to_owned();
        if query.is_empty() {
            self.notice = "Type the words to find first.".into();
            return;
        }
        let with = self.replace.text.clone();
        let (a, _) = self.edit.range();
        let Some((x, y)) = find_ci(&self.edit.text, &query, a).or_else(|| find_ci(&self.edit.text, &query, 0)) else {
            self.notice = "No match to replace.".into();
            return;
        };
        self.edit.set_selection(x, y);
        self.edit.insert(&with);
        if let Some((nx, ny)) = find_ci(&self.edit.text, &query, x + with.len()).or_else(|| find_ci(&self.edit.text, &query, 0)) {
            self.edit.set_selection(nx, ny);
        }
        self.edited(tx);
        self.notice = format!("Replaced 1. {} more in the file.", self.matches_left(&query));
    }

    /// Changes every match. One Undo brings them all back.
    pub fn replace_all(&mut self, tx: &mut Tx) {
        if !self.editing() {
            return;
        }
        let query = self.find.text.trim().to_owned();
        if query.is_empty() {
            self.notice = "Type the words to find first.".into();
            return;
        }
        let with = self.replace.text.clone();
        let (mut out, mut from, mut n) = (String::with_capacity(self.edit.text.len()), 0, 0);
        while let Some((x, y)) = find_ci(&self.edit.text, &query, from) {
            out.push_str(&self.edit.text[from..x]);
            out.push_str(&with);
            from = y;
            n += 1;
        }
        if n == 0 {
            self.notice = "No match to replace.".into();
            return;
        }
        out.push_str(&self.edit.text[from..]);
        self.edit.set_selection(0, self.edit.text.len());
        self.edit.insert(&out);
        self.edit.set_caret(0);
        self.edited(tx);
        self.notice = format!("Replaced {n}. Ctrl+Z brings them back.");
    }

    /// Works out again which rows the folded sections hide.
    fn refold(&mut self) {
        let mut out: Vec<Range<usize>> = Vec::new();
        for h in &self.folded {
            let Some(h) = self.doc.headings.get(*h) else { continue };
            let r = (h.block + 1).min(self.rows.len())..(h.end_block + 1).min(self.rows.len());
            if r.is_empty() {
                continue;
            }
            match out.last_mut() {
                Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                _ => out.push(r),
            }
        }
        self.hide = out;
    }

    /// The rows folded away. None while one section fills the view: that view shows its section whole.
    fn hidden(&self) -> &[Range<usize>] {
        if self.focus.is_some() { &[] } else { &self.hide }
    }

    /// How many rows are drawn.
    pub fn drawn(&self) -> usize {
        self.shown().len() - self.hidden().iter().map(|r| r.len()).sum::<usize>()
    }

    /// The row of the file at this place among the rows drawn.
    pub fn row_at(&self, place: usize) -> usize {
        let mut row = self.shown().start + place;
        for h in self.hidden() {
            if h.start <= row {
                row += h.len();
            } else {
                break;
            }
        }
        row.min(self.rows.len().saturating_sub(1))
    }

    /// The place of this row among the rows drawn; None when it is folded away or not in the section shown.
    pub fn place_of(&self, row: usize) -> Option<usize> {
        let shown = self.shown();
        if !shown.contains(&row) {
            return None;
        }
        let mut before = 0;
        for h in self.hidden() {
            if h.contains(&row) {
                return None;
            }
            if h.end <= row {
                before += h.len();
            }
        }
        Some(row - shown.start - before)
    }

    /// How many rows this row's fold hides, when the row is the heading of a folded section.
    pub fn fold_at(&self, row: usize) -> Option<(usize, usize)> {
        if self.focus.is_some() {
            return None;
        }
        self.folded.iter().find_map(|h| self.doc.headings.get(*h).filter(|x| x.block == row).map(|x| (*h, x.end_block.saturating_sub(x.block))))
    }

    /// Opens every fold that hides this row.
    pub fn reveal(&mut self, row: usize) {
        let before = self.folded.len();
        let heads = &self.doc.headings;
        self.folded.retain(|h| !heads.get(*h).is_some_and(|x| x.block < row && row <= x.end_block));
        if self.folded.len() != before {
            self.refold();
            self.version += 1;
        }
    }

    /// Folds this section (or the one the reader is in) down to its heading, or opens it again.
    pub fn toggle_fold(&mut self, heading: Option<usize>, tx: &mut Tx) {
        if self.focus.is_some() {
            self.notice = "Folding works on the whole file. Press Ctrl+. to see the whole file first.".into();
            return;
        }
        let Some(h) = heading.or(self.section).filter(|h| *h < self.doc.headings.len()) else {
            self.notice = "This file has no headings, so there is nothing to fold.".into();
            return;
        };
        let block = self.doc.headings[h].block;
        if self.folded.remove(&h) {
            self.notice.clear();
        } else {
            // A heading inside a folded section is not on screen: open what hides it first.
            self.reveal(block);
            self.folded.insert(h);
            self.notice = "Folded. F4 here opens it again. Shift+F4 opens every folded section.".into();
        }
        self.refold();
        self.version += 1;
        self.section = Some(h);
        self.pinned = Some((h, false));
        if let Some(row) = self.rows.get(block) {
            tx.scroll_key_to(row.key.clone(), 0.0);
        }
    }

    pub fn unfold_all(&mut self) {
        self.notice = if self.folded.is_empty() { "No section is folded.".into() } else { "Every folded section is open.".into() };
        self.folded.clear();
        self.refold();
        self.version += 1;
    }

    pub fn undo(&mut self, tx: &mut Tx) {
        self.edit.undo();
        // An undo can bring a selection back (after Replace all: the whole text). Leave a caret: the next key must not wipe it.
        let at = self.edit.range().0;
        self.edit.set_caret(at);
        self.edited(tx);
    }

    pub fn redo(&mut self, tx: &mut Tx) {
        self.edit.redo();
        self.edited(tx);
    }

    pub fn save(&mut self, tx: &mut Tx) {
        match self.path.clone() {
            Some(path) => {
                self.write_to(&path);
                self.after_save(tx);
            }
            None => self.save_as(tx),
        }
    }

    /// Writes the text to this path in the encoding and line ends it was read with.
    pub fn write_to(&mut self, path: &Path) -> bool {
        match load::write(path, &self.source, self.encoding, self.crlf) {
            Ok(()) => {
                self.saved = self.source.clone();
                self.dirty = false;
                self.disk = mtime(path);
                self.notice = format!("Saved {}.", self.name);
                if self.encoding == Encoding::Windows1252 {
                    self.encoding = Encoding::Utf8;
                    self.notice = format!("Saved {} as UTF-8. Before, it was Windows-1252.", self.name);
                }
                true
            }
            Err(e) => {
                self.notice = format!("Not saved. {}.", plain_io(&e));
                false
            }
        }
    }

    fn after_save(&mut self, tx: &mut Tx) {
        tx.set_title(self.title());
        match self.pending.take() {
            Some(next) if !self.dirty => self.do_next(next, tx),
            _ => {}
        }
    }

    pub fn save_as(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Save the file as".into(), directory: self.path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf), file_name: Some(self.name.clone()), ..Default::default() }
            .filter("Markdown", &["md"]);
        tx.save_file(options, |s: &mut App, result, tx: &mut Tx| match result {
            Ok(Some(path)) => {
                let path = if path.extension().is_none() { path.with_extension("md") } else { path };
                s.name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled.md".into());
                s.path = Some(path.clone());
                if let Some(p) = &s.pictures {
                    *p.base.borrow_mut() = s.folder();
                    p.seen.borrow_mut().clear();
                }
                if s.write_to(&path) {
                    s.store.note_recent(&path);
                    let _ = s.store.save_settings();
                }
                s.after_save(tx);
            }
            Ok(None) => s.pending = None,
            Err(e) => {
                s.pending = None;
                s.notice = format!("Windows could not show the Save window. {e}");
            }
        });
    }

    /// Runs a command that replaces the text on screen. Asks first when that text has unsaved changes.
    pub fn leave(&mut self, next: Next, tx: &mut Tx) {
        if self.dirty {
            self.ask = Some(Ask::Unsaved(next));
        } else {
            self.do_next(next, tx);
        }
    }

    fn do_next(&mut self, next: Next, tx: &mut Tx) {
        match next {
            Next::Close => tx.quit(),
            Next::New => {
                self.keep_place();
                self.path = None;
                self.name = "Untitled.md".into();
                self.problem.clear();
                self.saved.clear();
                self.dirty = false;
                self.disk = None;
                self.focus = None;
                self.reparse(String::new());
                self.mode = Mode::Read;
                self.toggle_edit(tx);
                tx.set_title(self.title());
            }
            Next::Open => {
                let options = FileDialogOptions { title: "Open a Markdown file".into(), directory: self.path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf), ..Default::default() }
                    .filter("Markdown and text", &["md", "markdown", "mdown", "mkd", "txt"]);
                tx.open_file(options, |s: &mut App, result, tx: &mut Tx| match result {
                    Ok(Some(path)) => s.do_next(Next::Go(path, false), tx),
                    Ok(None) => {}
                    Err(e) => s.notice = format!("Windows could not show the Open window. {e}"),
                });
            }
            Next::Go(path, remember) => {
                if remember {
                    if let Some(from) = self.path.clone() {
                        self.back.push(from);
                    }
                    self.forward.clear();
                }
                // A link starts its file at the top; a file opened any other way starts where it was left.
                self.show(&path, !remember, tx);
            }
            Next::Back => {
                if let Some(to) = self.back.pop() {
                    if let Some(from) = self.path.clone() {
                        self.forward.push(from);
                    }
                    self.show(&to, true, tx);
                }
            }
            Next::Forward => {
                if let Some(to) = self.forward.pop() {
                    if let Some(from) = self.path.clone() {
                        self.back.push(from);
                    }
                    self.show(&to, true, tx);
                }
            }
            Next::Reload => {
                if let Some(path) = self.path.clone() {
                    let (focus, section) = (self.focus, self.section);
                    self.open(&path);
                    self.restore = None;
                    (self.focus, self.section) = (focus.filter(|h| *h < self.doc.headings.len()), section.filter(|h| *h < self.doc.headings.len()));
                    tx.set_title(self.title());
                }
            }
        }
    }

    fn show(&mut self, path: &Path, old_place: bool, tx: &mut Tx) {
        self.open(path);
        self.restore = if old_place { self.store.place(path) } else { None };
        tx.set_title(self.title());
        tx.instant();
        tx.scroll_to_y("doc-scroll", 0.0);
    }

    /// Files were dropped on the window: the first one opens.
    pub fn dropped(&mut self, files: &[PathBuf], tx: &mut Tx) {
        match files.iter().find(|p| p.is_file()) {
            Some(p) => self.leave(Next::Go(p.clone(), false), tx),
            None => self.notice = "Drop a Markdown file here, not a folder.".into(),
        }
    }

    /// The reader answered the question on screen: yes (true), no (false), or cancel (None).
    pub fn answer(&mut self, yes: Option<bool>, tx: &mut Tx) {
        match (self.ask.take(), yes) {
            (Some(Ask::Unsaved(next)), Some(true)) => {
                self.pending = Some(next);
                self.save(tx);
            }
            (Some(Ask::Unsaved(next)), Some(false)) => {
                self.dirty = false;
                self.do_next(next, tx);
            }
            (Some(Ask::ChangedOnDisk), Some(true)) => {
                self.dirty = false;
                self.do_next(Next::Reload, tx);
            }
            _ => {}
        }
    }

    /// Looks at the file on disk. Returns true when the window has something new to show.
    pub fn check_disk(&mut self) -> bool {
        let Some(path) = self.path.clone() else { return false };
        let now = mtime(&path);
        if now == self.disk {
            return false;
        }
        let was = self.disk;
        self.disk = now;
        if now.is_none() {
            if was.is_none() {
                return false;
            }
            self.dirty = true;
            self.notice = format!("{} was deleted or moved while it was open. Its text stays here. Save (Ctrl+S) puts the file back.", self.name);
            return true;
        }
        let Ok(loaded) = load::read(&path) else { return false };
        if loaded.text == self.saved {
            return false;
        }
        if self.dirty {
            self.ask = Some(Ask::ChangedOnDisk);
            return true;
        }
        let mode = self.mode;
        self.saved = loaded.text.clone();
        self.encoding = loaded.encoding;
        self.crlf = loaded.crlf;
        if mode == Mode::Edit {
            self.edit = TextEdit::new(loaded.text.clone());
            self.edit.focused = true;
        }
        self.reparse(loaded.text);
        self.notice = format!("Another program changed {}. Gloss shows the new text.", self.name);
        true
    }

    /// Asks where the PDF goes, then makes it from the saved file.
    pub fn pdf(&mut self, tx: &mut Tx) {
        let Some(src) = self.path.clone().filter(|_| !self.dirty && self.problem.is_empty()) else {
            self.notice = "Save the file first (Ctrl+S). The PDF is made from the saved file.".into();
            return;
        };
        if !self.working.is_empty() {
            self.notice = "A PDF is being made now. Wait for it to end.".into();
            return;
        }
        let name = src.with_extension("pdf").file_name().map(|n| n.to_string_lossy().into_owned());
        let options = FileDialogOptions { title: "Save the PDF as".into(), directory: src.parent().map(Path::to_path_buf), file_name: name, ..Default::default() }.filter("PDF", &["pdf"]);
        tx.save_file(options, move |s: &mut App, result, _tx: &mut Tx| match result {
            Ok(Some(out)) => s.make_pdf(src, out),
            Ok(None) => {}
            Err(e) => s.notice = format!("Windows could not show the Save window. {e}"),
        });
    }

    pub fn make_pdf(&mut self, src: PathBuf, out: PathBuf) {
        let out = if out.extension().is_none() { out.with_extension("pdf") } else { out };
        self.working = "Making the PDF.".into();
        self.notice.clear();
        let (inbox, waker) = (self.inbox.clone(), self.waker.clone());
        std::thread::spawn(move || {
            let result = run_pdf(&src, &out).map(|()| out);
            inbox.lock().unwrap().push(Msg::Pdf(result));
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Shows the score beside the file, or hides it.
    pub fn toggle_score(&mut self) {
        if self.panel == Panel::Score {
            self.panel = Panel::None;
            self.inspector.set_open(false);
        } else {
            self.score = Some(score::score(&self.doc, &self.source, self.path.as_ref().and_then(|p| p.parent())));
            self.panel = Panel::Score;
            self.inspector.set_open(true);
        }
    }

    /// Brings a source line into view and shows which block it is in.
    pub fn jump_line(&mut self, line: usize, tx: &mut Tx) {
        if self.rows.is_empty() {
            return;
        }
        let row = self.rows.partition_point(|r| r.line <= line).saturating_sub(1);
        if !self.shown().contains(&row) {
            self.focus = None;
        }
        self.reveal(row);
        self.target = Some(row);
        self.jumped = Some((row, std::time::Instant::now(), 0));
        self.jump_lost = false;
        self.version += 1;
        tx.scroll_key_to(self.rows[row].key.clone(), 96.0);
    }

    /// The rows on screen: the whole file, or one section.
    pub fn shown(&self) -> Range<usize> {
        match self.focus.and_then(|h| self.doc.headings.get(h)) {
            Some(h) => h.block.min(self.rows.len())..(h.end_block + 1).min(self.rows.len()),
            None => 0..self.rows.len(),
        }
    }

    pub fn scale(&self) -> f32 {
        self.store.settings.zoom * if self.focus.is_some() { 1.3 } else { 1.0 }
    }

    pub fn search(&mut self) {
        let query = self.find.text.trim().to_string();
        self.hits.clear();
        self.hit = 0;
        if self.find_open && !query.is_empty() {
            for (i, r) in self.rows.iter().enumerate() {
                for ranges in markdown::find(r.shown.as_deref().unwrap_or(&self.source[r.start..r.end]), &query, Case::Insensitive) {
                    self.hits.push(Hit { row: i, ranges });
                }
            }
        }
        self.version += 1;
    }

    pub fn open_find(&mut self) {
        self.find_open = true;
        self.find.focused = true;
        self.replace.focused = false;
        self.notice.clear();
        self.search();
    }

    pub fn close_find(&mut self) {
        self.find_open = false;
        self.find.focused = false;
        self.replace.focused = false;
        self.search();
    }

    /// Moves to the next (1) or previous (-1) match and brings it to the middle of the view.
    pub fn go_hit(&mut self, step: isize, tx: &mut Tx) {
        if self.hits.is_empty() {
            return;
        }
        let n = self.hits.len() as isize;
        self.hit = (self.hit as isize + step).rem_euclid(n) as usize;
        let row = self.hits[self.hit].row;
        if !self.shown().contains(&row) {
            self.focus = None;
        }
        self.reveal(row);
        self.version += 1;
        tx.scroll_center(format!("{}/hit-{}", self.rows[row].key, self.hit));
    }

    pub fn jump(&mut self, heading: usize, tx: &mut Tx) {
        let Some(block) = self.doc.headings.get(heading).map(|h| h.block) else { return };
        self.reveal(block);
        let Some(row) = self.rows.get(block) else { return };
        self.section = Some(heading);
        self.pinned = Some((heading, false));
        self.notice.clear();
        if self.focus.is_some() {
            self.focus = Some(heading);
            self.version += 1;
            tx.scroll_to_y("doc-scroll", 0.0);
        } else {
            tx.scroll_key_to(row.key.clone(), 0.0);
        }
    }

    pub fn go_section(&mut self, step: isize, tx: &mut Tx) {
        let count = self.doc.headings.len() as isize;
        if count == 0 {
            self.notice = "This file has no headings, so it has no sections to move between.".into();
            return;
        }
        let next = match self.section {
            Some(s) => (s as isize + step).clamp(0, count - 1),
            None => 0,
        };
        self.jump(next as usize, tx);
    }

    /// Shows only the section the reader is in, larger; or goes back to the whole file at the same section.
    pub fn toggle_focus(&mut self, tx: &mut Tx) {
        match self.focus.take() {
            Some(h) => {
                self.version += 1;
                self.jump(h, tx);
            }
            None => match self.section {
                Some(h) => {
                    self.focus = Some(h);
                    self.version += 1;
                    self.notice.clear();
                    tx.instant();
                    tx.scroll_to_y("doc-scroll", 0.0);
                }
                None => self.notice = "This file has no headings, so there is no section to show alone.".into(),
            },
        }
    }

    /// Marks the selected words so they stay marked the next time the file is opened; or removes that mark.
    pub fn mark_selection(&mut self, tx: &mut Tx) {
        let picked = tx.text_selection().map(|s| s.text().to_string()).unwrap_or_default();
        let words = picked.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string();
        let Some(path) = self.path.clone() else {
            self.notice = "Save the file first (Ctrl+S). Marks are kept with a saved file.".into();
            return;
        };
        if words.is_empty() {
            self.notice = "Select some words first, then press Ctrl+H to mark them.".into();
            return;
        }
        let Some(row) = self.rows.iter().find(|r| !markdown::find(r.shown.as_deref().unwrap_or(&self.source[r.start..r.end]), &words, Case::Sensitive).is_empty()) else {
            self.notice = "Those words run over more than one block. Select words inside one paragraph.".into();
            return;
        };
        self.notice = match self.store.toggle_passage(&path, Passage { line: row.line, text: words }) {
            Ok(true) => "Marked. The mark stays when you open this file again.".into(),
            Ok(false) => "Mark removed.".into(),
            Err(e) => format!("The mark could not be saved. {}.", plain_io(&e)),
        };
        self.version += 1;
        tx.clear_text_selection();
    }

    pub fn zoom(&mut self, to: f32) {
        self.store.settings.zoom = to.clamp(0.6, 3.0);
        let _ = self.store.save_settings();
        self.version += 1;
        self.notice = format!("Text size {}%.", (self.store.settings.zoom * 100.0).round());
    }

    /// A link was pressed: a web address goes to the browser, a heading scrolls, a Markdown file opens here.
    pub fn open_link(&mut self, url: &str, tx: &mut Tx) {
        if let Some(n) = url.strip_prefix("gloss:note/").and_then(|n| n.parse::<usize>().ok()) {
            let line = self.doc.blocks.iter().find(|b| matches!(&b.kind, gloss_core::doc::Kind::FootnoteDef { index, .. } if *index == n)).map(|b| b.line);
            if let Some(line) = line {
                self.jump_line(line, tx);
            }
            return;
        }
        if let Some((from, _)) = gloss_core::tour::resolve(url, &self.doc) {
            self.jump_line(from, tx);
            return;
        }
        let lower = url.to_ascii_lowercase();
        if ["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p)) {
            if tx.open_url(url).is_err() {
                self.notice = format!("Windows could not open {url}.");
            }
            return;
        }
        let (file, anchor) = url.split_once('#').unwrap_or((url, ""));
        if !file.is_empty() {
            let target = self.folder().join(file.replace("%20", " "));
            if !target.is_file() {
                self.notice = format!("The link points to a file that is not there: {}", target.display());
                return;
            }
            let ext = target.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if !["md", "markdown", "mdown", "mkd", "txt"].contains(&ext.as_str()) {
                if std::process::Command::new("explorer").arg(&target).spawn().is_err() {
                    self.notice = format!("Windows could not open {}.", target.display());
                }
                return;
            }
            self.leave(Next::Go(target, true), tx);
            if self.ask.is_some() {
                return;
            }
        }
        if !anchor.is_empty() {
            match self.doc.headings.iter().position(|h| h.slug == anchor.to_ascii_lowercase()) {
                Some(h) => self.jump(h, tx),
                None => self.notice = format!("This file has no heading for the link #{anchor}."),
            }
        }
    }

    pub fn go_back(&mut self, tx: &mut Tx) {
        if self.back.is_empty() {
            self.notice = "There is no earlier file to go back to.".into();
        } else {
            self.leave(Next::Back, tx);
        }
    }

    pub fn go_forward(&mut self, tx: &mut Tx) {
        if self.forward.is_empty() {
            self.notice = "There is no later file to go forward to.".into();
        } else {
            self.leave(Next::Forward, tx);
        }
    }

    /// The colours: like Windows, then light, then dark.
    pub fn next_theme(&mut self) {
        self.store.settings.theme = self.store.settings.theme.next();
        let _ = self.store.save_settings();
        self.version += 1;
        self.notice = match self.store.settings.theme {
            Theme::System => "Colours: the same as Windows.",
            Theme::Light => "Colours: light.",
            Theme::Dark => "Colours: dark.",
        }
        .into();
    }

    /// Makes the text column wider or narrower.
    pub fn widen(&mut self, by: f32) {
        let w = ((self.store.settings.width + by) * 10.0).round() / 10.0;
        self.store.settings.width = w.clamp(0.7, 1.6);
        let _ = self.store.save_settings();
        self.version += 1;
        self.notice = format!("Column width {}%.", (self.store.settings.width * 100.0).round());
    }

    pub fn toggle_full_screen(&mut self, tx: &mut Tx) {
        tx.toggle_full_screen();
        self.full_screen = !self.full_screen;
        self.notice = if self.full_screen { "Full screen. Press F11 to go back to a window.".into() } else { String::new() };
    }

    /// Puts the line at the top of the view, without lighting it.
    fn go_place(&mut self, line: usize, tx: &mut Tx) {
        if self.rows.is_empty() {
            return;
        }
        let row = self.rows.partition_point(|r| r.line <= line).saturating_sub(1);
        self.focus = None;
        tx.instant();
        tx.scroll_key_to(self.rows[row].key.clone(), 0.0);
    }

    /// For a short time after a jump: when late pictures pushed the row out of view, bring it back. True when it did.
    fn aim_again(&mut self, tx: &mut Tx) -> bool {
        const TRIES: u8 = 4;
        let Some((row, when, tries)) = self.jumped else { return false };
        if when.elapsed() > std::time::Duration::from_millis(1500) || tries >= TRIES || row >= self.rows.len() {
            self.jumped = None;
            self.jump_lost = false;
            return false;
        }
        if !self.jump_lost {
            return false;
        }
        self.jump_lost = false;
        self.jumped = Some((row, when, tries + 1));
        tx.scroll_key_to(self.rows[row].key.clone(), 96.0);
        true
    }

    /// The row range now on screen came in: note which section the top of the view is under.
    pub fn saw_rows(&mut self, seen: Range<usize>) -> bool {
        let first = self.shown().start;
        self.top_line = match seen.start {
            0 if first == 0 => 1,
            n => self.rows.get(self.row_at(n + usize::from(seen.len() > 2))).map_or(self.top_line, |r| r.line),
        };
        if let Some((row, _, _)) = self.jumped {
            self.jump_lost = !self.place_of(row).is_some_and(|p| seen.contains(&p));
        }
        if self.focus.is_some() {
            return false;
        }
        if let Some((heading, was_seen)) = self.pinned {
            let in_view = self.doc.headings.get(heading).and_then(|h| self.place_of(h.block)).is_some_and(|p| seen.contains(&p));
            if in_view || !was_seen {
                self.pinned = Some((heading, in_view || was_seen));
                return false;
            }
            self.pinned = None;
        }
        let top = self.row_at(seen.start + usize::from(seen.len() > 2));
        let section = self.doc.headings.iter().rposition(|h| h.block <= top);
        if section == self.section {
            return false;
        }
        self.section = section;
        true
    }
}

fn plain_io(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => "The file is not there. It was moved, renamed or deleted".into(),
        PermissionDenied => "Windows does not let this account read or change it".into(),
        _ => format!("Windows says: {e}"),
    }
}

/// Makes the PDF with the helper program that is installed next to gloss.exe.
/// "gloss --html <file.md> <out.html>": the file as one HTML page.
pub fn run_html(src: &Path, out: &Path) -> Result<(), String> {
    let loaded = load::read(src).map_err(|e| format!("Gloss cannot read {}. {}.", src.display(), plain_io(&e)))?;
    let title = src.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let folder = std::fs::canonicalize(src).ok().and_then(|p| p.parent().map(Path::to_path_buf));
    std::fs::write(out, gloss_core::html::page(&loaded.text, &title, folder.as_deref())).map_err(|e| format!("Gloss cannot write {}. {}.", out.display(), plain_io(&e)))
}

pub fn run_pdf(src: &Path, out: &Path) -> Result<(), String> {
    let helper = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("gloss-pdf.exe")))
        .filter(|p| p.is_file())
        .ok_or("The PDF part of Gloss (gloss-pdf.exe) is not next to gloss.exe. Install Gloss again")?;
    let mut cmd = std::process::Command::new(helper);
    cmd.arg(src).arg(out);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let done = cmd.output().map_err(|e| format!("Windows could not start gloss-pdf.exe: {e}"))?;
    if done.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&done.stderr).trim().to_string()) }
}

/// Runs at the start of every frame: news from worker threads, and a look at the file on disk once a second.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if !s.titled {
        s.titled = true;
        tx.set_title(s.title());
    }
    if s.drain_claude() {
        changed = true;
    }
    if s.lesson_tick(tx) {
        changed = true;
    }
    if s.aim_again(tx) {
        changed = true;
    }
    if let Some(line) = s.start_line.take() {
        s.restore = None;
        s.jump_line(line, tx);
        changed = true;
    } else if let Some(line) = s.restore.take() {
        s.go_place(line, tx);
        changed = true;
    }
    // While editing, the result follows the caret: the block being written stays in view.
    if s.mode == Mode::Edit && !s.rows.is_empty() {
        let caret = s.edit.range().0.min(s.edit.text.len());
        if s.caret_seen.map(|c| c.0) != Some(caret) {
            let line = s.edit.text.as_bytes()[..caret].iter().filter(|b| **b == b'\n').count() + 1;
            let row = s.rows.partition_point(|r| r.line <= line).saturating_sub(1);
            if s.caret_seen.map(|c| c.1) != Some(row) {
                tx.scroll_key_to(s.rows[row].key.clone(), 96.0);
                changed = true;
            }
            s.caret_seen = Some((caret, row));
        }
    }
    let news: Vec<Msg> = std::mem::take(&mut *s.inbox.lock().unwrap());
    for msg in news {
        changed = true;
        match msg {
            Msg::Pdf(done) => {
                s.working.clear();
                s.notice = match done {
                    Ok(path) => {
                        // The whole path does not fit on the line; the name and its folder do.
                        let part = |p: Option<&std::ffi::OsStr>| p.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        format!("PDF saved: {} in the folder {}.", part(path.file_name()), part(path.parent().and_then(|p| p.file_name())))
                    }
                    Err(e) => format!("The PDF was not made. {e}."),
                };
            }
            // A web picture is on disk now: draw the rows again.
            Msg::Picture => s.version += 1,
        }
    }
    if s.pictures.as_ref().is_some_and(|p| p.arrived()) {
        s.version += 1;
        changed = true;
    }
    if now - s.last_check >= 1.0 {
        s.last_check = now;
        if s.check_disk() {
            changed = true;
            tx.set_title(s.title());
        }
    }
    tx.wake_after(Duration::from_secs(1));
    changed
}

/// The window is closing. With unsaved changes it comes back and asks.
pub fn on_close(s: &mut App, tx: &mut Tx) {
    if s.dirty {
        s.ask = Some(Ask::Unsaved(Next::Close));
        HANDLE.with(|c| {
            if let Some(handle) = c.borrow().as_ref() {
                handle.open();
            }
        });
    } else {
        tx.quit();
    }
}

pub fn on_quit(s: &mut App, _tx: &mut Tx) {
    s.keep_place();
    let _ = s.store.save_settings();
}

pub fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let (alt, shift) = (ev.mods.alt, ev.mods.shift);
    // While the command list is open the keys are its own; letters go to its field.
    if s.palette.is_some() {
        match &ev.key {
            Key::Escape => s.palette = None,
            Key::Up => s.palette_move(-1, tx),
            Key::Down => s.palette_move(1, tx),
            _ if ev.is_command('p') && shift => s.palette = None,
            _ => return false,
        }
        return true;
    }
    let editing = s.mode == Mode::Edit;
    if shell::is_sidebar_toggle(ev) || (ev.is_command('b') && !editing) {
        s.toggle_outline();
        return true;
    }
    match &ev.key {
        Key::Escape => {
            if s.ask.is_some() {
                s.answer(None, tx);
            } else if s.help {
                s.help = false;
            } else if s.chat.busy {
                s.stop_claude();
            } else if s.lesson.is_some() {
                s.end_lesson();
            } else if s.target.is_some() {
                s.target = None;
                s.version += 1;
            } else if s.find_open {
                s.close_find();
            } else if s.focus.is_some() {
                s.toggle_focus(tx);
            } else {
                return false;
            }
        }
        // While reading, with no field in use, the page keys move through the file.
        Key::PageDown | Key::PageUp | Key::Home | Key::End if editing || s.find.focused || s.replace.focused || s.chat.input.focused || s.help => return false,
        Key::PageDown => tx.scroll_page("doc-scroll", 1),
        Key::PageUp => tx.scroll_page("doc-scroll", -1),
        Key::Home => tx.scroll_to_y("doc-scroll", 0.0),
        Key::End => tx.scroll_to_bottom("doc-scroll"),
        Key::Function(1) => s.help = !s.help,
        Key::Function(3) => s.go_hit(if shift { -1 } else { 1 }, tx),
        Key::Function(4) if shift => s.unfold_all(),
        Key::Function(4) => s.toggle_fold(None, tx),
        Key::Function(8) => s.toggle_score(),
        Key::Function(9) => s.next_theme(),
        Key::Function(11) => s.toggle_full_screen(tx),
        _ if ev.is_command('p') && shift => s.open_palette(),
        _ if ev.is_command('e') && shift => s.export_html(tx),
        Key::Function(5) => s.explain(!shift),
        // Not F6: the toolkit keeps F6 for moving between panes, so it never gets here.
        Key::Function(7) => s.lesson_go(if shift { -1 } else { 1 }),
        _ if ev.is_command('b') && editing => s.wrap("**", "**", tx),
        _ if ev.is_command('i') && editing => s.wrap("*", "*", tx),
        _ if ev.is_command('l') && editing => s.link(tx),
        _ if ev.is_command('1') && editing => s.heading(1, tx),
        _ if ev.is_command('2') && editing => s.heading(2, tx),
        _ if ev.is_command('3') && editing => s.heading(3, tx),
        _ if ev.is_command('r') => s.open_replace(),
        _ if ev.is_command('k') => s.toggle_chat(),
        _ if ev.is_command('e') => s.toggle_edit(tx),
        _ if ev.is_command('s') => s.save(tx),
        _ if ev.is_command('n') => s.leave(Next::New, tx),
        _ if ev.is_command('o') => s.leave(Next::Open, tx),
        _ if ev.is_command('p') => s.pdf(tx),
        _ if ev.is_command('w') => s.leave(Next::Close, tx),
        _ if ev.is_command('z') && s.mode == Mode::Edit => {
            if shift {
                s.redo(tx)
            } else {
                s.undo(tx)
            }
        }
        _ if ev.is_command('y') && s.mode == Mode::Edit => s.redo(tx),
        Key::Down if alt => s.go_section(1, tx),
        Key::Up if alt => s.go_section(-1, tx),
        Key::Left if alt => s.go_back(tx),
        Key::Right if alt => s.go_forward(tx),
        _ if ev.is_command(']') => s.widen(0.1),
        _ if ev.is_command('[') => s.widen(-0.1),
        _ if ev.is_command('f') => s.open_find(),
        _ if ev.is_command('.') => s.toggle_focus(tx),
        _ if ev.is_command('h') => s.mark_selection(tx),
        _ if ev.is_command('=') || ev.is_command('+') => s.zoom(s.store.settings.zoom + 0.1),
        _ if ev.is_command('-') => s.zoom(s.store.settings.zoom - 0.1),
        _ if ev.is_command('0') => s.zoom(1.0),
        _ => return false,
    }
    true
}
