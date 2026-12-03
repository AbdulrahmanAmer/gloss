//! Markdown source -> a block tree the renderer, outline, scorer and Claude line references all share.
//! Parsing is comrak (CommonMark + GitHub extensions). Every block keeps its 1-based source lines.

use comrak::nodes::{AlertType, ListType, NodeValue, TableAlignment};
use comrak::{Arena, Options};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub underline: bool,
    pub mark: bool,
    pub sup: bool,
    pub sub: bool,
    pub kbd: bool,
    /// Index into RichText::links.
    pub link: Option<u32>,
    /// Footnote reference (index into Doc::footnotes).
    pub footnote: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    /// Byte range in RichText::text.
    pub start: usize,
    pub end: usize,
    pub style: Style,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RichText {
    pub text: String,
    pub spans: Vec<Span>,
    pub links: Vec<String>,
}

impl RichText {
    pub fn plain(s: &str) -> Self {
        let mut r = RichText::default();
        r.push(s, Style::default());
        r
    }
    pub fn push(&mut self, s: &str, style: Style) {
        if s.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(s);
        if let Some(last) = self.spans.last_mut()
            && last.style == style && last.end == start {
                last.end = self.text.len();
                return;
            }
        self.spans.push(Span { start, end: self.text.len(), style });
    }
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
    fn trim_end(&mut self) {
        let n = self.text.trim_end().len();
        self.text.truncate(n);
        self.spans.retain_mut(|s| {
            s.end = s.end.min(n);
            s.start < s.end
        });
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Img {
    pub url: String,
    pub alt: String,
    pub link: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Heading { level: u8, slug: String },
    Paragraph,
    Code { lang: String, code: String },
    Quote,
    Alert { label: String },
    List { ordered: bool },
    /// number is set for ordered lists; task is Some(done) for task items.
    Item { number: Option<usize>, task: Option<bool> },
    /// rows[0] is the header. row_lines holds the source line of each row.
    Table { align: Vec<Align>, rows: Vec<Vec<RichText>>, row_lines: Vec<usize> },
    Rule,
    /// HTML that a native renderer does not draw; shown as its source text.
    Html { source: String },
    /// A collapsible details block; the summary is Block::text.
    Details,
    FootnoteDef { name: String, index: usize },
    FrontMatter { pairs: Vec<(String, String)> },
    Images(Vec<Img>),
    DefTerm,
    DefDetails,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: Kind,
    /// 1-based source lines, inclusive.
    pub line: usize,
    pub end_line: usize,
    pub text: Option<RichText>,
    pub children: Vec<Block>,
    /// First text unit of this block (see Doc::units). Tables use one unit per cell, row by row.
    pub unit: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub slug: String,
    pub line: usize,
    /// Last source line of the section this heading opens.
    pub end_line: usize,
    /// Top-level block index of the heading and of the last block in its section.
    pub block: usize,
    pub end_block: usize,
}

/// One run of text the reader can search, select and highlight.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub line: usize,
    pub end_line: usize,
    pub top_block: usize,
    pub text: String,
    pub is_code: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub blocks: Vec<Block>,
    pub headings: Vec<Heading>,
    pub units: Vec<Unit>,
    pub footnotes: Vec<String>,
    pub line_count: usize,
    pub word_count: usize,
}

pub fn options() -> Options<'static> {
    let mut o = Options::default();
    o.extension.strikethrough = true;
    o.extension.table = true;
    o.extension.autolink = true;
    o.extension.tasklist = true;
    o.extension.footnotes = true;
    o.extension.description_lists = true;
    o.extension.alerts = true;
    o.extension.shortcodes = true;
    o.extension.highlight = true;
    o.extension.front_matter_delimiter = Some("---".to_string());
    o.parse.relaxed_tasklist_matching = true;
    o
}

pub fn slugify(text: &str) -> String {
    let mut s = String::new();
    for c in text.trim().chars() {
        if c.is_alphanumeric() || c == '_' || c == '-' {
            s.extend(c.to_lowercase());
        } else if c.is_whitespace() {
            s.push('-');
        }
    }
    s
}

