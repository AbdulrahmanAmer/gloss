//! The teacher protocol. Claude writes plain sentences mixed with directives in double square
//! brackets; this module splits that stream into text to say and actions to draw, and turns
//! line and section mentions into links the reader can click.
use crate::doc::Doc;
use std::ops::Range;

/// What a marked phrase is. Each role has one colour in the view and one line in the legend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Goal,
    Claim,
    Evidence,
    Number,
    Action,
    Risk,
    Term,
    Example,
    Filler,
}

impl Role {
    pub const ALL: [Role; 9] = [Role::Goal, Role::Claim, Role::Evidence, Role::Number, Role::Action, Role::Risk, Role::Term, Role::Example, Role::Filler];

    pub fn name(self) -> &'static str {
        match self {
            Role::Goal => "goal",
            Role::Claim => "claim",
            Role::Evidence => "evidence",
            Role::Number => "number",
            Role::Action => "action",
            Role::Risk => "risk",
            Role::Term => "term",
            Role::Example => "example",
            Role::Filler => "filler",
        }
    }

    pub fn meaning(self) -> &'static str {
        match self {
            Role::Goal => "What the file wants",
            Role::Claim => "What the writer says is true",
            Role::Evidence => "The proof for a claim",
            Role::Number => "A measured value",
            Role::Action => "What someone must do",
            Role::Risk => "What can go wrong",
            Role::Term => "A word with a special meaning",
            Role::Example => "One case that shows the idea",
            Role::Filler => "Words that add nothing",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        let s = s.trim().to_ascii_lowercase();
        Role::ALL.into_iter().find(|r| r.name() == s)
    }
}

/// A place in the file: a line, and optionally a phrase copied from it. An empty phrase means the whole block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub line: usize,
    pub phrase: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pen {
    Underline,
    Box,
    Circle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Show { from: usize, to: usize },
    Mark { at: Target, role: Role },
    Point { at: Target },
    Draw { pen: Pen, at: Target },
    Arrow { from: Target, to: Target },
    Note { line: usize, text: String },
    Zoom { from: usize, to: usize },
    Unzoom,
    Clear,
}

impl Action {
    /// The first line this action is about, when it has one.
    pub fn line(&self) -> Option<usize> {
        match self {
            Action::Show { from, .. } | Action::Zoom { from, .. } => Some(*from),
            Action::Mark { at, .. } | Action::Point { at } | Action::Draw { at, .. } => Some(at.line),
            Action::Arrow { from, .. } => Some(from.line),
            Action::Note { line, .. } => Some(*line),
            Action::Unzoom | Action::Clear => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Text(String),
    Action(Action),
    Step(String),
}

enum Tok {
    Word(String),
    Quote(String),
}

fn tokens(body: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut chars = body.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' || c == '\u{201c}' {
            chars.next();
            let mut s = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => s.extend(chars.next()),
                    '"' | '\u{201d}' => break,
                    _ => s.push(c),
                }
            }
            out.push(Tok::Quote(s));
        } else {
            let mut s = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || c == '"' || c == '\u{201c}' {
                    break;
                }
                s.push(c);
                chars.next();
            }
            out.push(Tok::Word(s));
        }
    }
    out
}

/// "L40", "40", "L40-L46", "40-46" and the same with an en dash.
fn lines(word: &str) -> Option<(usize, usize)> {
    let word = word.trim_end_matches([',', '.', ':']);
    let mut parts = word.split(['-', '\u{2013}']);
    let one = |p: &str| p.trim_start_matches(['L', 'l']).parse::<usize>().ok().filter(|n| *n >= 1);
    let from = one(parts.next()?)?;
    let to = match parts.next() {
        Some(p) => one(p)?,
        None => from,
    };
    parts.next().is_none().then_some((from, to.max(from)))
}

