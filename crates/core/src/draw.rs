//! Some parts of a Markdown file are not known to the window's renderer: footnotes, front matter, alerts,
//! details, definition lists, marked text, a few HTML tags, emoji codes. This turns each such part into
//! Markdown the renderer can draw. The source lines stay the truth; this is only what is shown.
use crate::doc::{Block, Kind};
use std::collections::HashMap;

/// What to draw for one block, when its source cannot be drawn as it is.
#[derive(Debug, PartialEq)]
pub struct Drawn {
    pub text: String,
    /// Phrases written as ==phrase== in the source: the window puts the marker colour behind them.
    pub marked: Vec<String>,
}

/// The footnote names of a file and the number each one shows.
pub fn notes(blocks: &[Block]) -> HashMap<String, usize> {
    blocks.iter().filter_map(|b| if let Kind::FootnoteDef { name, index } = &b.kind { Some((name.clone(), *index)) } else { None }).collect()
}

/// None when the source of the block can be drawn as it is.
pub fn drawable(block: &Block, src: &str, notes: &HashMap<String, usize>) -> Option<Drawn> {
    let table = matches!(block.kind, Kind::Table { .. });
    let base = match &block.kind {
        Kind::Code { .. } => return None,
        Kind::Html { source } => return Some(Drawn { text: format!("\x60\x60\x60html\n{}\n\x60\x60\x60\n", source.trim_end()), marked: Vec::new() }),
        Kind::FrontMatter { pairs } => return Some(Drawn { text: front_matter(pairs, src), marked: Vec::new() }),
        Kind::Alert { label } => alert(src, label),
        Kind::FootnoteDef { index, .. } => footnote(src, *index),
        Kind::Details => details(src),
        Kind::DefTerm => format!("**{}**\n", src.trim()),
        Kind::DefDetails => definition(src),
        _ => src.to_string(),
    };
    let (text, marked) = inline(&base, notes, table);
    if text == src { None } else { Some(Drawn { text, marked }) }
}

fn front_matter(pairs: &[(String, String)], src: &str) -> String {
    if pairs.is_empty() {
        return format!("\x60\x60\x60yaml\n{}\n\x60\x60\x60\n", src.trim().trim_matches('-').trim());
    }
    let cell = |s: &str| s.replace('|', "\\|").replace('\n', " ");
    let mut out = String::from("| Field | Value |\n|---|---|\n");
    for (k, v) in pairs {
        out.push_str(&format!("| {} | {} |\n", cell(k), cell(v)));
    }
    out
}

fn alert(src: &str, label: &str) -> String {
    let mut out = String::new();
    let mut done = false;
    for line in src.split_inclusive('\n') {
        if !done
            && let (Some(a), Some(b)) = (line.find("[!"), line.find(']'))
                && a < b {
                    done = true;
                    let rest = line[b + 1..].trim();
                    out.push_str(&format!("{}**{}**\n>\n", &line[..a], label));
                    if !rest.is_empty() {
                        out.push_str(&format!("> {rest}\n"));
                    }
                    continue;
                }
        out.push_str(line);
    }
    out
}

fn footnote(src: &str, index: usize) -> String {
    let Some(at) = src.find("]:") else { return src.to_string() };
    let mut out = format!("**{index}.** ");
    for (n, line) in src[at + 2..].lines().enumerate() {
        if n > 0 {
            out.push('\n');
        }
        out.push_str(line.trim_start());
    }
    out.push('\n');
    out
}

fn details(src: &str) -> String {
    let mut out = String::new();
    for line in src.lines() {
        let t = line.trim();
        let low = t.to_ascii_lowercase();
        if let (Some(a), Some(b)) = (low.find("<summary>"), low.find("</summary>"))
            && a + 9 <= b {
                out.push_str(&format!("**{}**\n\n", t[a + 9..b].trim()));
                continue;
            }
        if low.starts_with("<details") || low == "</details>" {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn definition(src: &str) -> String {
    let mut out = String::new();
    for (n, line) in src.lines().enumerate() {
        let t = if n == 0 { line.trim_start().trim_start_matches(':').trim_start() } else { line.trim_start() };
        out.push_str("> ");
        out.push_str(t);
        out.push('\n');
    }
    out
}

fn inline(text: &str, notes: &HashMap<String, usize>, table: bool) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut marked = Vec::new();
    let mut fence: Option<&str> = None;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        let mark = if t.starts_with("\x60\x60\x60") {
            Some("\x60\x60\x60")
        } else if t.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        };
        if let Some(open) = fence {
            if mark == Some(open) {
                fence = None;
            }
            out.push_str(line);
        } else if mark.is_some() {
            fence = mark;
            out.push_str(line);
        } else {
            inline_line(line, notes, table, &mut out, &mut marked);
        }
    }
    (out, marked)
}

