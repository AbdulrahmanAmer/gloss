//! The teacher: a tour of the file that moves the view, lights lines, colours phrases by what they are,
//! fills the view with one section, and speaks each step aloud.
use crate::app::{App, Panel};
use gloss_core::claude;
use gloss_core::tour::{Action, Pen, Role, Stream, Tour};
use rune::Tx;
use std::ops::Range;

/// One phrase the teacher coloured, drew on or points at.
pub struct Paint {
    pub row: usize,
    pub phrase: String,
    pub role: Option<Role>,
    pub pen: Option<Pen>,
    pub point: bool,
    /// For the start of an arrow: which paint it ends on.
    pub to: Option<usize>,
}

impl Paint {
    /// The pen draws from where the words of this phrase are: an underline, a pointer, or an end of an arrow.
    pub fn traced(&self) -> bool {
        self.pen == Some(Pen::Underline) || (self.pen.is_none() && self.role.is_none())
    }
}

pub struct Lesson {
    pub title: String,
    pub tour: Tour,
    stream: Stream,
    pub step: usize,
    /// Claude still writes more steps.
    pub live: bool,
    /// The step, and how many of its actions, the view shows now.
    shown: Option<(usize, usize)>,
    pub spoken: Option<usize>,
    /// The rows the step lights up.
    pub lit: Range<usize>,
    pub paints: Vec<Paint>,
    /// The section-only view the reader had before the tour.
    before: Option<usize>,
}

impl App {
    /// Asks Claude for a tour of the whole file, or of the section the reader is in.
    pub fn explain(&mut self, whole: bool) {
        if self.chat.busy {
            self.notice = "Claude still writes an answer. Stop it first (Esc).".into();
            return;
        }
        let section = if whole { None } else { self.focus.or(self.section).and_then(|h| self.doc.headings.get(h)).map(|h| (h.text.clone(), h.line, h.end_line)) };
        if !whole && section.is_none() {
            self.notice = "This file has no sections. Use Explain file (F5).".into();
            return;
        }
        if self.lesson.is_some() {
            self.end_lesson();
        }
        let title = match &section {
            None => format!("Tour of {}", self.name),
            Some((name, _, _)) => format!("Tour of the section {name}"),
        };
        self.say(claude::tour_turn(section.as_ref().map(|(t, a, b)| (t.as_str(), *a, *b))));
        if let Some(again) = &mut self.chat.again {
            again.1 = Some(whole);
        }
        if !self.chat.busy {
            // Claude did not start. The talk panel says why.
            self.panel = Panel::Chat;
            self.inspector.set_open(true);
            return;
        }
        self.begin_lesson(title);
    }

    /// Opens the tour panel. The reply that is on its way fills the tour.
    pub fn begin_lesson(&mut self, title: String) {
        self.chat.touring = true;
        if let Some(turn) = self.chat.turns.last_mut() {
            turn.tour = true;
        }
        self.lesson = Some(Lesson { title, tour: Tour::default(), stream: Stream::new(), step: 0, live: true, shown: None, spoken: None, lit: 0..0, paints: Vec::new(), before: self.focus });
        self.panel = Panel::Tour;
        self.inspector.set_open(true);
    }

    pub fn lesson_feed(&mut self, piece: &str) {
        if let Some(l) = &mut self.lesson {
            for ev in l.stream.feed(piece) {
                l.tour.push(ev);
            }
        }
    }

    /// The reply ended: "whole" is its full text, used when it did not come in pieces.
    pub fn lesson_done(&mut self, whole: &str) {
        let Some(l) = &mut self.lesson else { return };
        for ev in l.stream.finish() {
            l.tour.push(ev);
        }
        if l.tour.steps.is_empty() && !whole.trim().is_empty() {
            l.tour = Tour::from_text(whole);
        }
        l.tour.tidy();
        l.live = false;
        l.step = l.step.min(l.tour.steps.len().saturating_sub(1));
        l.shown = None;
        if l.tour.steps.is_empty() {
            self.lesson = None;
            self.panel = Panel::Chat;
            if self.chat.problem.is_empty() {
                self.chat.problem = "Claude sent no tour steps. Ask for the tour again.".into();
            }
        }
    }

    /// Goes one step forward (1) or back (-1).
    pub fn lesson_go(&mut self, by: i32) {
        let Some(l) = &mut self.lesson else {
            self.notice = "No tour is open. Press F5 for a tour of this file.".into();
            return;
        };
        let last = l.tour.steps.len().saturating_sub(1) as i32;
        l.step = (l.step as i32 + by).clamp(0, last.max(0)) as usize;
        // A message about the step before (the voice is off) does not belong to this one.
        self.notice.clear();
    }