pub fn count_words(s: &str) -> usize {
    s.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphanumeric())).count()
}

struct Ctx {
    footnotes: Vec<String>,
    slugs: std::collections::HashMap<String, usize>,
}

impl Doc {
    pub fn parse(source: &str) -> Doc {
        let arena = Arena::new();
        let opts = options();
        let root = comrak::parse_document(&arena, source, &opts);
        let mut ctx = Ctx { footnotes: Vec::new(), slugs: Default::default() };
        // Footnote names in definition order, so references can show their number.
        for n in root.descendants() {
            if let NodeValue::FootnoteDefinition(d) = &n.data.borrow().value {
                ctx.footnotes.push(d.name.clone());
            }
        }
        let mut blocks = Vec::new();
        for child in root.children() {
            convert_block(child, &mut ctx, &mut blocks);
        }
        let blocks = group_details(blocks);
        let mut doc = Doc { blocks, footnotes: ctx.footnotes, line_count: source.lines().count(), ..Default::default() };
        doc.index();
        doc
    }

    /// Assigns text units and builds the outline.
    fn index(&mut self) {
        let mut units = Vec::new();
        let mut blocks = std::mem::take(&mut self.blocks);
        for (i, b) in blocks.iter_mut().enumerate() {
            assign_units(b, i, &mut units);
        }
        let last_line = blocks.last().map(|b| b.end_line).unwrap_or(0).max(self.line_count);
        let mut headings: Vec<Heading> = Vec::new();
        for (i, b) in blocks.iter().enumerate() {
            if let Kind::Heading { level, slug } = &b.kind {
                headings.push(Heading {
                    level: *level,
                    text: b.text.as_ref().map(|t| t.text.clone()).unwrap_or_default(),
                    slug: slug.clone(),
                    line: b.line,
                    end_line: last_line,
                    block: i,
                    end_block: blocks.len().saturating_sub(1),
                });
            }
        }
        for i in 0..headings.len() {
            if let Some(next) = headings[i + 1..].iter().find(|h| h.level <= headings[i].level) {
                let (line, block) = (next.line, next.block);
                headings[i].end_line = line.saturating_sub(1).max(headings[i].line);
                headings[i].end_block = block - 1;
            }
        }
        self.word_count = units.iter().filter(|u| !u.is_code).map(|u| count_words(&u.text)).sum();
        self.blocks = blocks;
        self.headings = headings;
        self.units = units;
    }

    /// Index of the innermost heading whose section holds the line.
    pub fn section_at_line(&self, line: usize) -> Option<usize> {
        let mut best = None;
        for (i, h) in self.headings.iter().enumerate() {
            if h.line <= line && line <= h.end_line {
                best = Some(i);
            }
        }
        best
    }

    /// Top-level block that holds the source line (or the nearest one before it).
    pub fn block_at_line(&self, line: usize) -> Option<usize> {
        if self.blocks.is_empty() {
            return None;
        }
        let i = self.blocks.partition_point(|b| b.line <= line);
        Some(i.saturating_sub(1))
    }

    pub fn heading_by_slug(&self, slug: &str) -> Option<usize> {
        let want = slug.trim_start_matches('#').to_lowercase();
        self.headings.iter().position(|h| h.slug == want)
    }
}