fn inline_line(line: &str, notes: &HashMap<String, usize>, table: bool, out: &mut String, marked: &mut Vec<String>) {
    let b = line.as_bytes();
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        match b[i] {
            b'\x60' => {
                let n = rest.bytes().take_while(|c| *c == b'\x60').count();
                let close = find_run(&rest[n..], n).map_or(n, |p| n + p + n);
                out.push_str(&rest[..close]);
                i += close;
            }
            b'[' if rest.starts_with("[^") => {
                let number = rest.find(']').filter(|end| !rest[end + 1..].starts_with(':')).and_then(|end| notes.get(&rest[2..end]).map(|n| (end, *n)));
                if let Some((end, n)) = number {
                    out.push_str(&format!("[[{n}]](gloss:note/{n})"));
                    i += end + 1;
                } else {
                    out.push('[');
                    i += 1;
                }
            }
            b'=' if rest.starts_with("==") => {
                let inner = rest[2..].find("==").map(|end| &rest[2..2 + end]).filter(|inner| !inner.trim().is_empty() && !inner.starts_with('='));
                if let Some(inner) = inner {
                    marked.push(inner.replace(['*', '_', '\x60'], ""));
                    out.push_str(inner);
                    i += inner.len() + 4;
                } else {
                    out.push('=');
                    i += 1;
                }
            }
            b'<' => match tag(rest, table, out) {
                Some(n) => i += n,
                None => {
                    out.push('<');
                    i += 1;
                }
            },
            b':' => {
                let emoji = rest[1..]
                    .find(':')
                    .map(|end| &rest[1..1 + end])
                    .filter(|name| !name.is_empty() && name.len() <= 40 && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'+' | b'-')))
                    .and_then(|name| emojis::get_by_shortcode(name).map(|e| (name.len(), e)));
                if let Some((len, e)) = emoji {
                    out.push_str(e.as_str());
                    i += len + 2;
                } else {
                    out.push(':');
                    i += 1;
                }
            }
            _ => {
                let c = rest.chars().next().unwrap_or(' ');
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
}

/// Where the next run of exactly n backticks starts.
fn find_run(s: &str, n: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\x60' {
            let len = b[i..].iter().take_while(|c| **c == b'\x60').count();
            if len == n {
                return Some(i);
            }
            i += len;
        } else {
            i += 1;
        }
    }
    None
}

/// One HTML tag at the start of "rest", written as Markdown. Returns how many bytes of the source it used.
fn tag(rest: &str, table: bool, out: &mut String) -> Option<usize> {
    let end = rest.find('>').filter(|end| *end <= 400)?;
    let raw = &rest[1..end];
    let low = raw.trim().to_ascii_lowercase();
    let after = &rest[end + 1..];
    let simple = match low.trim_end_matches('/').trim() {
        "br" => Some(if table { " " } else { "  \n" }),
        "b" | "/b" | "strong" | "/strong" => Some("**"),
        "i" | "/i" | "em" | "/em" => Some("*"),
        "code" | "/code" | "kbd" | "/kbd" => Some("\x60"),
        _ => None,
    };
    if let Some(s) = simple {
        out.push_str(s);
        return Some(end + 1);
    }
    match low.split_whitespace().next().unwrap_or("") {
        name @ ("sub" | "sup") => {
            let close = format!("</{name}>");
            let stop = after.to_ascii_lowercase().find(&close)?;
            out.push_str(&script(&after[..stop], name == "sup"));
            Some(end + 1 + stop + close.len())
        }
        "a" => {
            let href = attr(raw, "href")?;
            let stop = after.to_ascii_lowercase().find("</a>")?;
            out.push_str(&format!("[{}]({})", &after[..stop], href));
            Some(end + 1 + stop + 4)
        }
        "img" => {
            let src = attr(raw, "src")?;
            out.push_str(&format!("![{}]({})", attr(raw, "alt").unwrap_or_default(), src));
            Some(end + 1)
        }
        _ => None,
    }
}

fn attr(raw: &str, name: &str) -> Option<String> {
    let at = raw.to_ascii_lowercase().find(&format!("{name}="))?;
    let v = &raw[at + name.len() + 1..];
    let q = v.chars().next()?;
    if q == '"' || q == '\'' {
        let e = v[1..].find(q)?;
        Some(v[1..1 + e].to_string())
    } else {
        Some(v.split_whitespace().next()?.trim_end_matches('/').to_string())
    }
}