    /// Runs every frame: shows the step when it changed, and speaks it when its words are complete.
    pub fn lesson_tick(&mut self, tx: &mut Tx) -> bool {
        let Some(l) = &self.lesson else { return false };
        let Some(step) = l.tour.steps.get(l.step) else { return false };
        let mut changed = false;
        if l.shown != Some((l.step, step.actions.len())) {
            self.apply_step(tx);
            changed = true;
        }
        let voice = self.store.settings.voice;
        let rate = self.store.settings.voice_rate;
        let Some(l) = self.lesson.as_mut() else { return changed };
        let complete = !l.live || l.step + 1 < l.tour.steps.len();
        if complete && l.spoken != Some(l.step) {
            l.spoken = Some(l.step);
            changed = true;
            if voice {
                let words = l.tour.steps[l.step].say.split_whitespace().collect::<Vec<_>>().join(" ");
                match crate::speak::say(&words, rate) {
                    Ok(None) => {}
                    Ok(Some(why)) => self.notice = format!("The human voice stopped, so the Windows voice speaks. {why}"),
                    Err(e) => {
                        self.store.settings.voice = false;
                        self.notice = format!("Windows could not speak, so the voice is off. {e}");
                    }
                }
            }
        }
        changed
    }

    fn apply_step(&mut self, tx: &mut Tx) {
        let Some(l) = &self.lesson else { return };
        let Some(cur) = l.tour.steps.get(l.step) else { return };
        let board = l.tour.board(l.step);
        let zoom = board
            .iter()
            .rev()
            .find_map(|a| match a {
                Action::Zoom { from, .. } => Some(Some(*from)),
                Action::Unzoom => Some(None),
                _ => None,
            })
            .flatten();
        let show = cur
            .actions
            .iter()
            .rev()
            .find_map(|a| match a {
                Action::Show { from, to } => Some((*from, *to)),
                _ => None,
            })
            .or_else(|| cur.actions.iter().find_map(|a| a.line()).map(|x| (x, x)));
        let row_of = |line: usize| self.rows.partition_point(|r| r.line <= line).saturating_sub(1);
        let paint = |line: usize, phrase: &str, role: Option<Role>, pen: Option<Pen>, point: bool| Paint { row: row_of(line), phrase: phrase.to_string(), role, pen, point, to: None };
        let mut paints = Vec::new();
        for a in &board {
            match a {
                Action::Mark { at, role } => paints.push(paint(at.line, &at.phrase, Some(*role), None, false)),
                Action::Draw { pen, at } => paints.push(paint(at.line, &at.phrase, None, Some(*pen), false)),
                Action::Arrow { from, to } => {
                    paints.push(Paint { to: Some(paints.len() + 1), ..paint(from.line, &from.phrase, None, None, false) });
                    paints.push(paint(to.line, &to.phrase, None, None, false));
                }
                _ => {}
            }
        }
        for a in &cur.actions {
            if let Action::Point { at } = a {
                paints.push(paint(at.line, &at.phrase, None, None, true));
            }
        }
        let lit = match show {
            Some((from, to)) if !self.rows.is_empty() => row_of(from)..row_of(to.max(from)) + 1,
            _ => 0..0,
        };
        let focus = zoom.and_then(|line| self.doc.section_at_line(line));
        let now = (l.step, cur.actions.len());
        let section = show.and_then(|(from, _)| self.doc.section_at_line(from));
        let Some(l) = self.lesson.as_mut() else { return };
        l.paints = paints;
        l.lit = lit.clone();
        l.shown = Some(now);
        self.focus = focus;
        if !lit.is_empty() && !self.shown().contains(&lit.start) {
            self.focus = None;
        }
        for r in lit.clone() {
            self.reveal(r);
        }
        if section.is_some() {
            self.section = section;
            self.pinned = section.map(|h| (h, false));
        }
        self.target = None;
        self.version += 1;
        if let Some(row) = self.rows.get(lit.start).filter(|_| !lit.is_empty()) {
            tx.scroll_key_to(row.key.clone(), 96.0);
        }
    }

    /// Ends the tour and gives the reader the view they had before it.
    pub fn end_lesson(&mut self) {
        let Some(l) = self.lesson.take() else { return };
        self.notice.clear();
        self.focus = l.before.filter(|h| *h < self.doc.headings.len());
        self.version += 1;
        crate::speak::hush();
        if self.chat.touring {
            self.stop_claude();
        }
        if self.panel == Panel::Tour {
            self.panel = Panel::None;
            self.inspector.set_open(false);
        }
    }

    /// Turns the teacher's voice on or off.
    pub fn toggle_voice(&mut self) {
        self.store.settings.voice = !self.store.settings.voice;
        let _ = self.store.save_settings();
        self.notice.clear();
        if self.store.settings.voice {
            self.say_again();
        } else {
            crate::speak::hush();
        }
    }

    /// Speaks the step on screen once more.
    pub fn say_again(&mut self) {
        if !self.store.settings.voice {
            self.notice = "The voice is off. Turn it on in the tour panel.".into();
        } else if let Some(l) = &mut self.lesson {
            l.spoken = None;
        }
    }
}
