//! What Gloss remembers between runs: settings, and the passages the reader highlighted in each file.
//! Two small JSON files in one folder. A missing or broken file means defaults, never an error.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    /// The next choice in the round: like Windows, light, dark.
    pub fn next(self) -> Theme {
        match self {
            Theme::System => Theme::Light,
            Theme::Light => Theme::Dark,
            Theme::Dark => Theme::System,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub model: String,
    pub theme: Theme,
    /// The teacher speaks tour steps aloud.
    pub voice: bool,
    /// Speech speed: 1.0 is the voice's normal speed.
    pub voice_rate: f32,
    /// Text size factor for the reading pane.
    pub zoom: f32,
    pub outline_open: bool,
    pub recent: Vec<String>,
    /// Width factor of the text column: 1.0 is the normal width.
    pub width: f32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { model: crate::claude::DEFAULT_MODEL.to_owned(), theme: Theme::System, voice: true, voice_rate: 1.0, zoom: 1.0, outline_open: true, recent: Vec::new(), width: 1.0 }
    }
}

/// A passage the reader highlighted. It is found again by its words, near the line where it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passage {
    pub line: usize,
    pub text: String,
}

pub struct Store {
    dir: PathBuf,
    pub settings: Settings,
    passages: BTreeMap<String, Vec<Passage>>,
    /// The line each file was last read at.
    places: BTreeMap<String, usize>,
}

fn read_json<T: for<'a> Deserialize<'a> + Default>(path: &Path) -> T {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?)?;
    std::fs::rename(&tmp, path)
}

