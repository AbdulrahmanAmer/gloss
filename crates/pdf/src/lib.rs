//! Markdown to PDF. The parsed file (gloss_core::doc) is written out as Typst source, and Typst lays
//! it out and writes the PDF. Text stays text (selectable), code keeps its colours, and a page break
//! never falls inside a table row or a line of code: each row and each code line is one unbreakable box.
use gloss_core::doc::{Align, Block, Doc, Kind, RichText};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::layout::{Frame, FrameItem};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;
use typst_kit::fonts::FontStore;

const PREAMBLE: &str = r##"#set page(paper: "a4", margin: (x: 2.2cm, top: 2.2cm, bottom: 2.4cm), numbering: "1", number-align: center)
#set text(font: ("Segoe UI", "Arial", "Segoe UI Symbol", "Segoe UI Emoji"), size: 10.5pt, hyphenate: false, fill: rgb("#1c1f24"))
#set par(leading: 0.68em, spacing: 1.05em)
#show heading: set block(above: 1.5em, below: 0.8em)
#show heading: set text(fill: rgb("#101318"))
#show heading.where(level: 1): set text(size: 21pt)
#show heading.where(level: 2): set text(size: 15.5pt)
#show heading.where(level: 3): set text(size: 12.5pt)
#show raw: set text(font: ("Cascadia Mono", "Consolas", "Courier New"), size: 9pt)
#show raw.where(block: false): it => box(fill: rgb("#eef0f3"), inset: (x: 3pt), outset: (y: 3pt), radius: 2pt, it)
#let codeline(l) = if l.text == "" { box(height: 0.7em) } else { block(breakable: false, l.body) }
#show raw.where(block: true): it => block(width: 100%, fill: rgb("#f5f6f8"), stroke: 0.5pt + rgb("#dfe2e7"), inset: 9pt, radius: 4pt, grid(columns: 1, row-gutter: 0.62em, ..it.lines.map(codeline)))
#show link: set text(fill: rgb("#0b57d0"))
#set table(stroke: 0.5pt + rgb("#c9ced6"), inset: 6pt)
#show table.cell.where(y: 0): set text(weight: "semibold")
#set table(fill: (_, y) => if y == 0 { rgb("#f1f3f6") })
#set list(indent: 0.6em, body-indent: 0.6em)
#set enum(indent: 0.6em, body-indent: 0.6em)
#let cell(body) = block(breakable: false, width: 100%, body)
#let fit(path) = layout(size => { let i = image(path); if measure(i).width > size.width { image(path, width: size.width) } else { i } })
#let quote-box(body) = block(width: 100%, inset: (left: 12pt, y: 3pt), stroke: (left: 2.5pt + rgb("#c3c8d0")), text(fill: rgb("#4a5059"), body))
#let alert(label, colour, body) = block(width: 100%, inset: (left: 12pt, y: 5pt), stroke: (left: 2.5pt + colour), [#text(fill: colour, weight: "semibold", label)#parbreak()#body])
#let task(done) = box(width: 0.78em, height: 0.78em, baseline: 0.08em, radius: 1.5pt, stroke: 0.7pt + rgb("#5b6470"), fill: if done { rgb("#0b57d0") } else { none })
"##;

/// A Typst string literal.
fn lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

struct Writer<'a> {
    out: String,
    base: &'a Path,
    doc: &'a Doc,
    /// (name inside the Typst project, real path)
    images: Vec<(String, PathBuf)>,
}

fn web(url: &str) -> bool {
    ["http://", "https://", "mailto:"].iter().any(|p| url.to_ascii_lowercase().starts_with(p))
}