/// Small raised or lowered characters, where Unicode has them.
fn script(s: &str, up: bool) -> String {
    const KEYS: &str = "0123456789+-=()";
    let table: Vec<char> = if up { "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾".chars().collect() } else { "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎".chars().collect() };
    let mapped: Option<String> = s.chars().map(|c| KEYS.chars().position(|k| k == c).and_then(|p| table.get(p).copied())).collect();
    mapped.unwrap_or_else(|| format!("{}{s}", if up { '^' } else { '_' }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;

    fn drawn(source: &str) -> Vec<Drawn> {
        let doc = Doc::parse(source);
        let notes = notes(&doc.blocks);
        let lines: Vec<&str> = source.split_inclusive('\n').collect();
        doc.blocks
            .iter()
            .map(|b| {
                let src: String = lines[b.line - 1..b.end_line.min(lines.len())].concat();
                drawable(b, &src, &notes).unwrap_or(Drawn { text: src, marked: Vec::new() })
            })
            .collect()
    }

    fn all(source: &str) -> String {
        drawn(source).into_iter().map(|d| d.text).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn a_footnote_is_a_numbered_link_and_a_numbered_note() {
        let t = all("Water is wet.[^w]\n\n[^w]: Says who.\n");
        assert!(t.contains("[[1]](gloss:note/1)"), "{t}");
        assert!(t.contains("**1.** Says who."), "{t}");
    }

    #[test]
    fn front_matter_is_a_table_of_its_fields() {
        let t = all("---\ntitle: Plan\nowner: Ops\n---\n\n# Plan\n");
        assert!(t.contains("| title | Plan |") && t.contains("| owner | Ops |"), "{t}");
    }

    #[test]
    fn an_alert_shows_its_name_and_its_words() {
        let t = all("> [!WARNING]\n> Hot.\n");
        assert!(t.to_lowercase().contains("**warning**") && t.contains("> Hot.") && !t.contains("[!"), "{t}");
    }

    #[test]
    fn details_show_the_summary_and_the_words_inside() {
        let t = all("<details>\n<summary>More</summary>\n\nHidden words.\n\n</details>\n");
        assert!(t.contains("**More**") && t.contains("Hidden words.") && !t.contains("<details>") && !t.contains("</details>"), "{t}");
    }

    #[test]
    fn a_definition_list_shows_term_and_definition() {
        let t = all("Gloss\n: A note in the margin.\n");
        assert!(t.contains("**Gloss**") && t.contains("> A note in the margin."), "{t}");
    }

    #[test]
    fn marked_text_loses_its_signs_and_is_listed_for_the_marker() {
        let d = drawn("This is ==key== text.\n");
        assert_eq!(d[0].text, "This is key text.\n");
        assert_eq!(d[0].marked, ["key"]);
    }

    #[test]
    fn the_html_tags_on_the_list_become_markdown() {
        let t = all("Press <kbd>Ctrl</kbd>, H<sub>2</sub>O, x<sup>2</sup>, <b>bold</b>, <i>it</i>, a<br>b, <a href=\"https://x.test\">site</a>, <img src=\"p.png\" alt=\"pic\">.\n");
        for want in ["\x60Ctrl\x60", "H₂O", "x²", "**bold**", "*it*", "a  \nb", "[site](https://x.test)", "![pic](p.png)"] {
            assert!(t.contains(want), "no {want} in {t}");
        }
    }

    #[test]
    fn other_html_is_shown_as_its_source() {
        let t = all("<table><tr><td>cell</td></tr></table>\n");
        assert!(t.contains("\x60\x60\x60html") && t.contains("<td>cell</td>"), "{t}");
    }

    #[test]
    fn emoji_codes_become_the_emoji() {
        let t = all("Done :tada: and :+1: at 10:30:45.\n");
        assert!(t.contains('🎉') && t.contains('👍') && t.contains("10:30:45"), "{t}");
    }

    #[test]
    fn code_is_never_touched() {
        let source = "Use \x60==x==\x60 and \x60:tada:\x60.\n\n\x60\x60\x60\n==a== :tada: <b>\n\x60\x60\x60\n";
        assert_eq!(all(source).replace("\n\n", "\n"), source.replace("\n\n", "\n"));
    }

    #[test]
    fn plain_text_is_drawn_from_its_source() {
        let doc = Doc::parse("Just words, a | b, 1 < 2.\n");
        assert_eq!(drawable(&doc.blocks[0], "Just words, a | b, 1 < 2.\n", &HashMap::new()), None);
    }
}
