//! The scorer: 0-100 in four parts of 25. Every deduction names its line and its reason.
//! Markdown quality and Structure are decided by code. Goal and Point are decided by rules here, and
//! can be replaced by Claude's judgement (see judge_prompt / parse_judgement).

use crate::doc::{Block, Doc, Kind, RichText};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const PART_MAX: u32 = 25;
const TICK: char = '\x60';

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Part {
    Markdown,
    Goal,
    Point,
    Structure,
}

impl Part {
    pub fn title(self) -> &'static str {
        match self {
            Part::Markdown => "Markdown quality",
            Part::Goal => "Goal",
            Part::Point => "Point",
            Part::Structure => "Structure",
        }
    }
    pub fn question(self) -> &'static str {
        match self {
            Part::Markdown => "Is the Markdown itself correct?",
            Part::Goal => "Do the first lines say what the file is about and what it wants?",
            Part::Point => "Does it get to the point, without filler and repetition?",
            Part::Structure => "Can a reader find their way through it?",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Judge {
    Rules,
    Claude,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deduction {
    pub line: usize,
    pub points: u32,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartScore {
    pub part: Part,
    pub score: u32,
    pub judge: Judge,
    pub deductions: Vec<Deduction>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Score {
    pub total: u32,
    pub parts: Vec<PartScore>,
}

impl Score {
    pub fn part(&self, p: Part) -> &PartScore {
        self.parts.iter().find(|x| x.part == p).expect("all four parts are present")
    }
    /// Swaps in a part judged elsewhere (Claude) and recomputes the total.
    pub fn replace(&mut self, part: PartScore) {
        if let Some(slot) = self.parts.iter_mut().find(|x| x.part == part.part) {
            *slot = part;
        }
        self.total = self.parts.iter().map(|p| p.score).sum();
    }
    pub fn to_markdown(&self, name: &str) -> String {
        let mut s = format!("# Score: {} / 100 for {}\n\n", self.total, name);
        s.push_str("| Part | Score | Judged by |\n|---|---:|---|\n");
        for p in &self.parts {
            let by = if p.judge == Judge::Claude { "Claude" } else { "rules in code" };
            s.push_str(&format!("| {} | {} / {} | {} |\n", p.part.title(), p.score, PART_MAX, by));
        }
        for p in &self.parts {
            s.push_str(&format!("\n## {}: {} / {}\n\n", p.part.title(), p.score, PART_MAX));
            if p.deductions.is_empty() {
                s.push_str("No deductions.\n");
            }
            for d in &p.deductions {
                s.push_str(&format!("- line {}: -{}  {}\n", d.line, d.points, d.reason));
            }
        }
        s
    }
}

/// Collects deductions for one part. A rule stops costing points at its cap; later hits are still listed.
struct Tally {
    part: Part,
    deductions: Vec<Deduction>,
    used: HashMap<&'static str, u32>,
}

impl Tally {
    fn new(part: Part) -> Self {
        Tally { part, deductions: Vec::new(), used: HashMap::new() }
    }
    fn take(&mut self, rule: &'static str, cap: u32, line: usize, points: u32, reason: String) {
        let used = self.used.entry(rule).or_insert(0);
        let give = points.min(cap.saturating_sub(*used));
        *used += give;
        if give > 0 {
            self.deductions.push(Deduction { line: line.max(1), points: give, reason });
        } else if self.deductions.len() < 200 {
            self.deductions.push(Deduction { line: line.max(1), points: 0, reason: format!("{reason} (no more points taken: this kind of fault has reached its limit of {cap})") });
        }
    }
    fn finish(mut self) -> PartScore {
        self.deductions.sort_by_key(|d| d.line);
        let lost: u32 = self.deductions.iter().map(|d| d.points).sum();
        PartScore { part: self.part, score: PART_MAX.saturating_sub(lost), judge: Judge::Rules, deductions: self.deductions }
    }
}

/// A run of prose with its source lines.
struct Prose<'a> {
    line: usize,
    end_line: usize,
    text: &'a str,
    in_list: bool,
}

fn collect_prose<'a>(blocks: &'a [Block], in_list: bool, out: &mut Vec<Prose<'a>>) {
    for b in blocks {
        let list = in_list || matches!(b.kind, Kind::Item { .. });
        if matches!(b.kind, Kind::Paragraph)
            && let Some(t) = &b.text {
                out.push(Prose { line: b.line, end_line: b.end_line, text: &t.text, in_list: list });
            }
        collect_prose(&b.children, list, out);
    }
}

fn walk<'a>(blocks: &'a [Block], depth: usize, f: &mut dyn FnMut(&'a Block, usize)) {
    for b in blocks {
        f(b, depth);
        walk(&b.children, depth + 1, f);
    }
}

pub fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).filter(|w| !w.is_empty()).collect()
}