impl Writer<'_> {
    fn inline(&mut self, t: &RichText) {
        for s in &t.spans {
            let Some(text) = t.text.get(s.start..s.end) else { continue };
            let st = s.style;
            let mut e = if st.code || st.kbd { format!("raw({})", lit(text)) } else { lit(text) };
            if st.kbd {
                e = format!("box(stroke: 0.5pt + rgb(\"#9aa1ab\"), inset: (x: 3pt), outset: (y: 2.5pt), radius: 2.5pt, {e})");
            }
            for (on, f) in [(st.bold, "strong"), (st.italic, "emph"), (st.strike, "strike"), (st.underline, "underline"), (st.mark, "highlight"), (st.sub, "sub")] {
                if on {
                    e = format!("{f}({e})");
                }
            }
            if st.sup || st.footnote.is_some() {
                e = format!("super({e})");
            }
            if let Some(url) = st.link.and_then(|i| t.links.get(i as usize)).filter(|u| web(u)) {
                e = format!("link({}, {e})", lit(url));
            }
            let _ = write!(self.out, "#{e};");
        }
    }

    /// The block's own text, then the blocks inside it.
    fn body(&mut self, b: &Block) {
        if let Some(t) = b.text.as_ref().filter(|t| !t.is_blank()) {
            self.inline(t);
            self.out.push_str("\n\n");
        }
        self.blocks(&b.children);
    }

    fn blocks(&mut self, blocks: &[Block]) {
        for b in blocks {
            self.block(b);
        }
    }

    fn image(&mut self, url: &str, alt: &str) {
        let clean = url.split(['?', '#']).next().unwrap_or(url);
        let path = self.base.join(clean.replace("%20", " "));
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if !web(url) && ["png", "jpg", "jpeg", "gif", "svg", "webp"].contains(&ext.as_str()) && path.is_file() {
            let name = format!("/gloss-image-{}.{ext}", self.images.len());
            let _ = writeln!(self.out, "#fit({})\n", lit(&name));
            self.images.push((name, path));
        } else {
            let what = if web(url) { "Picture on the web" } else { "Picture not found" };
            let _ = writeln!(self.out, "#emph({});\n", lit(&format!("[{what}: {} ({url})]", if alt.is_empty() { "no description" } else { alt })));
        }
    }

    fn block(&mut self, b: &Block) {
        match &b.kind {
            Kind::Heading { level, .. } => {
                let _ = write!(self.out, "#heading(level: {})[", (*level).clamp(1, 6));
                if let Some(t) = &b.text {
                    self.inline(t);
                }
                self.out.push_str("]\n\n");
            }
            Kind::Paragraph | Kind::DefTerm => {
                if let Some(t) = &b.text {
                    if matches!(b.kind, Kind::DefTerm) {
                        self.out.push_str("#strong[");
                        self.inline(t);
                        self.out.push(']');
                    } else {
                        self.inline(t);
                    }
                    self.out.push_str("\n\n");
                }
                self.blocks(&b.children);
            }
            Kind::Code { lang, code } => {
                let lang = lang.split_whitespace().next().unwrap_or("");
                let lang = if lang.is_empty() { String::new() } else { format!("lang: {}, ", lit(lang)) };
                let _ = writeln!(self.out, "#raw(block: true, {lang}{})\n", lit(code.trim_end_matches('\n')));
            }
            Kind::Html { source } => {
                let _ = writeln!(self.out, "#raw(block: true, lang: \"html\", {})\n", lit(source.trim_end()));
            }
            Kind::Quote => {
                self.out.push_str("#quote-box[\n");
                self.body(b);
                self.out.push_str("]\n\n");
            }
            Kind::Alert { label } => {
                let colour = match label.to_ascii_lowercase().as_str() {
                    "tip" => "#1a7f37",
                    "important" => "#8250df",
                    "warning" => "#9a6700",
                    "caution" => "#cf222e",
                    _ => "#0969da",
                };
                let _ = writeln!(self.out, "#alert({}, rgb(\"{colour}\"))[", lit(label));
                self.body(b);
                self.out.push_str("]\n\n");
            }
            Kind::List { ordered } => {
                let tasks = b.children.iter().any(|c| matches!(c.kind, Kind::Item { task: Some(_), .. }));
                let start = b.children.first().and_then(|c| match c.kind {
                    Kind::Item { number, .. } => number,
                    _ => None,
                });
                match (ordered, tasks) {
                    (true, _) => {
                        let _ = write!(self.out, "#enum(start: {}, ", start.unwrap_or(1));
                    }
                    (false, true) => self.out.push_str("#list(marker: [], body-indent: 0pt, "),
                    (false, false) => self.out.push_str("#list("),
                }
                for item in &b.children {
                    self.out.push('[');
                    if let Kind::Item { task: Some(done), .. } = item.kind {
                        let _ = write!(self.out, "#task({done});#h(0.5em);");
                    }
                    self.body(item);
                    self.out.push_str("], ");
                }
                self.out.push_str(")\n\n");
            }
            Kind::Item { .. } | Kind::Details => {
                if matches!(b.kind, Kind::Details) {
                    self.out.push_str("#block(width: 100%, inset: (left: 10pt), stroke: (left: 1pt + rgb(\"#c9ced6\")))[#strong[");
                    if let Some(t) = &b.text {
                        self.inline(t);
                    }
                    self.out.push_str("]\n\n");
                    self.blocks(&b.children);
                    self.out.push_str("]\n\n");
                } else {
                    self.body(b);
                }
            }
            Kind::Table { align, rows, .. } => {
                let n = rows.first().map_or(0, Vec::len).max(1);
                let aligns: Vec<&str> = (0..n)
                    .map(|i| match align.get(i) {
                        Some(Align::Center) => "center",
                        Some(Align::Right) => "right",
                        _ => "left",
                    })
                    .collect();
                let _ = write!(self.out, "#table(columns: {n}, align: ({},), ", aligns.join(", "));
                for (r, row) in rows.iter().enumerate() {
                    if r == 0 {
                        self.out.push_str("table.header(");
                    }
                    for i in 0..n {
                        self.out.push_str("cell[");
                        if let Some(c) = row.get(i) {
                            self.inline(c);
                        }
                        self.out.push_str("], ");
                    }
                    if r == 0 {
                        self.out.push_str("), ");
                    }
                    self.out.push('\n');
                }
                self.out.push_str(")\n\n");
            }
            Kind::Rule => self.out.push_str("#line(length: 100%, stroke: 0.6pt + rgb(\"#c3c8d0\"))\n\n"),
            Kind::FootnoteDef { index, .. } => {
                let _ = write!(self.out, "#block(width: 100%)[#set text(size: 9pt);#super({});#h(0.3em);", lit(&(index + 1).to_string()));
                self.body(b);
                self.out.push_str("]\n\n");
            }
            Kind::FrontMatter { pairs } => {
                self.out.push_str("#block(width: 100%, fill: rgb(\"#f5f6f8\"), inset: 8pt, radius: 4pt)[#set text(size: 9pt);#grid(columns: 2, column-gutter: 1em, row-gutter: 0.5em, ");
                for (k, v) in pairs {
                    let _ = write!(self.out, "strong({}), {}, ", lit(k), lit(v));
                }
                self.out.push_str(")]\n\n");
            }
            Kind::Images(images) => {
                for i in images {
                    self.image(&i.url, &i.alt);
                }
            }
            Kind::DefDetails => {
                self.out.push_str("#pad(left: 1.4em)[\n");
                self.body(b);
                self.out.push_str("]\n\n");
            }
        }
    }
}