/// One key per file whatever the spelling of its path.
fn key(path: &Path) -> String {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    full.to_string_lossy().trim_start_matches(r"\\?\").replace('/', "\\").to_lowercase()
}

impl Store {
    /// The per-user folder: %APPDATA%\Gloss.
    pub fn default_dir() -> PathBuf {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Gloss")
    }

    pub fn open(dir: impl Into<PathBuf>) -> Store {
        let dir = dir.into();
        let mut settings: Settings = read_json(&dir.join("settings.json"));
        settings.zoom = if settings.zoom.is_finite() { settings.zoom.clamp(0.6, 3.0) } else { 1.0 };
        settings.voice_rate = if settings.voice_rate.is_finite() { settings.voice_rate.clamp(0.5, 2.0) } else { 1.0 };
        settings.width = if settings.width.is_finite() { settings.width.clamp(0.7, 1.6) } else { 1.0 };
        Store { settings, passages: read_json(&dir.join("passages.json")), places: read_json(&dir.join("places.json")), dir }
    }

    pub fn save_settings(&self) -> std::io::Result<()> {
        write_json(&self.dir.join("settings.json"), &self.settings)
    }

    pub fn passages(&self, file: &Path) -> &[Passage] {
        self.passages.get(&key(file)).map_or(&[], Vec::as_slice)
    }

    /// Adds the passage, or takes it away when the same one is already there. Returns true when it is now on.
    pub fn toggle_passage(&mut self, file: &Path, passage: Passage) -> std::io::Result<bool> {
        let list = self.passages.entry(key(file)).or_default();
        let on = match list.iter().position(|p| p.text == passage.text) {
            Some(i) => {
                list.remove(i);
                false
            }
            None => {
                list.push(passage);
                list.sort_by_key(|p| p.line);
                true
            }
        };
        if list.is_empty() {
            self.passages.remove(&key(file));
        }
        write_json(&self.dir.join("passages.json"), &self.passages)?;
        Ok(on)
    }

    /// The line this file was last read at, when it was not the top.
    pub fn place(&self, file: &Path) -> Option<usize> {
        self.places.get(&key(file)).copied()
    }

    /// Remembers the line a file is read at. Line 1 is the top: nothing to remember.
    pub fn set_place(&mut self, file: &Path, line: usize) -> std::io::Result<()> {
        let k = key(file);
        let old = self.places.get(&k).copied();
        let new = (line > 1).then_some(line);
        if old == new {
            return Ok(());
        }
        match new {
            Some(line) => self.places.insert(k, line),
            None => self.places.remove(&k),
        };
        write_json(&self.dir.join("places.json"), &self.places)
    }

    pub fn note_recent(&mut self, file: &Path) {
        let k = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf()).to_string_lossy().trim_start_matches(r"\\?\").to_owned();
        self.settings.recent.retain(|r| !r.eq_ignore_ascii_case(&k));
        self.settings.recent.insert(0, k);
        self.settings.recent.truncate(12);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gloss-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn settings_start_at_defaults_and_survive_a_reopen() {
        let dir = fresh("settings");
        let mut s = Store::open(&dir);
        assert_eq!(s.settings.model, "claude-opus-5-5");
        assert!(s.settings.voice);
        s.settings.model = "claude-haiku-5-5".into();
        s.settings.zoom = 9.0;
        s.save_settings().unwrap();
        let s = Store::open(&dir);
        assert_eq!(s.settings.model, "claude-haiku-5-5");
        assert_eq!(s.settings.zoom, 3.0, "a value out of range is pulled back in");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_broken_settings_file_gives_defaults() {
        let dir = fresh("broken");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "{not json").unwrap();
        std::fs::write(dir.join("passages.json"), "[1,2]").unwrap();
        let s = Store::open(&dir);
        assert_eq!(s.settings, Settings::default());
        assert!(s.passages(Path::new("x.md")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_highlighted_passage_is_there_after_a_reopen_and_goes_when_toggled_again() {
        let dir = fresh("passages");
        let file = dir.join("My File.md");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, "x").unwrap();
        let mut s = Store::open(&dir);
        assert!(s.toggle_passage(&file, Passage { line: 9, text: "we guessed".into() }).unwrap());
        assert!(s.toggle_passage(&file, Passage { line: 3, text: "first".into() }).unwrap());
        let s2 = Store::open(&dir);
        let upper = PathBuf::from(file.to_string_lossy().to_uppercase());
        assert_eq!(s2.passages(&upper).iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["first", "we guessed"], "sorted by line, found whatever the case of the path");
        let mut s2 = s2;
        assert!(!s2.toggle_passage(&file, Passage { line: 9, text: "we guessed".into() }).unwrap());
        assert_eq!(Store::open(&dir).passages(&file).len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_place_in_a_file_is_there_after_a_reopen_and_the_top_is_not_kept() {
        let dir = fresh("places");
        let file = dir.join("Long.md");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, "x").unwrap();
        let mut s = Store::open(&dir);
        assert_eq!(s.place(&file), None);
        s.set_place(&file, 240).unwrap();
        let mut s = Store::open(&dir);
        assert_eq!(s.place(&PathBuf::from(file.to_string_lossy().to_uppercase())), Some(240));
        s.set_place(&file, 1).unwrap();
        assert_eq!(Store::open(&dir).place(&file), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_theme_goes_round_and_a_wild_width_is_pulled_back_in() {
        assert_eq!(Theme::System.next(), Theme::Light);
        assert_eq!(Theme::Light.next(), Theme::Dark);
        assert_eq!(Theme::Dark.next(), Theme::System);
        let dir = fresh("width");
        let mut s = Store::open(&dir);
        assert_eq!(s.settings.width, 1.0);
        s.settings.width = 40.0;
        s.save_settings().unwrap();
        assert_eq!(Store::open(&dir).settings.width, 1.6);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recent_files_keep_the_newest_first_without_repeats() {
        let mut s = Store::open(fresh("recent"));
        s.note_recent(Path::new("C:/a.md"));
        s.note_recent(Path::new("C:/b.md"));
        s.note_recent(Path::new("C:/A.md"));
        assert_eq!(s.settings.recent.len(), 2);
        assert!(s.settings.recent[0].to_lowercase().ends_with("a.md"));
    }
}