fn directive(body: &str) -> Option<Event> {
    if body.contains('\n') {
        return None;
    }
    let toks = tokens(body);
    let (head, rest) = toks.split_first()?;
    let Tok::Word(name) = head else { return None };
    let word = |i: usize| match rest.get(i) {
        Some(Tok::Word(w)) => Some(w.as_str()),
        _ => None,
    };
    let quote = |i: usize| match rest.get(i) {
        Some(Tok::Quote(q)) => Some(q.trim().to_owned()),
        _ => None,
    };
    let target = |i: usize| -> Option<Target> { Some(Target { line: lines(word(i)?)?.0, phrase: quote(i + 1).unwrap_or_default() }) };
    let span = |i: usize| lines(word(i)?);
    let action = match name.to_ascii_lowercase().as_str() {
        "step" => {
            let title: Vec<&str> = rest.iter().map(|t| match t { Tok::Word(s) | Tok::Quote(s) => s.as_str() }).collect();
            return Some(Event::Step(title.join(" ").trim().to_owned()));
        }
        "show" => span(0).map(|(from, to)| Action::Show { from, to })?,
        "zoom" => span(0).map(|(from, to)| Action::Zoom { from, to })?,
        "unzoom" => Action::Unzoom,
        "clear" => Action::Clear,
        "mark" => {
            let at = target(0)?;
            let role = rest.iter().rev().find_map(|t| match t { Tok::Word(w) => Role::parse(w), Tok::Quote(_) => None }).unwrap_or(Role::Term);
            Action::Mark { at, role }
        }
        "point" => Action::Point { at: target(0)? },
        "underline" => Action::Draw { pen: Pen::Underline, at: target(0)? },
        "box" => Action::Draw { pen: Pen::Box, at: target(0)? },
        "circle" => Action::Draw { pen: Pen::Circle, at: target(0)? },
        "arrow" => {
            let gap = rest.iter().position(|t| matches!(t, Tok::Word(w) if w == "->" || w == "\u{2192}" || w == "to"))?;
            Action::Arrow { from: target(0)?, to: target(gap + 1)? }
        }
        "note" => Action::Note { line: span(0)?.0, text: quote(1).filter(|t| !t.is_empty())? },
        _ => return None,
    };
    Some(Event::Action(action))
}

/// Splits Claude's output into events as it arrives. Text that may still turn into a directive is held back.
pub struct Stream {
    buf: String,
    /// The text so far ends at the start of a line.
    line_start: bool,
}

impl Default for Stream {
    fn default() -> Stream {
        Stream { buf: String::new(), line_start: true }
    }
}

/// A directive longer than this is not one; the text goes through as written.
const MAX_DIRECTIVE: usize = 240;

impl Stream {
    pub fn new() -> Stream {
        Stream::default()
    }

    pub fn feed(&mut self, chunk: &str) -> Vec<Event> {
        self.buf.push_str(chunk);
        self.drain(false)
    }

    /// Call when the reply has ended: whatever is held back comes out as text.
    pub fn finish(&mut self) -> Vec<Event> {
        self.drain(true)
    }

    fn drain(&mut self, end: bool) -> Vec<Event> {
        let mut out: Vec<Event> = Vec::new();
        let mut text = String::new();
        loop {
            let Some(open) = self.buf.find("[[") else {
                let keep = if !end && self.buf.ends_with('[') { 1 } else { 0 };
                let cut = self.buf.len() - keep;
                text.push_str(&self.buf[..cut]);
                self.buf.drain(..cut);
                break;
            };
            text.push_str(&self.buf[..open]);
            self.buf.drain(..open);
            match self.buf.find("]]") {
                Some(close) if close <= MAX_DIRECTIVE => {
                    let whole: String = self.buf.drain(..close + 2).collect();
                    match directive(&whole[2..whole.len() - 2]) {
                        Some(ev) => {
                            // A directive on its own line takes its line end with it.
                            let alone = if text.is_empty() { self.line_start } else { text.ends_with('\n') };
                            flush(&mut text, &mut out);
                            out.push(ev);
                            if alone && self.buf.starts_with('\n') {
                                self.buf.drain(..1);
                            }
                            self.line_start = alone;
                        }
                        None => text.push_str(&whole),
                    }
                }
                None if !end && self.buf.len() <= MAX_DIRECTIVE => break,
                _ => {
                    text.push_str("[[");
                    self.buf.drain(..2);
                }
            }
        }
        if !text.is_empty() {
            self.line_start = text.ends_with('\n');
        }
        flush(&mut text, &mut out);
        out
    }
}