fn assign_units(b: &mut Block, top: usize, units: &mut Vec<Unit>) {
    b.unit = units.len() as u32;
    if let Some(t) = &b.text {
        units.push(Unit { line: b.line, end_line: b.end_line, top_block: top, text: t.text.clone(), is_code: false });
    }
    match &b.kind {
        Kind::Code { code, .. } => {
            units.push(Unit { line: b.line, end_line: b.end_line, top_block: top, text: code.clone(), is_code: true })
        }
        Kind::Html { source } => {
            units.push(Unit { line: b.line, end_line: b.end_line, top_block: top, text: source.clone(), is_code: true })
        }
        Kind::Table { rows, row_lines, .. } => {
            for (r, row) in rows.iter().enumerate() {
                let line = row_lines.get(r).copied().unwrap_or(b.line);
                for cell in row {
                    units.push(Unit { line, end_line: line, top_block: top, text: cell.text.clone(), is_code: false });
                }
            }
        }
        Kind::FrontMatter { pairs } => {
            for (k, v) in pairs {
                units.push(Unit { line: b.line, end_line: b.end_line, top_block: top, text: format!("{k}: {v}"), is_code: true });
            }
        }
        _ => {}
    }
    for c in &mut b.children {
        assign_units(c, top, units);
    }
}

fn lines_of<'a>(node: comrak::nodes::Node<'a>) -> (usize, usize) {
    let sp = node.data.borrow().sourcepos;
    (sp.start.line.max(1), sp.end.line.max(sp.start.line).max(1))
}

fn new_block(kind: Kind, lines: (usize, usize)) -> Block {
    Block { kind, line: lines.0, end_line: lines.1, text: None, children: Vec::new(), unit: 0 }
}

fn convert_children<'a>(node: comrak::nodes::Node<'a>, ctx: &mut Ctx) -> Vec<Block> {
    let mut out = Vec::new();
    for c in node.children() {
        convert_block(c, ctx, &mut out);
    }
    out
}