const STOP: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "if", "then", "so", "of", "to", "in", "on", "at", "by", "for", "with", "from", "into", "as", "is", "are",
    "was", "were", "be", "been", "being", "it", "its", "this", "that", "these", "those", "there", "here", "we", "you", "they", "he", "she", "i", "our",
    "your", "their", "his", "her", "my", "me", "us", "them", "not", "no", "do", "does", "did", "done", "have", "has", "had", "can", "could", "will",
    "would", "should", "may", "might", "must", "shall", "than", "too", "very", "also", "just", "about", "over", "under", "up", "down", "out", "off",
    "what", "which", "who", "whom", "when", "where", "why", "how", "all", "any", "each", "every", "some", "such", "only", "own", "same", "both",
    "more", "most", "other", "another", "again", "once", "because", "while", "during", "before", "after", "above", "below", "between", "through",
    "s", "t", "am", "nor", "per", "via", "one", "two", "it's", "that's", "thing", "things", "way", "really",
];

fn stem(word: &str) -> String {
    let mut w = word.to_lowercase();
    if let Some(x) = w.strip_suffix("'s") {
        w = x.to_string();
    }
    if w.chars().count() > 4 {
        for suf in ["ing", "ed", "es", "ly", "s"] {
            if let Some(x) = w.strip_suffix(suf)
                && x.chars().count() >= 3 {
                    w = x.to_string();
                    break;
                }
        }
    }
    w
}

fn content_stems(text: &str) -> Vec<String> {
    words(text).into_iter().map(|w| w.to_lowercase()).filter(|w| !STOP.contains(&w.as_str()) && w.chars().any(|c| c.is_alphabetic())).map(|w| stem(&w)).collect()
}

fn stem_set(text: &str) -> Vec<String> {
    let mut v = content_stems(text);
    v.sort();
    v.dedup();
    v
}

fn overlap(a: &[String], b: &[String]) -> usize {
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                n += 1;
                i += 1;
                j += 1;
            }
        }
    }
    n
}

fn jaccard(a: &[String], b: &[String]) -> f32 {
    let inter = overlap(a, b);
    let union = a.len() + b.len() - inter;
    if union == 0 { 0.0 } else { inter as f32 / union as f32 }
}

const ABBREV: &[&str] = &["e.g", "i.e", "vs", "etc", "mr", "mrs", "dr", "no", "fig", "approx", "st", "inc", "ltd", "cf"];

/// Splits prose into sentences. Returns (byte offset, sentence).
pub fn sentences(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        let mut cut = None;
        if c == '\n' {
            cut = Some(i);
        } else if matches!(c, '.' | '!' | '?') {
            let next = chars.get(k + 1).map(|x| x.1);
            let after = chars[k + 1..].iter().map(|x| x.1).find(|ch| !ch.is_whitespace());
            let boundary = match next {
                None => true,
                Some(n) if n.is_whitespace() => after.map(|a| a.is_uppercase() || a.is_numeric() || matches!(a, '"' | '\'' | '(' | '[' | '*' | TICK)).unwrap_or(true),
                _ => false,
            };
            let last_word = text[start..i].rsplit(|ch: char| ch.is_whitespace()).next().unwrap_or("").to_lowercase();
            let abbreviation = c == '.' && ABBREV.contains(&last_word.trim_matches(|ch: char| !ch.is_alphanumeric() && ch != '.'));
            if boundary && !abbreviation {
                cut = Some(i + c.len_utf8());
            }
        }
        if let Some(end) = cut
            && end > start {
                push_sentence(text, start, end, &mut out);
                start = end;
            }
    }
    push_sentence(text, start, text.len(), &mut out);
    out
}