fn flush(text: &mut String, out: &mut Vec<Event>) {
    if !text.is_empty() {
        out.push(Event::Text(std::mem::take(text)));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub title: String,
    /// What the teacher says in this step.
    pub say: String,
    pub actions: Vec<Action>,
}

/// A guided tour: steps the view plays one by one, forward and back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tour {
    pub steps: Vec<Step>,
}

impl Tour {
    pub fn push(&mut self, ev: Event) {
        match ev {
            Event::Step(title) => self.steps.push(Step { title, ..Step::default() }),
            Event::Text(t) => {
                if self.steps.is_empty() {
                    if t.trim().is_empty() {
                        return;
                    }
                    self.steps.push(Step::default());
                }
                self.steps.last_mut().unwrap().say.push_str(&t);
            }
            Event::Action(a) => {
                if self.steps.is_empty() {
                    self.steps.push(Step::default());
                }
                self.steps.last_mut().unwrap().actions.push(a);
            }
        }
    }

    pub fn from_text(text: &str) -> Tour {
        let mut s = Stream::new();
        let mut tour = Tour::default();
        for ev in s.feed(text).into_iter().chain(s.finish()) {
            tour.push(ev);
        }
        tour.tidy();
        tour
    }

    /// Trims each step's words and drops steps that say and do nothing.
    pub fn tidy(&mut self) {
        for s in &mut self.steps {
            s.say = s.say.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        self.steps.retain(|s| !s.say.is_empty() || !s.actions.is_empty());
    }

    /// Actions in force at a step: every action from the last Clear at or before it, so stepping back redraws the board.
    pub fn board(&self, step: usize) -> Vec<&Action> {
        let mut out: Vec<&Action> = Vec::new();
        for s in self.steps.iter().take(step + 1) {
            for a in &s.actions {
                if *a == Action::Clear {
                    out.clear();
                } else {
                    out.push(a);
                }
            }
        }
        out
    }
}

/// A mention of a place in the file inside Claude's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ref {
    Lines(usize, usize),
    /// Index into Doc::headings.
    Section(usize),
}

fn find_heading(doc: &Doc, title: &str) -> Option<usize> {
    let want = title.trim().trim_matches(['"', '\u{201c}', '\u{201d}']).to_lowercase();
    if want.is_empty() {
        return None;
    }
    let texts: Vec<String> = doc.headings.iter().map(|h| h.text.trim().to_lowercase()).collect();
    texts.iter().position(|t| *t == want).or_else(|| texts.iter().position(|t| want.len() >= 4 && (t.contains(&want) || (t.len() >= 4 && want.contains(t.as_str())))))
}

const SECTION_OPEN: &str = "[\u{a7}";