fn convert_block<'a>(node: comrak::nodes::Node<'a>, ctx: &mut Ctx, out: &mut Vec<Block>) {
    let lines = lines_of(node);
    let value = node.data.borrow().value.clone();
    match value {
        NodeValue::Paragraph => {
            let (text, images) = inline_text(node, ctx);
            if !text.is_blank() {
                let mut b = new_block(Kind::Paragraph, lines);
                b.text = Some(text);
                out.push(b);
            }
            if !images.is_empty() {
                out.push(new_block(Kind::Images(images), lines));
            }
        }
        NodeValue::Heading(h) => {
            let (text, _) = inline_text(node, ctx);
            let base = slugify(&text.text);
            let n = ctx.slugs.entry(base.clone()).or_insert(0);
            let slug = if *n == 0 { base.clone() } else { format!("{base}-{n}") };
            *n += 1;
            let mut b = new_block(Kind::Heading { level: h.level, slug }, lines);
            b.text = Some(text);
            out.push(b);
        }
        NodeValue::CodeBlock(cb) => {
            let lang = cb.info.split_whitespace().next().unwrap_or("").to_string();
            let code = cb.literal.trim_end_matches('\n').to_string();
            out.push(new_block(Kind::Code { lang, code }, lines));
        }
        NodeValue::MathBlock(m) => {
            out.push(new_block(Kind::Code { lang: "math".into(), code: m.literal.trim().to_string() }, lines));
        }
        NodeValue::BlockQuote | NodeValue::MultilineBlockQuote(_) => {
            let mut b = new_block(Kind::Quote, lines);
            b.children = convert_children(node, ctx);
            out.push(b);
        }
        NodeValue::Alert(a) => {
            let label = a.title.clone().unwrap_or_else(|| {
                match a.alert_type {
                    AlertType::Note => "Note",
                    AlertType::Tip => "Tip",
                    AlertType::Important => "Important",
                    AlertType::Warning => "Warning",
                    AlertType::Caution => "Caution",
                    _ => "Note",
                }
                .to_string()
            });
            let mut b = new_block(Kind::Alert { label }, lines);
            b.children = convert_children(node, ctx);
            out.push(b);
        }
        NodeValue::List(l) => {
            let ordered = l.list_type == ListType::Ordered;
            let mut b = new_block(Kind::List { ordered }, lines);
            for (number, item) in (l.start..).zip(node.children()) {
                let ilines = lines_of(item);
                let task = match &item.data.borrow().value {
                    NodeValue::TaskItem(t) => Some(t.symbol.is_some()),
                    _ => None,
                };
                let mut ib = new_block(Kind::Item { number: if ordered { Some(number) } else { None }, task }, ilines);
                ib.children = convert_children(item, ctx);
                b.children.push(ib);
            }
            out.push(b);
        }
        NodeValue::DescriptionList => {
            for item in node.children() {
                for part in item.children() {
                    let plines = lines_of(part);
                    let is_term = matches!(part.data.borrow().value, NodeValue::DescriptionTerm);
                    if is_term {
                        let mut text = RichText::default();
                        for p in part.children() {
                            let (t, _) = inline_text(p, ctx);
                            for s in &t.spans {
                                let mut st = s.style;
                                st.bold = true;
                                text.push(&t.text[s.start..s.end], st);
                            }
                            text.links = t.links;
                        }
                        let mut b = new_block(Kind::DefTerm, plines);
                        b.text = Some(text);
                        out.push(b);
                    } else {
                        let mut b = new_block(Kind::DefDetails, plines);
                        b.children = convert_children(part, ctx);
                        out.push(b);
                    }
                }
            }
        }
        NodeValue::Table(t) => {
            let align = t
                .alignments
                .iter()
                .map(|a| match a {
                    TableAlignment::Left => Align::Left,
                    TableAlignment::Center => Align::Center,
                    TableAlignment::Right => Align::Right,
                    TableAlignment::None => Align::None,
                })
                .collect();
            let mut rows = Vec::new();
            let mut row_lines = Vec::new();
            for row in node.children() {
                row_lines.push(lines_of(row).0);
                let mut cells = Vec::new();
                for cell in row.children() {
                    let (mut text, images) = inline_text(cell, ctx);
                    for im in images {
                        text.push(&format!("[image: {}]", if im.alt.is_empty() { &im.url } else { &im.alt }), Style::default());
                    }
                    cells.push(text);
                }
                rows.push(cells);
            }
            out.push(new_block(Kind::Table { align, rows, row_lines }, lines));
        }
        NodeValue::ThematicBreak(_) => out.push(new_block(Kind::Rule, lines)),
        NodeValue::HtmlBlock(h) => {
            let src = h.literal.trim_end().to_string();
            if !src.trim().is_empty() {
                out.push(new_block(Kind::Html { source: src }, lines));
            }
        }
        NodeValue::FootnoteDefinition(d) => {
            let index = ctx.footnotes.iter().position(|n| *n == d.name).unwrap_or(0) + 1;
            let mut b = new_block(Kind::FootnoteDef { name: d.name.clone(), index }, lines);
            b.children = convert_children(node, ctx);
            out.push(b);
        }
        NodeValue::FrontMatter(raw) => {
            let mut pairs = Vec::new();
            for l in raw.lines() {
                let l = l.trim_end();
                if l.trim() == "---" || l.trim().is_empty() {
                    continue;
                }
                match l.split_once(':') {
                    Some((k, v)) if !l.starts_with(' ') && !l.starts_with('-') => pairs.push((k.trim().to_string(), v.trim().to_string())),
                    _ => match pairs.last_mut() {
                        Some(last) => {
                            if !last.1.is_empty() {
                                last.1.push(' ');
                            }
                            last.1.push_str(l.trim());
                        }
                        None => pairs.push((String::new(), l.trim().to_string())),
                    },
                }
            }
            out.push(new_block(Kind::FrontMatter { pairs }, lines));
        }
        _ => {
            // Unknown container: keep its content.
            let kids = convert_children(node, ctx);
            if kids.is_empty() {
                let (text, _) = inline_text(node, ctx);
                if !text.is_blank() {
                    let mut b = new_block(Kind::Paragraph, lines);
                    b.text = Some(text);
                    out.push(b);
                }
            } else {
                out.extend(kids);
            }
        }
    }
}

