//! The talk with Claude about the file on screen. Claude runs as the "claude" program on this computer.
use crate::app::{App, Panel};
use gloss_core::claude::{self, Event, Session};
use gloss_core::score;
use rune::TextEdit;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    You,
    Claude,
}

pub struct Turn {
    pub who: Who,
    pub text: String,
    /// The reader stopped this reply before its end.
    pub stopped: bool,
    /// This reply is a tour. The tour panel shows it, not the talk.
    pub tour: bool,
}

/// Where the "claude" program is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Cli {
    NotLookedFor,
    Missing,
    At(PathBuf),
}

/// The most file text that goes to Claude, in bytes.
const FILE_LIMIT: usize = 400_000;

pub struct Chat {
    pub cli: Cli,
    pub session: Option<Session>,
    pub turns: Vec<Turn>,
    pub input: TextEdit,
    /// A reply is on its way.
    pub busy: bool,
    /// The mark of the file text Claude has read. None: it has read nothing.
    pub read: Option<u64>,
    /// Claude is reading the file now. Its one-word answer to that is not shown.
    pub reading: Option<u64>,
    /// The question that waits until the reading ends.
    pub waiting: Option<String>,
    /// What went wrong, in plain words.
    pub problem: String,
    /// The reply on its way is a tour.
    pub touring: bool,
    /// The last question put to Claude, and for a tour whether it was of the whole file. "Try again" asks it once more.
    pub again: Option<(String, Option<bool>)>,
}

impl Default for Chat {
    fn default() -> Chat {
        Chat { cli: Cli::NotLookedFor, session: None, turns: Vec::new(), input: TextEdit::new(String::new()), busy: false, read: None, reading: None, waiting: None, problem: String::new(), touring: false, again: None }
    }
}