/// The Typst source for the file, and the pictures it uses.
pub fn typst_source(doc: &Doc, title: &str, base: &Path) -> (String, Vec<(String, PathBuf)>) {
    let mut w = Writer { out: String::from(PREAMBLE), base, doc, images: Vec::new() };
    let _ = writeln!(w.out, "#set document(title: {})\n", lit(title));
    let _ = w.doc;
    w.blocks(&doc.blocks);
    (w.out, w.images)
}

struct Sheet {
    library: LazyHash<Library>,
    fonts: FontStore,
    main: Source,
    images: Vec<(String, PathBuf)>,
}

impl World for Sheet {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }
    fn main(&self) -> FileId {
        self.main.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() { Ok(self.main.clone()) } else { Err(FileError::NotSource) }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let name = id.get().vpath().get_with_slash();
        let (_, path) = self.images.iter().find(|(n, _)| n == name).ok_or_else(|| FileError::NotFound(PathBuf::from(name)))?;
        std::fs::read(path).map(Bytes::new).map_err(|_| FileError::NotFound(path.clone()))
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }
    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}

pub struct Pdf {
    pub bytes: Vec<u8>,
    /// The text on each page, in drawing order: what a reader can select.
    pub pages: Vec<String>,
    /// Every different text colour used, as Typst names it.
    pub text_colours: Vec<String>,
}

fn frame_text(frame: &Frame, out: &mut String, colours: &mut Vec<String>) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(g) => frame_text(&g.frame, out, colours),
            FrameItem::Text(t) => {
                out.push_str(&t.text);
                let fill = format!("{:?}", t.fill);
                if !colours.contains(&fill) {
                    colours.push(fill);
                }
                out.push(' ');
            }
            _ => {}
        }
    }
}

fn problems<T: std::fmt::Debug>(what: &str, errors: T) -> String {
    format!("{what}: {errors:?}").chars().take(900).collect()
}

/// Lays the Markdown out and writes the PDF. "base" is the folder that relative picture paths start from.
pub fn render(markdown: &str, title: &str, base: &Path) -> Result<Pdf, String> {
    let doc = Doc::parse(markdown);
    let (source, images) = typst_source(&doc, title, base);
    let mut fonts = FontStore::new();
    fonts.extend(typst_kit::fonts::system());
    let id = RootedPath::new(VirtualRoot::Project, VirtualPath::new("/gloss.typ").map_err(|e| format!("{e:?}"))?).intern();
    let sheet = Sheet { library: LazyHash::new(Library::builder().build()), fonts, main: Source::new(id, source), images };
    let paged: PagedDocument = typst::compile(&sheet).output.map_err(|e| problems("Typst could not lay the file out", e))?;
    let mut text_colours = Vec::new();
    let pages = paged
        .pages()
        .iter()
        .map(|p| {
            let mut s = String::new();
            frame_text(&p.frame, &mut s, &mut text_colours);
            s
        })
        .collect();
    let bytes = typst_pdf::pdf(&paged, &typst_pdf::PdfOptions::default()).map_err(|e| problems("Typst could not write the PDF", e))?;
    Ok(Pdf { bytes, pages, text_colours })
}