/// Turns <details> ... </details> HTML blocks at the top level into one collapsible block.
fn group_details(blocks: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut it = blocks.into_iter().peekable();
    while let Some(b) = it.next() {
        let opens = matches!(&b.kind, Kind::Html { source } if source.trim_start().to_lowercase().starts_with("<details"));
        if !opens {
            out.push(b);
            continue;
        }
        let Kind::Html { source } = &b.kind else { unreachable!() };
        let lower = source.to_lowercase();
        let summary = match (lower.find("<summary>"), lower.find("</summary>")) {
            (Some(a), Some(z)) if z > a => strip_tags(&source[a + 9..z]),
            _ => "Details".to_string(),
        };
        let mut d = new_block(Kind::Details, (b.line, b.end_line));
        d.text = Some(RichText::plain(summary.trim()));
        if lower.contains("</details>") {
            // Everything sat in one HTML block: show its text.
            let after = lower.find("</summary>").map(|i| i + 10).unwrap_or(0);
            let inner = strip_tags(&source[after..]);
            if !inner.trim().is_empty() {
                let mut p = new_block(Kind::Paragraph, (b.line, b.end_line));
                p.text = Some(RichText::plain(inner.trim()));
                d.children.push(p);
            }
        } else {
            for inner in it.by_ref() {
                let closes = matches!(&inner.kind, Kind::Html { source } if source.to_lowercase().contains("</details>"));
                d.end_line = inner.end_line;
                if closes {
                    break;
                }
                d.children.push(inner);
            }
        }
        out.push(d);
    }
    out
}

pub fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let i = lower.find(&format!("{name}="))? + name.len() + 1;
    let rest = &tag[i..];
    let q = rest.chars().next()?;
    if q == '"' || q == '\'' {
        let end = rest[1..].find(q)?;
        Some(rest[1..1 + end].to_string())
    } else {
        Some(rest.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or("").to_string())
    }
}

/// Flattens the inline children of a node into styled text. Images come back separately.
fn inline_text<'a>(node: comrak::nodes::Node<'a>, ctx: &mut Ctx) -> (RichText, Vec<Img>) {
    let mut text = RichText::default();
    let mut images = Vec::new();
    // One switch for the whole run, so <kbd> styles the text nodes that follow it.
    let mut html = None;
    for c in node.children() {
        inline(c, Style::default(), &mut text, &mut images, ctx, &mut html);
    }
    text.trim_end();
    (text, images)
}

fn alt_text<'a>(node: comrak::nodes::Node<'a>) -> String {
    let mut s = String::new();
    for d in node.descendants() {
        match &d.data.borrow().value {
            NodeValue::Text(t) => s.push_str(t),
            NodeValue::Code(c) => s.push_str(&c.literal),
            _ => {}
        }
    }
    s
}