fn mark_of(text: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl App {
    /// Shows the talk beside the file, or hides it.
    pub fn toggle_chat(&mut self) {
        if self.panel == Panel::Chat {
            self.panel = Panel::None;
            self.inspector.set_open(false);
            self.chat.input.focused = false;
        } else {
            self.panel = Panel::Chat;
            self.inspector.set_open(true);
            self.chat.input.focused = true;
        }
    }

    /// Sends the question that is in the box.
    pub fn ask_claude(&mut self) {
        let question = self.chat.input.text.trim().to_string();
        if question.is_empty() || self.chat.busy {
            return;
        }
        self.chat.input = TextEdit::new(String::new());
        self.chat.input.focused = true;
        self.say(question);
    }

    /// Puts one question to Claude. Starts the program when it is not running and gives it the file first.
    pub fn say(&mut self, question: String) {
        self.chat.problem.clear();
        if !self.start_claude() {
            self.chat.again = Some((question.clone(), None));
            self.chat.turns.push(Turn { who: Who::You, text: question, stopped: false, tour: false });
            return;
        }
        self.expect_reply(question.clone());
        let now = mark_of(&self.source);
        if self.chat.read == Some(now) {
            self.send(&question);
        } else {
            let numbered = score::numbered(&self.source, FILE_LIMIT);
            let first = claude::file_turn(&self.name, &numbered, self.source.len() > FILE_LIMIT);
            self.chat.reading = Some(now);
            self.chat.waiting = Some(question);
            self.send(&first);
        }
    }

    /// Shows the question and an empty reply that the next events fill.
    pub fn expect_reply(&mut self, question: String) {
        self.chat.again = Some((question.clone(), None));
        self.chat.turns.push(Turn { who: Who::You, text: question, stopped: false, tour: false });
        self.chat.turns.push(Turn { who: Who::Claude, text: String::new(), stopped: false, tour: false });
        self.chat.busy = true;
    }

    /// Asks the question that failed once more. The Claude program starts anew: the reader may have signed in since.
    pub fn try_again(&mut self) {
        if self.chat.busy {
            return;
        }
        let Some((question, tour)) = self.chat.again.clone() else { return };
        // The question is put again, so it must not stay in the talk twice.
        if self.chat.turns.last().is_some_and(|t| t.who == Who::You && t.text == question) {
            self.chat.turns.pop();
        }
        self.chat.session = None;
        self.chat.read = None;
        if self.chat.cli == Cli::Missing {
            self.chat.cli = Cli::NotLookedFor;
        }
        match tour {
            Some(whole) => self.explain(whole),
            None => self.say(question),
        }
    }

    fn send(&mut self, text: &str) {
        let sent = self.chat.session.as_mut().map(|s| s.send(text));
        if let Some(Err(e)) = sent {
            self.chat_failed(format!("Gloss could not send the question to Claude. Windows says: {e}. The rest of Gloss works."));
        }
    }

    fn start_claude(&mut self) -> bool {
        if self.chat.session.is_some() {
            return true;
        }
        if self.chat.cli == Cli::NotLookedFor {
            self.chat.cli = claude::find_cli().map_or(Cli::Missing, Cli::At);
        }
        let Cli::At(cli) = self.chat.cli.clone() else {
            self.chat.problem = claude::MISSING.into();
            return false;
        };
        let waker = self.waker.clone();
        let wake = move || {
            if let Some(w) = &waker {
                w();
            }
        };
        match Session::start(&cli, &self.store.settings.model, claude::SYSTEM, wake) {
            Ok(session) => {
                self.chat.session = Some(session);
                self.chat.read = None;
                true
            }
            Err(e) => {
                self.chat.problem = format!("Gloss could not start Claude. Windows says: {e}. Reading, editing, the score and PDF all work.");
                false
            }
        }
    }

    fn chat_failed(&mut self, words: String) {
        self.chat.busy = false;
        if std::mem::take(&mut self.chat.touring) {
            self.lesson_done("");
        }
        self.chat.reading = None;
        self.chat.waiting = None;
        if self.chat.turns.last().is_some_and(|t| t.who == Who::Claude && t.text.is_empty()) {
            self.chat.turns.pop();
        }
        self.chat.problem = words;
    }

    /// Takes one event from the Claude program.
    pub fn chat_event(&mut self, event: Event) {
        match event {
            Event::Ready => {}
            Event::Delta(piece) => {
                if self.chat.reading.is_none() {
                    if let Some(turn) = self.chat.turns.last_mut().filter(|t| t.who == Who::Claude) {
                        turn.text.push_str(&piece);
                    }
                    if self.chat.touring {
                        self.lesson_feed(&piece);
                    }
                }
            }
            Event::Done { text, is_error } => {
                if let Some(mark) = self.chat.reading.take() {
                    if !is_error {
                        self.chat.read = Some(mark);
                        if let Some(question) = self.chat.waiting.take() {
                            self.send(&question);
                        }
                        return;
                    }
                    self.chat.waiting = None;
                }
                self.chat.busy = false;
                if std::mem::take(&mut self.chat.touring) {
                    self.lesson_done(if is_error { "" } else { &text });
                }
                if is_error && !text.trim().is_empty() {
                    self.chat_failed(claude::plain_error(&text));
                } else if let Some(turn) = self.chat.turns.last_mut().filter(|t| t.who == Who::Claude) {
                    if is_error {
                        turn.stopped = true;
                    } else if !text.is_empty() {
                        turn.text = text;
                    }
                }
            }
            Event::Closed(why) => {
                self.chat.session = None;
                self.chat.read = None;
                if self.chat.busy || !why.trim().is_empty() {
                    self.chat_failed(claude::plain_error(&why));
                }
            }
        }
    }

    /// Stops the reply that is on its way. The talk stays, so the next question still has its context.
    pub fn stop_claude(&mut self) {
        if !self.chat.busy {
            return;
        }
        if let Some(session) = self.chat.session.as_mut()
            && session.interrupt().is_err() {
                self.chat.session = None;
                self.chat.read = None;
                self.chat_event(Event::Done { text: String::new(), is_error: true });
            }
    }

    /// Takes another Claude model. The program starts again, so the talk starts again too.
    pub fn set_model(&mut self, id: &str) {
        if self.store.settings.model == id {
            return;
        }
        self.store.settings.model = id.to_string();
        let _ = self.store.save_settings();
        self.forget_talk();
        let name = claude::MODELS.iter().find(|(m, _)| *m == id).map_or(id, |(_, n)| *n);
        self.notice = format!("Claude now answers with {name}. The talk starts again.");
    }

    /// Ends the Claude program and clears the talk. Used when the file or the model changes.
    pub fn forget_talk(&mut self) {
        let (cli, input) = (self.chat.cli.clone(), std::mem::replace(&mut self.chat.input, TextEdit::new(String::new())));
        self.chat = Chat { cli, input, ..Chat::default() };
    }

    /// Events that came from Claude since the last frame. True when there were some.
    pub fn drain_claude(&mut self) -> bool {
        let events = self.chat.session.as_ref().map(|s| s.poll()).unwrap_or_default();
        let any = !events.is_empty();
        for event in events {
            self.chat_event(event);
        }
        any
    }
}