/// Finds "L12", "L12-L20" and "[§ Heading text]" outside inline code. Lines past the end of the file are left alone.
pub fn refs(text: &str, doc: &Doc) -> Vec<(Range<usize>, Ref)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut code) = (0usize, false);
    let digits = |from: usize| (from..b.len()).find(|&j| !b[j].is_ascii_digit()).unwrap_or(b.len());
    while i < b.len() {
        if b[i] == b'\x60' {
            code = !code;
            i += 1;
            continue;
        }
        if !code && text[i..].starts_with(SECTION_OPEN)
            && let Some(close) = text[i..].find(']')
                && let Some(h) = find_heading(doc, &text[i + SECTION_OPEN.len()..i + close]) {
                    out.push((i..i + close + 1, Ref::Section(h)));
                    i += close + 1;
                    continue;
                }
        if !code && b[i] == b'L' && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'[')) {
            let d = digits(i + 1);
            if let Some(from) = text[i + 1..d].parse::<usize>().ok().filter(|n| *n >= 1 && *n <= doc.line_count.max(1)) {
                let (mut end, mut to) = (d, from);
                let after = if text[d..].starts_with('-') { Some(d + 1) } else if text[d..].starts_with('\u{2013}') { Some(d + '\u{2013}'.len_utf8()) } else { None };
                if let Some(mut j) = after {
                    if j < b.len() && b[j] == b'L' {
                        j += 1;
                    }
                    let d2 = digits(j);
                    if let Ok(n) = text[j..d2].parse::<usize>() {
                        (end, to) = (d2, n.clamp(from, doc.line_count.max(from)));
                    }
                }
                if end == b.len() || !b[end].is_ascii_alphanumeric() {
                    out.push((i..end, Ref::Lines(from, to)));
                    i = end;
                    continue;
                }
            }
        }
        i += text[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// Rewrites the mentions as Markdown links with a "gloss:" address, which the view turns into jumps.
pub fn linkify(text: &str, doc: &Doc) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    let mut at = 0;
    for (range, r) in refs(text, doc) {
        out.push_str(&text[at..range.start]);
        match r {
            Ref::Lines(from, to) if from == to => out.push_str(&format!("[L{from}](gloss:lines/{from}-{to})")),
            Ref::Lines(from, to) => out.push_str(&format!("[L{from}\u{2013}L{to}](gloss:lines/{from}-{to})")),
            Ref::Section(h) => out.push_str(&format!("[\u{a7} {}](gloss:section/{h})", doc.headings[h].text.replace(['[', ']'], ""))),
        }
        at = range.end;
    }
    out.push_str(&text[at..]);
    out
}

/// What a "gloss:" address points at: (first line, last line).
pub fn resolve(url: &str, doc: &Doc) -> Option<(usize, usize)> {
    let rest = url.strip_prefix("gloss:")?;
    if let Some(l) = rest.strip_prefix("lines/") {
        return lines(l);
    }
    let h = doc.headings.get(rest.strip_prefix("section/")?.parse::<usize>().ok()?)?;
    Some((h.line, h.end_line))
}