fn inline<'a>(node: comrak::nodes::Node<'a>, style: Style, text: &mut RichText, images: &mut Vec<Img>, ctx: &mut Ctx, html: &mut Option<Style>) {
    // Inline HTML tags switch styles on and off for the nodes that follow them inside the same parent.
    let style = match html {
        Some(h) => merge(style, *h),
        None => style,
    };
    let value = node.data.borrow().value.clone();
    let kids = |style: Style, text: &mut RichText, images: &mut Vec<Img>, ctx: &mut Ctx| {
        let mut inner_html = None;
        for c in node.children() {
            inline(c, style, text, images, ctx, &mut inner_html);
        }
    };
    match value {
        NodeValue::Text(t) => text.push(&t, style),
        NodeValue::SoftBreak => text.push(" ", style),
        NodeValue::LineBreak => text.push("\n", style),
        NodeValue::Code(c) => text.push(&c.literal, Style { code: true, ..style }),
        NodeValue::Math(m) => text.push(&m.literal, Style { code: true, ..style }),
        NodeValue::Emph(..) => kids(Style { italic: true, ..style }, text, images, ctx),
        NodeValue::Strong(..) => kids(Style { bold: true, ..style }, text, images, ctx),
        NodeValue::Strikethrough(..) => kids(Style { strike: true, ..style }, text, images, ctx),
        NodeValue::Highlight => kids(Style { mark: true, ..style }, text, images, ctx),
        NodeValue::Underline | NodeValue::Insert => kids(Style { underline: true, ..style }, text, images, ctx),
        NodeValue::Superscript => kids(Style { sup: true, ..style }, text, images, ctx),
        NodeValue::Subscript => kids(Style { sub: true, ..style }, text, images, ctx),
        NodeValue::Link(l) => {
            let only_image = node.children().count() == 1
                && node.first_child().map(|c| matches!(c.data.borrow().value, NodeValue::Image(_))).unwrap_or(false);
            if only_image {
                let before = images.len();
                kids(style, text, images, ctx);
                for im in images.iter_mut().skip(before) {
                    im.link = Some(l.url.clone());
                }
            } else {
                text.links.push(l.url.clone());
                let idx = (text.links.len() - 1) as u32;
                let before = text.text.len();
                kids(Style { link: Some(idx), ..style }, text, images, ctx);
                if text.text.len() == before {
                    text.push(&l.url, Style { link: Some(idx), ..style });
                }
            }
        }
        NodeValue::Image(l) => images.push(Img { url: l.url.clone(), alt: alt_text(node), link: None }),
        NodeValue::FootnoteReference(r) => {
            let idx = ctx.footnotes.iter().position(|n| *n == r.name).unwrap_or(0);
            text.push(&format!("[{}]", idx + 1), Style { sup: true, footnote: Some(idx as u32), ..style });
        }
        NodeValue::ShortCode(sc) => text.push(&sc.emoji, style),
        NodeValue::HtmlInline(tag) => {
            let lower = tag.to_lowercase();
            let name: String = lower.trim_start_matches('<').trim_start_matches('/').chars().take_while(|c| c.is_alphanumeric()).collect();
            let closing = lower.starts_with("</");
            let mut cur = html.unwrap_or_default();
            let mut known = true;
            match name.as_str() {
                "br" => text.push("\n", style),
                "b" | "strong" => cur.bold = !closing,
                "i" | "em" => cur.italic = !closing,
                "code" => cur.code = !closing,
                "kbd" => cur.kbd = !closing,
                "sub" => cur.sub = !closing,
                "sup" => cur.sup = !closing,
                "u" | "ins" => cur.underline = !closing,
                "s" | "del" => cur.strike = !closing,
                "mark" => cur.mark = !closing,
                "a" => {
                    if closing {
                        cur.link = None;
                    } else if let Some(href) = attr(&tag, "href") {
                        text.links.push(href);
                        cur.link = Some((text.links.len() - 1) as u32);
                    }
                }
                "img" => {
                    if let Some(src) = attr(&tag, "src") {
                        images.push(Img { url: src, alt: attr(&tag, "alt").unwrap_or_default(), link: None });
                    }
                }
                _ => known = false,
            }
            if known {
                *html = if cur == Style::default() { None } else { Some(cur) };
            } else {
                text.push(&tag, style);
            }
        }
        NodeValue::Raw(s) => text.push(&s, style),
        NodeValue::WikiLink(w) => {
            text.links.push(w.url.clone());
            let idx = (text.links.len() - 1) as u32;
            kids(Style { link: Some(idx), ..style }, text, images, ctx);
        }
        _ => kids(style, text, images, ctx),
    }
}