fn push_sentence<'a>(text: &'a str, from: usize, to: usize, out: &mut Vec<(usize, &'a str)>) {
    let raw = &text[from..to];
    let s = raw.trim();
    if !s.is_empty() {
        out.push((from + raw.len() - raw.trim_start().len(), s));
    }
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Finds the source line (within a..=b) where a piece of rendered text starts. Falls back to line a.
fn locate(lines: &[&str], a: usize, b: usize, piece: &str) -> usize {
    let key = squash(piece);
    if key.is_empty() {
        return a;
    }
    for take in [24usize, 12, 6] {
        let k: String = key.chars().take(take).collect();
        for n in a.max(1)..=b.min(lines.len()) {
            if squash(lines[n - 1]).contains(&k) {
                return n;
            }
        }
    }
    a
}

/// Finds the first source line in a..=b that holds the exact text. Falls back to a.
fn locate_raw(lines: &[&str], a: usize, b: usize, needle: &str) -> usize {
    if needle.is_empty() {
        return a;
    }
    for n in a.max(1)..=b.min(lines.len()) {
        if lines[n - 1].contains(needle) {
            return n;
        }
    }
    a
}

pub fn score(doc: &Doc, source: &str, base_dir: Option<&Path>) -> Score {
    let lines: Vec<&str> = source.lines().collect();
    let mut prose = Vec::new();
    collect_prose(&doc.blocks, false, &mut prose);
    let parts = vec![markdown_quality(doc, &lines, base_dir), goal(doc, &prose), point(&lines, &prose), structure(doc, &prose)];
    let total = parts.iter().map(|p| p.score).sum();
    Score { total, parts }
}

// ---------------------------------------------------------------- Markdown quality

fn strip_container(line: &str) -> &str {
    let mut s = line.trim_start();
    while let Some(rest) = s.strip_prefix('>') {
        s = rest.trim_start();
    }
    s
}

fn fence_of(line: &str) -> Option<(char, usize, &str)> {
    let s = strip_container(line);
    let s = s.trim_start_matches(|c: char| c == '-' || c == '*' || c == '+' || c.is_ascii_digit() || c == '.' || c == ')').trim_start();
    let c = s.chars().next()?;
    if c != TICK && c != '~' {
        return None;
    }
    let n = s.chars().take_while(|x| *x == c).count();
    if n < 3 { None } else { Some((c, n, &s[n..])) }
}

fn has_scheme(url: &str) -> bool {
    match url.find(':') {
        Some(i) if i >= 2 => url[..i].chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.'),
        _ => url.starts_with("//"),
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let hex = |c: u8| (c as char).to_digit(16);
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Why a link target is broken, or None when it is fine (or cannot be checked without the network).
pub fn link_fault(doc: &Doc, url: &str, base_dir: Option<&Path>) -> Option<String> {
    let url = url.trim();
    if url.is_empty() {
        return Some("Link has no target".into());
    }
    if let Some(anchor) = url.strip_prefix('#') {
        if anchor.is_empty() || doc.heading_by_slug(&percent_decode(anchor)).is_some() {
            return None;
        }
        return Some(format!("Link points to a heading that is not in this file: #{anchor}"));
    }
    if has_scheme(url) {
        return None;
    }
    let base = base_dir?;
    let (path_part, frag) = match url.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (url, None),
    };
    let path_part = path_part.split('?').next().unwrap_or(path_part);
    let rel = percent_decode(path_part);
    let target = if Path::new(&rel).is_absolute() { Path::new(&rel).to_path_buf() } else { base.join(&rel) };
    if !target.exists() {
        return Some(format!("Link points to a file that does not exist: {rel}"));
    }
    let frag = frag.filter(|f| !f.is_empty())?;
    let is_md = target.extension().map(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown")).unwrap_or(false);
    let small = std::fs::metadata(&target).map(|m| m.len() < 4_000_000).unwrap_or(false);
    if is_md && small {
        let bytes = std::fs::read(&target).ok()?;
        let other = Doc::parse(&String::from_utf8_lossy(&bytes));
        if other.heading_by_slug(&percent_decode(frag)).is_none() {
            return Some(format!("Link points to a heading that is not in {rel}: #{frag}"));
        }
    }
    None
}

fn table_cells(line: &str) -> usize {
    let s = strip_container(line).trim();
    let s = s.strip_prefix('|').unwrap_or(s);
    let s = s.strip_suffix('|').unwrap_or(s);
    let mut n = 1;
    let mut prev = ' ';
    let mut in_code = false;
    for c in s.chars() {
        if c == TICK {
            in_code = !in_code;
        }
        if c == '|' && prev != '\\' && !in_code {
            n += 1;
        }
        prev = c;
    }
    n
}

fn check_text(t: &mut Tally, doc: &Doc, lines: &[&str], base_dir: Option<&Path>, rt: &RichText, a: usize, b: usize) {
    for (i, url) in rt.links.iter().enumerate() {
        let line = locate_raw(lines, a, b, url);
        if let Some(why) = link_fault(doc, url, base_dir) {
            t.take("broken-link", 12, line, 3, why);
        }
        let label: String = rt.spans.iter().filter(|s| s.style.link == Some(i as u32)).map(|s| &rt.text[s.start..s.end]).collect();
        if label.trim().is_empty() {
            t.take("empty-link-text", 3, line, 1, "Link has no text to click".into());
        }
    }
    for s in &rt.spans {
        if s.style.code {
            continue;
        }
        let piece = &rt.text[s.start..s.end];
        if piece.contains("**") {
            t.take("stray-marker", 4, locate_raw(lines, a, b, "**"), 1, "Bold markers are not closed, so they show as plain characters".into());
        }
        if let Some(i) = piece.find("[^")
            && piece[i..].contains(']') {
                t.take("undefined-footnote", 4, locate_raw(lines, a, b, "[^"), 2, "Footnote is used but never defined".into());
            }
    }
}

fn markdown_quality(doc: &Doc, lines: &[&str], base_dir: Option<&Path>) -> PartScore {
    let mut t = Tally::new(Part::Markdown);
    let line_at = |n: usize| lines.get(n.wrapping_sub(1)).copied().unwrap_or("");

    // Heading order, titles, duplicates.
    let mut prev_level = 0u8;
    let mut h1_seen = 0;
    let mut seen: HashMap<(u8, String), usize> = HashMap::new();
    for (i, h) in doc.headings.iter().enumerate() {
        if i == 0 && h.level != 1 {
            t.take("first-heading", 2, h.line, 2, format!("The first heading is level {}, not a level 1 title", h.level));
        }
        if prev_level != 0 && h.level > prev_level + 1 {
            t.take("heading-jump", 6, h.line, 2, format!("Heading jumps from level {} to level {} (a level is skipped)", prev_level, h.level));
        }
        if h.level == 1 {
            h1_seen += 1;
            if h1_seen > 1 {
                t.take("many-h1", 3, h.line, 1, "More than one level 1 heading; a file has one title".into());
            }
        }
        if h.text.trim().is_empty() {
            t.take("empty-heading", 4, h.line, 2, "Heading has no text".into());
        } else if let Some(first) = seen.insert((h.level, h.text.trim().to_lowercase()), h.line) {
            t.take("dup-heading", 3, h.line, 1, format!("Same heading text as line {first}; links to it are ambiguous"));
        }
        prev_level = h.level;
    }

    // Links, images, tables, code fences, leftover markers.
    walk(&doc.blocks, 0, &mut |b, _| {
        if let Some(rt) = &b.text {
            check_text(&mut t, doc, lines, base_dir, rt, b.line, b.end_line);
        }
        match &b.kind {
            Kind::Table { rows, row_lines, .. } => {
                for (r, row) in rows.iter().enumerate() {
                    let line = row_lines.get(r).copied().unwrap_or(b.line);
                    for cell in row {
                        check_text(&mut t, doc, lines, base_dir, cell, line, line);
                    }
                }
                let want = table_cells(line_at(b.line));
                for &line in row_lines.iter().skip(1) {
                    let got = table_cells(line_at(line));
                    if got != want {
                        t.take("table-cells", 4, line, 1, format!("Table row has {got} cells; the header has {want}"));
                    }
                }
            }
            Kind::Images(imgs) => {
                for im in imgs {
                    let line = locate_raw(lines, b.line, b.end_line, &im.url);
                    if im.alt.trim().is_empty() {
                        t.take("image-alt", 3, line, 1, "Image has no alternative text".into());
                    }
                    if !has_scheme(&im.url)
                        && let Some(why) = link_fault(doc, &im.url, base_dir) {
                            t.take("broken-image", 9, line, 3, why.replace("Link points to", "Image points to").replace("Link has", "Image has"));
                        }
                }
            }
            Kind::Code { .. } => {
                if let Some((c, n, _)) = fence_of(line_at(b.line)) {
                    let closed = b.end_line > b.line
                        && fence_of(line_at(b.end_line)).map(|(c2, n2, rest)| c2 == c && n2 >= n && rest.trim().is_empty()).unwrap_or(false);
                    if !closed {
                        t.take("open-fence", 10, b.line, 5, "Code block is opened here and never closed; the rest of the file becomes code".into());
                    }
                }
            }
            _ => {}
        }
    });

    // Footnote definitions that nothing points at (read from the source, outside code fences).
    let mut in_fence: Option<(char, usize)> = None;
    let mut defs: Vec<(String, usize)> = Vec::new();
    let mut body = String::new();
    for (i, l) in lines.iter().enumerate() {
        if let Some((c, n, rest)) = fence_of(l) {
            match in_fence {
                None => in_fence = Some((c, n)),
                Some((c0, n0)) if c == c0 && n >= n0 && rest.trim().is_empty() => in_fence = None,
                _ => {}
            }
            continue;
        }
        if in_fence.is_some() {
            continue;
        }
        if let Some(rest) = l.trim_start().strip_prefix("[^")
            && let Some((name, after)) = rest.split_once("]:") {
                defs.push((name.to_string(), i + 1));
                body.push_str(after);
                body.push('\n');
                continue;
            }
        body.push_str(l);
        body.push('\n');
    }
    for (name, line) in defs {
        if !body.contains(&format!("[^{name}]")) {
            t.take("unused-footnote", 3, line, 1, format!("Footnote [^{name}] is defined but never used"));
        }
    }
    t.finish()
}

// ---------------------------------------------------------------- Goal

const ABOUT_WORDS: &[&str] = &[
    "purpose", "goal", "aim", "objective", "summary", "overview", "tl;dr", "tldr", "describes", "explains", "records", "reports", "covers", "answers",
    "shows", "lists", "defines", "compares", "proposes", "documents", "verdict", "finding", "findings", "result", "results", "status", "brief",
];
const ABOUT_PHRASES: &[&str] = &[
    "this document", "this file", "this report", "this brief", "this page", "this note", "this plan", "this guide", "this readme", "this is ",
    "in short", "what this is", "the point", "this spec", "this proposal", "this checklist",
];
const ASK_WORDS: &[&str] = &[
    "must", "need", "needs", "needed", "should", "please", "decide", "decision", "approve", "review", "build", "fix", "want", "wants", "recommend",
    "recommends", "recommendation", "required", "requires", "deliver", "action", "actions", "request", "ask", "asks", "todo", "verdict", "proposal",
    "propose", "choose", "pick",
];
const ASK_PHRASES: &[&str] = &["so that", "in order to", "how to", "next step", "finished when", "done when", "you will", "your job", "we will", "the goal"];
const THROAT: &[&str] = &[
    "in this document", "in this file i", "in today's", "as we all know", "it is important to note", "it goes without saying", "before we begin",
    "before diving", "before we dive", "let me start", "first of all", "i would like to", "over the years", "historically", "since the dawn",
    "in recent years", "in the modern world", "there are many", "it is no secret", "as everyone knows", "when it comes to", "we live in",
];
const GENERIC_TITLES: &[&str] = &["notes", "document", "readme", "untitled", "report", "draft", "misc", "stuff", "thoughts", "file", "doc", "todo"];

fn goal(doc: &Doc, prose: &[Prose]) -> PartScore {
    let mut t = Tally::new(Part::Goal);
    if doc.blocks.is_empty() {
        t.take("empty", 25, 1, 25, "The file is empty; it says nothing about its goal".into());
        return t.finish();
    }
    let first = doc.blocks.iter().find(|b| !matches!(b.kind, Kind::FrontMatter { .. }));
    let title = match first {
        Some(b) if matches!(b.kind, Kind::Heading { .. }) => b.text.as_ref().map(|x| x.text.clone()),
        _ => None,
    };
    let first_line = first.map(|b| b.line).unwrap_or(1);
    match &title {
        None => t.take("no-title", 5, first_line, 5, "The file does not start with a title heading".into()),
        Some(x) => {
            let w = words(x);
            if w.len() < 2 || (w.len() <= 2 && w.iter().all(|x| GENERIC_TITLES.contains(&x.to_lowercase().as_str()))) {
                t.take("weak-title", 2, first_line, 2, format!("The title \"{}\" does not say what the file is about", x.trim()));
            }
        }
    }
    // The opening: prose until 120 words are read.
    let mut opening = String::new();
    let mut count = 0;
    for p in prose {
        if count >= 120 {
            break;
        }
        let w = words(p.text);
        let room = 120 - count;
        opening.push_str(&w.iter().take(room).copied().collect::<Vec<_>>().join(" "));
        opening.push(' ');
        count += w.len().min(room);
    }
    let Some(first_prose) = prose.first() else {
        t.take("no-prose", 18, first_line, 18, "The file has no sentences that say what it is for".into());
        return t.finish();
    };
    let open_line = first_prose.line;
    if open_line > first_line + 12 {
        t.take("late-start", 4, open_line, 4, format!("The first sentence is at line {open_line}; a reader meets structure before purpose"));
    }
    let low = format!(" {} {} ", title.clone().unwrap_or_default().to_lowercase(), opening.to_lowercase());
    let low_words = words(&low);
    let has = |ws: &[&str], phrases: &[&str]| low_words.iter().any(|w| ws.contains(w)) || phrases.iter().any(|p| low.contains(p));
    if !has(ABOUT_WORDS, ABOUT_PHRASES) {
        t.take("no-about", 7, open_line, 7, "The first 120 words do not say what this file is (no statement of purpose)".into());
    }
    if !has(ASK_WORDS, ASK_PHRASES) {
        t.take("no-ask", 6, open_line, 6, "The first 120 words do not say what the file wants (no ask, decision or next step)".into());
    }
    if let Some((_, s)) = sentences(first_prose.text).first() {
        let sl = s.to_lowercase();
        if THROAT.iter().any(|p| sl.contains(p)) {
            t.take("throat", 3, first_prose.line, 3, "The first sentence warms up instead of saying the point".into());
        }
        let n = words(s).len();
        if n > 40 {
            t.take("long-first", 2, first_prose.line, 2, format!("The first sentence has {n} words; the point is hard to find"));
        }
    }
    t.finish()
}

// ---------------------------------------------------------------- Point

const FILLER: &[&str] = &[
    "it is important to note", "it should be noted", "needless to say", "in order to", "due to the fact that", "at this point in time",
    "at the end of the day", "as a matter of fact", "for all intents and purposes", "with regard to", "with respect to", "basically", "essentially",
    "literally", "obviously", "of course", "it goes without saying", "as previously mentioned", "as mentioned above", "as mentioned earlier",
    "as stated earlier", "as stated above", "to reiterate", "in other words", "that is to say", "as you can see", "as we know", "it is worth noting",
    "it is worth mentioning", "i think that", "i believe that", "in my opinion", "kind of", "sort of", "more or less", "and so on", "and so forth",
    "the fact that", "in the event that", "when all is said and done", "last but not least", "first and foremost", "each and every",
    "at the present time", "in the process of", "has the ability to", "for the purpose of", "on a daily basis", "in the near future",
    "take into consideration", "come to the conclusion", "to be honest", "as i said", "once again", "let me explain", "what i mean is",
    "to put it another way", "to put it simply", "simply put", "all in all", "the bottom line is", "it is clear that", "it is true that",
    "there is no doubt", "a wide variety of", "in a way", "to some extent", "generally speaking", "by and large", "it can be said that",
    "it could be argued", "at its core", "when you think about it", "the thing is", "truth be told", "that being said", "having said that",
    "with that said",
];
const HEDGES: &[&str] = &["might", "may", "could", "perhaps", "possibly", "maybe", "somewhat", "seems", "appears", "arguably", "probably", "likely", "presumably"];

fn point(lines: &[&str], prose: &[Prose]) -> PartScore {
    let mut t = Tally::new(Part::Point);
    let total_words: usize = prose.iter().map(|p| words(p.text).len()).sum();
    if total_words == 0 {
        t.take("empty", 25, 1, 25, "There are no sentences to make a point".into());
        return t.finish();
    }
    // Filler phrases, long sentences, hedging.
    let mut sentence_count = 0usize;
    let mut sentence_words = 0usize;
    for p in prose {
        let low = p.text.to_lowercase();
        for f in FILLER {
            let mut from = 0;
            while let Some(i) = low[from..].find(f) {
                let at = from + i;
                let before_ok = !low[..at].chars().next_back().map(|c| c.is_alphanumeric()).unwrap_or(false);
                let after_ok = !low[at + f.len()..].chars().next().map(|c| c.is_alphanumeric()).unwrap_or(false);
                if before_ok && after_ok {
                    t.take("filler", 8, locate(lines, p.line, p.end_line, &low[at..]), 1, format!("Filler: \"{f}\" adds words, not meaning"));
                }
                from = at + f.len();
            }
        }
        for (_, s) in sentences(p.text) {
            let w = words(s);
            if w.len() < 3 {
                continue;
            }
            sentence_count += 1;
            sentence_words += w.len();
            if w.len() > 40 {
                t.take("long-sentence", 5, locate(lines, p.line, p.end_line, s), 1, format!("Sentence has {} words; split it", w.len()));
            }
            let hedges = w.iter().filter(|x| HEDGES.contains(&x.to_lowercase().as_str())).count();
            if hedges >= 3 {
                t.take("hedging", 3, locate(lines, p.line, p.end_line, s), 1, format!("Sentence hedges {hedges} times; say what is known"));
            }
        }
    }
    if sentence_count >= 5 {
        let avg = sentence_words as f32 / sentence_count as f32;
        if avg > 25.0 {
            t.take("avg-sentence", 2, prose[0].line, 2, format!("Sentences average {avg:.0} words; under 20 reads faster"));
        }
    }
    // Paragraphs that say an earlier paragraph again.
    let sets: Vec<(usize, Vec<String>)> = prose.iter().enumerate().map(|(i, p)| (i, stem_set(p.text))).filter(|(_, s)| s.len() >= 8).collect();
    let window = if sets.len() > 1500 { 300 } else { sets.len() };
    let mut repeated = vec![false; prose.len()];
    for k in 1..sets.len() {
        let (i, a) = &sets[k];
        let mut best: Option<(f32, usize)> = None;
        for (j, b) in sets[k.saturating_sub(window)..k].iter() {
            let s = jaccard(a, b);
            if s >= 0.5 && best.map(|x| s > x.0).unwrap_or(true) {
                best = Some((s, *j));
            }
        }
        if let Some((s, j)) = best {
            repeated[*i] = true;
            t.take("repeat-paragraph", 12, prose[*i].line, 3, format!("Says the same as line {} again ({:.0}% of its words repeat)", prose[j].line, s * 100.0));
        }
    }
    // Sentences that repeat an earlier sentence (outside the paragraphs already counted).
    let mut seen: Vec<(Vec<String>, usize)> = Vec::new();
    for (i, p) in prose.iter().enumerate() {
        for (_, s) in sentences(p.text) {
            let set = stem_set(s);
            if set.len() < 5 {
                continue;
            }
            let line = locate(lines, p.line, p.end_line, s);
            if !repeated[i] {
                let from = seen.len().saturating_sub(400);
                if let Some((_, first)) = seen[from..].iter().find(|(other, _)| jaccard(&set, other) >= 0.7) {
                    t.take("repeat-sentence", 8, line, 2, format!("Repeats the sentence at line {first}"));
                }
            }
            seen.push((set, line));
        }
    }
    // How many words are new in any 100-word stretch.
    let all: Vec<String> = prose.iter().flat_map(|p| content_stems(p.text)).collect();
    if all.len() >= 100 {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut sum = 0f64;
        let mut n = 0usize;
        for i in 0..all.len() {
            *counts.entry(all[i].as_str()).or_insert(0) += 1;
            if i >= 100 {
                let old = all[i - 100].as_str();
                if let Some(c) = counts.get_mut(old) {
                    *c -= 1;
                    if *c == 0 {
                        counts.remove(old);
                    }
                }
            }
            if i >= 99 {
                sum += counts.len() as f64 / 100.0;
                n += 1;
            }
        }
        let variety = sum / n as f64;
        if variety < 0.50 {
            t.take("variety", 6, prose[0].line, 6, format!("The same words keep coming back: only {:.0}% of the words in any 100-word stretch are different", variety * 100.0));
        } else if variety < 0.60 {
            t.take("variety", 6, prose[0].line, 3, format!("Words repeat often: {:.0}% of the words in any 100-word stretch are different (70% is normal)", variety * 100.0));
        }
    }
    t.finish()
}

// ---------------------------------------------------------------- Structure

fn structure(doc: &Doc, prose: &[Prose]) -> PartScore {
    let mut t = Tally::new(Part::Structure);
    let total_words: usize = doc.word_count;
    if doc.blocks.is_empty() {
        t.take("empty", 25, 1, 25, "The file is empty".into());
        return t.finish();
    }
    if doc.headings.is_empty() && total_words >= 300 {
        t.take("no-headings", 8, 1, 8, format!("{total_words} words and no headings; a reader cannot skip to a part"));
    }
    // Words that sit directly under each heading (before the next heading of any level).
    let mut direct: Vec<usize> = vec![0; doc.headings.len()];
    for u in &doc.units {
        if u.is_code {
            continue;
        }
        if let Some(i) = doc.headings.iter().rposition(|h| h.block <= u.top_block)
            && doc.headings[i].block != u.top_block {
                direct[i] += crate::doc::count_words(&u.text);
            }
    }
    for (i, h) in doc.headings.iter().enumerate() {
        let next = doc.headings.get(i + 1);
        let has_blocks = match next {
            Some(n) => n.block > h.block + 1,
            None => doc.blocks.len() > h.block + 1,
        };
        let opens_subsection = next.map(|n| n.level > h.level).unwrap_or(false);
        if !has_blocks && !opens_subsection {
            t.take("empty-section", 6, h.line, 2, format!("Section \"{}\" is empty", h.text.trim()));
        }
        if direct[i] > 500 {
            t.take("long-section", 6, h.line, 2, format!("Section \"{}\" runs {} words without a sub-heading", h.text.trim(), direct[i]));
        }
        let hw = words(&h.text).len();
        if hw > 14 {
            t.take("long-heading", 3, h.line, 1, format!("Heading has {hw} words; a heading is a label, not a sentence"));
        }
        if h.level >= 5 {
            t.take("deep-heading", 2, h.line, 1, format!("Heading level {} is too deep to follow", h.level));
        }
    }
    for p in prose {
        let n = words(p.text).len();
        if !p.in_list && n > 120 {
            t.take("wall", 5, p.line, 1, format!("Paragraph has {n} words; break it up or use a list"));
        }
    }
    let mut has_list = false;
    let mut has_table = false;
    walk(&doc.blocks, 0, &mut |b, depth| match &b.kind {
        Kind::List { .. } => {
            has_list = true;
            if depth >= 6 {
                t.take("deep-list", 2, b.line, 1, "List is nested four levels deep".into());
            }
        }
        Kind::Table { rows, row_lines, .. } => {
            has_table = true;
            let cols = rows.first().map(|r| r.len()).unwrap_or(0);
            if cols > 7 {
                t.take("wide-table", 2, b.line, 1, format!("Table has {cols} columns; it will not fit a page"));
            }
            for (r, row) in rows.iter().enumerate() {
                for cell in row {
                    let n = words(&cell.text).len();
                    if n > 60 {
                        t.take("long-cell", 3, row_lines.get(r).copied().unwrap_or(b.line), 1, format!("A table cell holds {n} words; tables are for short values"));
                    }
                }
            }
        }
        _ => {}
    });
    if total_words >= 1200 && !has_list && !has_table {
        t.take("no-lists", 2, 1, 2, format!("{total_words} words with no list and no table"));
    }
    let min = doc.headings.iter().map(|h| h.level).filter(|l| *l > 1).min().unwrap_or(2);
    let tops: Vec<&crate::doc::Heading> = doc.headings.iter().filter(|h| h.level == min).collect();
    if tops.len() >= 3 && total_words >= 600 {
        for h in tops {
            let section_words: usize =
                doc.units.iter().filter(|u| !u.is_code && u.top_block > h.block && u.top_block <= h.end_block).map(|u| crate::doc::count_words(&u.text)).sum();
            if section_words * 10 > total_words * 7 {
                t.take("lopsided", 2, h.line, 2, format!("Section \"{}\" holds {}% of the file; the other sections are stubs", h.text.trim(), section_words * 100 / total_words.max(1)));
            }
        }
    }
    t.finish()
}

// ---------------------------------------------------------------- Claude's judgement of Goal and Point

/// The source with line numbers, as Claude sees it.
pub fn numbered(source: &str, max_bytes: usize) -> String {
    let total = source.lines().count();
    let mut out = String::new();
    for (i, l) in source.lines().enumerate() {
        if out.len() + l.len() > max_bytes {
            out.push_str(&format!("[file cut here at line {} of {}]\n", i + 1, total));
            break;
        }
        out.push_str(&format!("L{}: {}\n", i + 1, l));
    }
    out
}

pub fn judge_prompt() -> &'static str {
    "Judge this file on two things. Reply with one JSON object and nothing else.\n\
     GOAL (25 points): do the first lines say what the file is about and what it wants from the reader?\n\
     POINT (25 points): does it get to the point, or does it circle with filler, repetition and too many words?\n\
     Start each at 25 and take points off. Every deduction names the line it is about (the L number), the points (1 to 10, whole numbers) and the reason in one short plain sentence.\n\
     Shape: {\"goal\":{\"deductions\":[{\"line\":3,\"points\":4,\"reason\":\"...\"}]},\"point\":{\"deductions\":[...]}}\n\
     An empty deductions list means full marks. Be strict and specific; do not praise."
}

#[derive(Deserialize)]
struct RawDeduction {
    line: Option<i64>,
    points: Option<f64>,
    reason: Option<String>,
}
#[derive(Deserialize)]
struct RawPart {
    #[serde(default)]
    deductions: Vec<RawDeduction>,
}
#[derive(Deserialize)]
struct RawJudgement {
    goal: RawPart,
    point: RawPart,
}

/// Reads Claude's JSON (it may sit inside other text or a code fence). Scores are recomputed from the deductions.
pub fn parse_judgement(reply: &str, line_count: usize) -> Result<(PartScore, PartScore), String> {
    let start = reply.find('{').ok_or("no JSON object in the reply")?;
    let end = reply.rfind('}').ok_or("no JSON object in the reply")?;
    if end < start {
        return Err("no JSON object in the reply".into());
    }
    let raw: RawJudgement = serde_json::from_str(&reply[start..=end]).map_err(|e| format!("the reply is not the JSON shape asked for: {e}"))?;
    let build = |part: Part, raw: RawPart| {
        let mut deductions: Vec<Deduction> = raw
            .deductions
            .into_iter()
            .filter_map(|d| {
                let reason = d.reason?.trim().to_string();
                let points = d.points?.round().clamp(0.0, 25.0) as u32;
                if reason.is_empty() || points == 0 {
                    return None;
                }
                let line = d.line.unwrap_or(1).clamp(1, line_count.max(1) as i64) as usize;
                Some(Deduction { line, points, reason })
            })
            .collect();
        deductions.sort_by_key(|d| d.line);
        let lost: u32 = deductions.iter().map(|d| d.points).sum();
        PartScore { part, score: PART_MAX.saturating_sub(lost), judge: Judge::Claude, deductions }
    };
    Ok((build(Part::Goal, raw.goal), build(Part::Point, raw.point)))
}