/// Headings of the sections a reply draws on, in the order it first names them.
pub fn sections_used(text: &str, doc: &Doc) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for (_, r) in refs(text, doc) {
        let h = match r {
            Ref::Section(h) => Some(h),
            Ref::Lines(from, _) => doc.section_at_line(from),
        };
        if let Some(h) = h.filter(|h| !out.contains(h)) {
            out.push(h);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(line: usize, phrase: &str) -> Target {
        Target { line, phrase: phrase.into() }
    }

    fn all(text: &str) -> Vec<Event> {
        let mut s = Stream::new();
        let mut out = s.feed(text);
        out.extend(s.finish());
        out
    }

    #[test]
    fn every_directive_is_read() {
        let got = all("[[step The goal]]\n[[show L3-L5]]\n[[mark L3 \"one decision\" goal]]\n[[point 4 \"22%\"]]\n[[underline L4 \"71%\"]]\n[[box L7]]\n[[circle L8 \"fifth\"]]\n[[arrow L3 \"Monday\" -> L15 \"Monday 09:00\"]]\n[[note L21 \"This is the risk.\"]]\n[[zoom L11-17]]\n[[unzoom]]\n[[clear]]\n");
        let want = vec![
            Event::Step("The goal".into()),
            Event::Action(Action::Show { from: 3, to: 5 }),
            Event::Action(Action::Mark { at: t(3, "one decision"), role: Role::Goal }),
            Event::Action(Action::Point { at: t(4, "22%") }),
            Event::Action(Action::Draw { pen: Pen::Underline, at: t(4, "71%") }),
            Event::Action(Action::Draw { pen: Pen::Box, at: t(7, "") }),
            Event::Action(Action::Draw { pen: Pen::Circle, at: t(8, "fifth") }),
            Event::Action(Action::Arrow { from: t(3, "Monday"), to: t(15, "Monday 09:00") }),
            Event::Action(Action::Note { line: 21, text: "This is the risk.".into() }),
            Event::Action(Action::Zoom { from: 11, to: 17 }),
            Event::Action(Action::Unzoom),
            Event::Action(Action::Clear),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn text_between_directives_is_kept_and_unknown_brackets_stay_text() {
        let got = all("Look here. [[show L2]] This is a [[wiki link]] and [[mark]] too.");
        assert_eq!(
            got,
            vec![Event::Text("Look here. ".into()), Event::Action(Action::Show { from: 2, to: 2 }), Event::Text(" This is a [[wiki link]] and [[mark]] too.".into())]
        );
    }

    #[test]
    fn a_directive_split_across_chunks_is_held_back_until_it_closes() {
        let mut s = Stream::new();
        assert_eq!(s.feed("Now see ["), vec![Event::Text("Now see ".into())]);
        assert_eq!(s.feed("[mark L3 \"one"), vec![]);
        assert_eq!(s.feed(" decision\" goal]] ok"), vec![Event::Action(Action::Mark { at: t(3, "one decision"), role: Role::Goal }), Event::Text(" ok".into())]);
        assert_eq!(s.feed("tail [[show L1"), vec![Event::Text("tail ".into())]);
        assert_eq!(s.finish(), vec![Event::Text("[[show L1".into())], "an unclosed directive at the end comes out as text");
    }

    #[test]
    fn a_runaway_open_bracket_does_not_swallow_the_reply() {
        let mut s = Stream::new();
        let long = format!("[[{}", "x".repeat(400));
        let got = s.feed(&long);
        assert_eq!(got, vec![Event::Text(long.clone())]);
    }

    #[test]
    fn a_tour_groups_words_and_actions_under_steps_and_rebuilds_the_board() {
        let tour = Tour::from_text("Intro words.\n[[step One]]\n[[show L1-L2]]\nFirst  step\nwords.\n[[step Two]]\n[[clear]]\n[[mark L5 \"x\" risk]]\nSecond.\n[[step Empty]]\n");
        assert_eq!(tour.steps.len(), 3);
        assert_eq!((tour.steps[0].title.as_str(), tour.steps[0].say.as_str()), ("", "Intro words."));
        assert_eq!((tour.steps[1].title.as_str(), tour.steps[1].say.as_str()), ("One", "First step words."));
        assert_eq!(tour.board(1), vec![&Action::Show { from: 1, to: 2 }]);
        assert_eq!(tour.board(2), vec![&Action::Mark { at: t(5, "x"), role: Role::Risk }], "clear wipes what earlier steps drew");
        assert_eq!(tour.steps[2].actions[0].line(), None);
    }

    #[test]
    fn line_and_section_mentions_become_links_and_name_their_sections() {
        let src = "# Top\n\ntext\n\n## The answer\n\nmore\ntext\n\n## Not proven\n\nend\n";
        let doc = Doc::parse(src);
        let reply = "See [\u{a7} The answer] and L7-L8, also L12. Not L99, not URL1, not \x60L7\x60. [\u{a7} Missing one].";
        let linked = linkify(reply, &doc);
        assert_eq!(
            linked,
            "See [\u{a7} The answer](gloss:section/1) and [L7\u{2013}L8](gloss:lines/7-8), also [L12](gloss:lines/12-12). Not L99, not URL1, not \x60L7\x60. [\u{a7} Missing one]."
        );
        assert_eq!(sections_used(reply, &doc), vec![1, 2]);
        assert_eq!(resolve("gloss:lines/7-8", &doc), Some((7, 8)));
        assert_eq!(resolve("gloss:section/1", &doc), Some((5, 9)));
        assert_eq!(resolve("gloss:section/9", &doc), None);
        assert_eq!(resolve("https://x", &doc), None);
    }
}