fn merge(a: Style, b: Style) -> Style {
    Style {
        bold: a.bold || b.bold,
        italic: a.italic || b.italic,
        code: a.code || b.code,
        strike: a.strike || b.strike,
        underline: a.underline || b.underline,
        mark: a.mark || b.mark,
        sup: a.sup || b.sup,
        sub: a.sub || b.sub,
        kbd: a.kbd || b.kbd,
        link: b.link.or(a.link),
        footnote: a.footnote,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(d: &Doc) -> Vec<&'static str> {
        d.blocks
            .iter()
            .map(|b| match &b.kind {
                Kind::Heading { .. } => "heading",
                Kind::Paragraph => "paragraph",
                Kind::Code { .. } => "code",
                Kind::Quote => "quote",
                Kind::Alert { .. } => "alert",
                Kind::List { .. } => "list",
                Kind::Item { .. } => "item",
                Kind::Table { .. } => "table",
                Kind::Rule => "rule",
                Kind::Html { .. } => "html",
                Kind::Details => "details",
                Kind::FootnoteDef { .. } => "footnote",
                Kind::FrontMatter { .. } => "frontmatter",
                Kind::Images(_) => "images",
                Kind::DefTerm => "term",
                Kind::DefDetails => "details-def",
            })
            .collect()
    }

    #[test]
    fn headings_carry_levels_lines_and_unique_slugs() {
        let d = Doc::parse("# Title\n\ntext\n\n## Part One\n\na\n\n## Part One\n\nb\n");
        assert_eq!(d.headings.len(), 3);
        assert_eq!((d.headings[0].level, d.headings[0].line), (1, 1));
        assert_eq!(d.headings[1].slug, "part-one");
        assert_eq!(d.headings[2].slug, "part-one-1");
        assert_eq!(d.headings[1].line, 5);
    }

    #[test]
    fn a_section_ends_before_the_next_heading_of_the_same_or_higher_level() {
        let d = Doc::parse("# A\n\n## B\n\nb text\n\n### C\n\nc text\n\n## D\n\nd text\n");
        let b = &d.headings[1];
        assert_eq!((b.line, b.end_line), (3, 10));
        assert_eq!(d.headings[0].end_line, 13);
        assert_eq!(d.section_at_line(9), Some(2));
        assert_eq!(d.section_at_line(12), Some(3));
    }

    #[test]
    fn inline_styles_become_spans() {
        let d = Doc::parse("plain **bold** *it* ~~gone~~ `code` [link](other.md)\n");
        let t = d.blocks[0].text.as_ref().unwrap();
        assert_eq!(t.text, "plain bold it gone code link");
        let find = |s: &str| t.spans.iter().find(|sp| &t.text[sp.start..sp.end] == s).unwrap().style;
        assert!(find("bold").bold);
        assert!(find("it").italic);
        assert!(find("gone").strike);
        assert!(find("code").code);
        assert_eq!(find("link").link, Some(0));
        assert_eq!(t.links, vec!["other.md".to_string()]);
    }

    #[test]
    fn nested_and_task_lists() {
        let d = Doc::parse("- one\n  - inner\n- [x] done\n- [ ] open\n\n3. three\n4. four\n");
        let Kind::List { ordered } = d.blocks[0].kind else { panic!("list") };
        assert!(!ordered);
        let items = &d.blocks[0].children;
        assert_eq!(items.len(), 3);
        assert!(items[0].children.iter().any(|c| matches!(c.kind, Kind::List { .. })), "inner list");
        assert_eq!(items[1].kind, Kind::Item { number: None, task: Some(true) });
        assert_eq!(items[2].kind, Kind::Item { number: None, task: Some(false) });
        let ol = &d.blocks[1];
        assert_eq!(ol.children[0].kind, Kind::Item { number: Some(3), task: None });
        assert_eq!(ol.children[1].kind, Kind::Item { number: Some(4), task: None });
    }

    #[test]
    fn tables_keep_alignment_and_row_lines() {
        let d = Doc::parse("| a | b | c |\n|:--|:-:|--:|\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |\n");
        let Kind::Table { align, rows, row_lines } = &d.blocks[0].kind else { panic!("table") };
        assert_eq!(align, &vec![Align::Left, Align::Center, Align::Right]);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2][1].text, "5");
        assert_eq!(row_lines, &vec![1, 3, 4]);
    }

    #[test]
    fn code_blocks_keep_language_and_text() {
        let d = Doc::parse("```rust\nfn main() {}\n```\n");
        assert_eq!(d.blocks[0].kind, Kind::Code { lang: "rust".into(), code: "fn main() {}".into() });
        assert_eq!((d.blocks[0].line, d.blocks[0].end_line), (1, 3));
    }

    #[test]
    fn footnotes_are_numbered_in_definition_order() {
        let d = Doc::parse("Claim.[^a] Other.[^b]\n\n[^a]: First note.\n[^b]: Second note.\n");
        let t = d.blocks[0].text.as_ref().unwrap();
        assert_eq!(t.text, "Claim.[1] Other.[2]");
        assert!(t.spans.iter().any(|s| s.style.footnote == Some(1)));
        let defs: Vec<_> = d.blocks.iter().filter_map(|b| if let Kind::FootnoteDef { index, .. } = &b.kind { Some(*index) } else { None }).collect();
        assert_eq!(defs, vec![1, 2]);
    }

    #[test]
    fn quotes_alerts_rules_images_and_front_matter() {
        let d = Doc::parse("---\ntitle: T\nowner: me\n---\n\n> quoted\n\n> [!WARNING]\n> careful\n\n---\n\n![alt text](pic.png)\n");
        assert_eq!(kinds(&d), vec!["frontmatter", "quote", "alert", "rule", "images"]);
        let Kind::FrontMatter { pairs } = &d.blocks[0].kind else { panic!() };
        assert_eq!(pairs[0], ("title".to_string(), "T".to_string()));
        let Kind::Alert { label } = &d.blocks[2].kind else { panic!() };
        assert_eq!(label, "Warning");
        let Kind::Images(imgs) = &d.blocks[4].kind else { panic!() };
        assert_eq!((imgs[0].url.as_str(), imgs[0].alt.as_str()), ("pic.png", "alt text"));
    }

    #[test]
    fn inline_html_tags_switch_styles_and_unknown_html_is_kept_as_text() {
        let d = Doc::parse("Press <kbd>Ctrl</kbd> and H<sub>2</sub>O<br>next <span>x</span>\n");
        let t = d.blocks[0].text.as_ref().unwrap();
        assert!(t.text.contains("Ctrl") && t.text.contains('\n'));
        assert!(t.spans.iter().any(|s| s.style.kbd && &t.text[s.start..s.end] == "Ctrl"));
        assert!(t.spans.iter().any(|s| s.style.sub && &t.text[s.start..s.end] == "2"));
        assert!(t.text.contains("<span>"), "unknown tags stay visible: {}", t.text);
    }

    #[test]
    fn details_blocks_are_grouped() {
        let d = Doc::parse("<details>\n<summary>More</summary>\n\nhidden text\n\n</details>\n\nafter\n");
        assert_eq!(kinds(&d), vec!["details", "paragraph"]);
        assert_eq!(d.blocks[0].text.as_ref().unwrap().text, "More");
        assert_eq!(d.blocks[0].children.len(), 1);
    }

    #[test]
    fn units_cover_paragraphs_cells_and_code() {
        let d = Doc::parse("# H\n\npara\n\n| a | b |\n|---|---|\n| c | d |\n\n```\ncode\n```\n");
        let texts: Vec<_> = d.units.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(texts, vec!["H", "para", "a", "b", "c", "d", "code"]);
        assert_eq!(d.units[4].line, 7);
        assert!(d.units[6].is_code);
        assert_eq!(d.word_count, 6);
    }

    #[test]
    fn empty_and_broken_input_do_not_panic() {
        assert!(Doc::parse("").blocks.is_empty());
        let d = Doc::parse("# \n\n**unclosed *nesting\n\n```\nno end\n| a |\n|--\n[x](\n<div\n");
        assert!(!d.blocks.is_empty());
        let big = "x".repeat(200_000);
        assert_eq!(Doc::parse(&big).blocks.len(), 1);
    }

    #[test]
    fn block_lookup_by_line() {
        let d = Doc::parse("# A\n\none\n\ntwo\n\nthree\n");
        assert_eq!(d.block_at_line(1), Some(0));
        assert_eq!(d.block_at_line(4), Some(1));
        assert_eq!(d.block_at_line(5), Some(2));
        assert_eq!(d.block_at_line(99), Some(3));
        assert_eq!(d.heading_by_slug("#a"), Some(0));
    }
}
