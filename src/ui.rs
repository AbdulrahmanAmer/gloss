//! The window, drawn from the state.
use crate::app::{self, App, Ask, KEYS, Mode as View, Next, Panel};
use crate::chat::Who;
use crate::teach::Paint;
use gloss_core::{claude, tour};
use crate::theme::{self, GAP, MARGIN, MEASURE, Theme};
use gloss_core::store::Theme as Mode;
use rune::{Color, Cursor, Cx, El, GrowthSpec, KeyEvent, ScrollSpec, Shape, TextStyle, Tx, canvas, col, row, spacer, text, text_input};
use rune_kit::shell::{SidebarRow, SplitView, Toolbar};
use rune_kit::{Button, ButtonVariant, Case, Dialog, Highlight, Kit, Markdown, TextInput, markdown};
use std::borrow::Cow;
use std::ops::Range;
use std::rc::Rc;

/// Where the pen finds one paint of the tour step inside its row, as the last frame laid it out (x, y, width, height).
#[derive(Default)]
struct Placed {
    /// The phrase, one rectangle for each line its words are on.
    lines: Vec<[f32; 4]>,
    /// The same for the phrase an arrow ends at.
    to: Vec<[f32; 4]>,
}

/// What the teacher's pen adds to a phrase: a line under it, a pointer at it, an arrow to another phrase.
/// A box and a circle need nothing here: they are the ring of the highlight itself.
fn pen_marks(n: usize, p: &Placed, paint: &Paint, ink: Color) -> Vec<El> {
    let place = |kind: &str, shape: Shape, x: f32, y: f32, w: f32, h: f32| canvas(shape).key(format!("draw-{kind}-{n}")).size(w, h).absolute(x, y).inert();
    let mut out = Vec::new();
    let (Some(&first), Some(&last)) = (p.lines.first(), p.lines.last()) else { return out };
    if paint.pen == Some(tour::Pen::Underline) {
        // One canvas from the foot of the first line to the foot of the last, with a stroke under each line.
        let (left, right) = (p.lines.iter().map(|r| r[0]).fold(f32::MAX, f32::min), p.lines.iter().map(|r| r[0] + r[2]).fold(0.0, f32::max));
        let top = first[1] + first[3] - 2.0;
        let shape = p.lines.iter().fold(Shape::new(), |s, r| s.stroke(vec![[r[0] - left + 1.5, r[1] + r[3] - top + 1.0], [r[0] + r[2] - left - 1.5, r[1] + r[3] - top + 1.0]], 2.5, ink));
        out.push(place("underline", shape, left, top, right - left, last[1] + last[3] - top + 4.0));
    }
    if paint.point {
        // Under the middle of the last line of the phrase.
        let [x, y, w, h] = last;
        out.push(place("point", Shape::new().fill(vec![[7.0, 0.0], [14.0, 9.0], [0.0, 9.0]], ink), x + w / 2.0 - 7.0, y + h - 3.0, 14.0, 9.0));
    }
    if let (Some(&to_first), Some(&to_last)) = (p.to.first(), p.to.last()) {
        // The arrow joins the two lines that are nearest each other: the last line of the phrase that comes first on the page and the first line of the other.
        let ([x, y, w, h], [tx, ty, tw, th]) = if (to_first[1], to_first[0]) > (first[1], first[0]) { (last, to_first) } else { (first, to_last) };
        // From the edge of that line that faces the other one to the edge that faces back, in a slight curve.
        let (a, b) = if ty > y + h {
            ([x + w / 2.0, y + h], [tx + tw / 2.0, ty])
        } else if ty + th < y {
            ([x + w / 2.0, y], [tx + tw / 2.0, ty + th])
        } else if tx > x {
            ([x + w, y + h / 2.0], [tx, ty + th / 2.0])
        } else {
            ([x, y + h / 2.0], [tx + tw, ty + th / 2.0])
        };
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let bend = [a[0] + dx / 2.0 - dy / 8.0, a[1] + dy / 2.0 + dx / 8.0];
        let pad = 14.0 + dx.hypot(dy) / 8.0;
        let (left, top) = (a[0].min(b[0]) - pad, a[1].min(b[1]) - pad);
        let curve: Vec<[f32; 2]> = (0..=16)
            .map(|i| {
                let (t, u) = (i as f32 / 16.0, 1.0 - i as f32 / 16.0);
                [u * u * a[0] + 2.0 * u * t * bend[0] + t * t * b[0] - left, u * u * a[1] + 2.0 * u * t * bend[1] + t * t * b[1] - top]
            })
            .collect();
        // The head: two strokes back from the tip, 30 degrees either side of where the curve comes from.
        let (hx, hy) = (b[0] - bend[0], b[1] - bend[1]);
        let (ux, uy) = (hx / hx.hypot(hy).max(1.0), hy / hx.hypot(hy).max(1.0));
        let tip = [b[0] - left, b[1] - top];
        let barb = |side: f32| [tip[0] - 11.0 * (ux * 0.87 - side * uy * 0.5), tip[1] - 11.0 * (uy * 0.87 + side * ux * 0.5)];
        let shape = Shape::new().stroke(curve, 2.0, ink).stroke(vec![barb(1.0), tip, barb(-1.0)], 2.0, ink);
        out.push(place("arrow", shape, left, top, dx.abs() + 2.0 * pad, dy.abs() + 2.0 * pad));
    }
    out
}

fn outline_row(s: &App, i: usize, t: &Theme) -> El {
    let h = &s.doc.headings[i];
    SidebarRow::new(h.text.clone())
        .depth(h.level.saturating_sub(1))
        .selected(s.section == Some(i) || s.focus == Some(i))
        .on_select(move |s: &mut App, tx: &mut Tx| s.jump(i, tx))
        .build(&t.k)
}

/// The headings of the file. Only the rows in view are built, so a file with thousands of headings stays quick.
fn outline(s: &App, t: &Theme, dark: bool) -> El {
    let k = &t.k;
    let count = s.doc.headings.len();
    let list: El = if count == 0 {
        text(if s.no_file() { "No file is open." } else { "No headings in this file." }).font(k.ty.body).color(k.c.text_muted).wrap().px(MARGIN / 2.0)
    } else {
        let stamp = s.version.wrapping_mul(1_000_003).wrapping_add(s.section.map_or(0, |x| x as u64 + 1)).wrapping_mul(1_000_003).wrapping_add(s.focus.map_or(0, |x| x as u64 + 1));
        col()
            .key("outline-rows")
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(count, 32.0, |_: &App, i| Cow::Owned(format!("outline-{i}")), move |s: &App, i| outline_row(s, i, &theme::theme(dark)))
            .virtual_rows_version(stamp)
    };
    // With no file there is nothing to count.
    let facts = if s.no_file() { String::new() } else { format!("{} words, about {} min to read, {} lines, {}", s.doc.word_count, s.minutes(), s.doc.line_count, s.encoding.label()) };
    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(text("Outline").font(k.ty.body_medium).color(k.c.text_muted).px(MARGIN / 2.0).py(GAP))
        .child(col().key("outline-scroll").w_full().grow(1.0).min_h(0.0).px(GAP).scroll(ScrollSpec { stick_bottom: false }).child(list))
        .child(text(facts).font(k.ty.body).color(k.c.text_muted).wrap().px(MARGIN / 2.0).py(GAP))
}

/// The Markdown a row draws.
fn row_text<'a>(s: &'a App, r: &'a app::Row) -> &'a str {
    r.shown.as_deref().unwrap_or(&s.source[r.start..r.end])
}

/// Where `phrase` is in the text of a row: as written, or else in any letter case.
fn phrase_in(src: &str, phrase: &str) -> Option<Vec<Range<usize>>> {
    [Case::Sensitive, Case::Insensitive].into_iter().find_map(|case| markdown::find(src, phrase, case).into_iter().next())
}

/// The words of a phrase that was found in `src`, each as its own range. The page marks them and the view asks where they are, so both count them here.
fn words_in(src: &str, found: &[Range<usize>]) -> Vec<Range<usize>> {
    let words = |r: &Range<usize>| {
        let (part, start) = (&src[r.clone()], r.start);
        part.split_whitespace().map(move |w| {
            let at = start + (w.as_ptr() as usize - part.as_ptr() as usize);
            at..at + w.len()
        })
    };
    found.iter().flat_map(words).collect()
}

/// One block of the file. `width` is the width of the text column, or 0 before it is known.
fn page_row(s: &App, i: usize, t: &Theme, width: f32, ink: &[Placed]) -> El {
    let r = &s.rows[i];
    let src = row_text(s, r);
    let mut marks: Vec<(Vec<Range<usize>>, Highlight)> = Vec::new();
    for (n, phrase) in r.marked.iter().enumerate() {
        if let Some(found) = markdown::find(src, phrase, Case::Sensitive).into_iter().next() {
            marks.push((found, Highlight::new().bg(t.mark).key(format!("own-{n}"))));
        }
    }
    if let Some(path) = &s.path {
        for (n, p) in s.store.passages(path).iter().enumerate() {
            if p.line == r.line
                && let Some(found) = markdown::find(src, &p.text, Case::Sensitive).into_iter().next() {
                    marks.push((found, Highlight::new().bg(t.mark).key(format!("mark-{n}"))));
                }
        }
    }
    if let Some(l) = &s.lesson {
        for (n, p) in l.paints.iter().enumerate().filter(|(_, p)| p.row == i && !p.phrase.is_empty()) {
            let Some(found) = phrase_in(src, &p.phrase) else { continue };
            if p.traced() {
                // Each word gets an unseen mark of its own: a phrase can run over two lines, a word cannot. The pen draws from where the words are.
                for (w, word) in words_in(src, &found).into_iter().enumerate() {
                    marks.push((vec![word], Highlight::new().bg(t.ink.alpha(0.0)).key(format!("tour-{n}-{w}"))));
                }
            }
            let look = match (p.pen, p.role) {
                _ if p.point => Highlight::current(),
                (Some(tour::Pen::Box), _) => Highlight::new().bg(t.ink.alpha(0.08)).ring(t.ink, 2.0).radius(4.0),
                (Some(tour::Pen::Circle), _) => Highlight::new().bg(t.ink.alpha(0.08)).ring(t.ink, 2.0).radius(999.0).pad(4.0),
                // The line under the words is all an underline shows.
                (Some(tour::Pen::Underline), _) => continue,
                (None, Some(role)) => Highlight::new().bg(t.role(role)),
                // The two ends of an arrow.
                (None, None) => Highlight::new().bg(t.ink.alpha(0.2)),
            };
            marks.push((found, look.key(format!("tour-{n}"))));
        }
    }
    let first = s.hits.partition_point(|h| h.row < i);
    for (n, h) in s.hits.iter().enumerate().skip(first).take_while(|(_, h)| h.row == i) {
        let look = if n == s.hit { Highlight::current() } else { Highlight::new() };
        marks.push((h.ranges.clone(), look.key(format!("hit-{n}"))));
    }
    // A table wider than the text column scrolls sideways in its own frame; it is never cut at the edge.
    let table = width > 0.0 && src.trim_start().starts_with('|');
    let mut style = theme::markdown(t, s.scale());
    if table {
        style = style.text_width(width).table_scroll_bar(t.k.c.text_muted.alpha(0.4), t.k.c.text_muted.alpha(0.7));
    }
    let mut md = Markdown::new(src)
        .style(style)
        .scroll_wide(table)
        .selectable(true)
        .highlights(marks)
        .on_link_tx(|s: &mut App, url: &str, tx: &mut Tx| s.open_link(url, tx));
    if let Some(pictures) = s.pictures.clone() {
        md = md.images(move |src| pictures.get(src));
    }
    // Each code block has a Copy button over its top right corner.
    let (kit, row_key) = (t.k.clone(), r.key.clone());
    md = md.code_frame(move |card, c| code_card(card, c.source, format!("copy-{row_key}-{}", c.index), &kit));
    let mut block = col().w_full().py(7.0).child(md.build(&t.k));
    if let Some(l) = &s.lesson {
        for (n, p) in l.paints.iter().enumerate().filter(|(_, p)| p.row == i) {
            if let Some(placed) = ink.get(n) {
                block = block.children(pen_marks(n, placed, p, t.ink));
            }
        }
    }
    if let Some((h, n)) = s.fold_at(i) {
        let label = if n == 1 { "This section is folded: 1 part is hidden. Open it".to_string() } else { format!("This section is folded: {n} parts are hidden. Open it") };
        block = block.child(row().w_full().child(row().key(format!("fold-{h}")).child(
            Button::new(label).variant(ButtonVariant::Outline).help("Open this section again (F4)").on_press_tx(move |s: &mut App, tx: &mut Tx| s.toggle_fold(Some(h), tx)).build(&t.k),
        )));
    }
    let lit = s.lesson.as_ref().is_some_and(|l| l.lit.contains(&i));
    if s.target == Some(i) || lit { block.fill(t.lit).radius(6.0) } else { block }
}

fn code_card(card: El, code: &str, key: String, k: &Kit) -> El {
    let code = code.to_owned();
    let copy = Button::new("Copy").variant(ButtonVariant::GhostMuted).help("Copy this code").on_press_tx(move |s: &mut App, tx: &mut Tx| {
        tx.copy(code.clone());
        s.notice = "Code copied.".into();
    });
    col().w_full().child(row().w_full().child(spacer()).child(row().key(key).child(copy.build(k)))).child(card)
}

/// The source, to type in.
fn editor(s: &App, t: &Theme) -> El {
    let k = &t.k;
    let zoom = s.store.settings.zoom;
    let field = text_input(&s.edit, TextStyle::new(14.0 * zoom, 400.0).lh(21.0 * zoom).mono())
        .key("editor")
        .w_full()
        .color(k.c.text_base)
        .caret(k.c.text_base, k.selection())
        .placeholder("Write Markdown here.", k.c.text_faint)
        .on_edit(|s: &mut App| &mut s.edit)
        .on_input_change(|s: &mut App, tx: &mut Tx| s.edited(tx))
        .on_submit(|s: &mut App, tx: &mut Tx| {
            s.edit.insert("\n");
            s.edited(tx);
        })
        .on_input_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| app::on_key(s, ev, tx));
    col()
        .key("edit-scroll")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .px(MARGIN)
        .py(MARGIN)
        .border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_muted)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(field)
}

/// The score, with every deduction as a line to press.
fn score_panel(s: &App, t: &Theme) -> El {
    let k = &t.k;
    let mut body = col().w_full().gap(MARGIN).px(MARGIN).py(MARGIN);
    if let Some(score) = &s.score {
        body = body.child(
            col()
                .w_full()
                .child(text(format!("{}", score.total)).key("score-total").font(TextStyle::new(30.0, 650.0).lh(38.0)).color(k.c.text_base))
                .child(text("out of 100").font(k.ty.body).color(k.c.text_muted)),
        );
        for part in &score.parts {
            let judge = match part.judge {
                gloss_core::score::Judge::Rules => "Judged by rules in Gloss.",
                gloss_core::score::Judge::Claude => "Judged by Claude.",
            };
            let mut block = col()
                .w_full()
                .gap(GAP)
                .child(
                    row()
                        .w_full()
                        .child(text(part.part.title()).font(TextStyle::new(18.0, 620.0).lh(26.0)).color(k.c.text_base))
                        .child(spacer())
                        .child(text(format!("{} of {}", part.score, gloss_core::score::PART_MAX)).font(TextStyle::new(18.0, 620.0).lh(26.0)).color(k.c.text_base)),
                )
                .child(text(format!("{} {judge}", part.part.question())).font(k.ty.body).color(k.c.text_muted).wrap());
            if part.deductions.is_empty() {
                block = block.child(text("Nothing taken off.").font(k.ty.body).color(k.c.text_muted));
            }
            for d in &part.deductions {
                let line = d.line;
                block = block.child(
                    col()
                        .w_full()
                        .padding(GAP)
                        .radius(6.0)
                        .hover(k.c.hover)
                        .cursor(Cursor::Pointer)
                        .help("Go to this line")
                        .on_press_tx(move |s: &mut App, tx: &mut Tx| s.jump_line(line, tx))
                        .child(text(format!("Line {}, minus {}", d.line, d.points)).font(k.ty.body_medium).color(k.c.text_base))
                        .child(text(d.reason.clone()).font(k.ty.body).color(k.c.text_muted).wrap()),
                );
            }
            body = body.child(block);
        }
    }
    col().key("score-scroll").w_full().h_full().min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(body)
}

/// The tour: the step on screen, what its colours mean, its notes, and the controls to move through it.
fn tour_panel(s: &App, t: &Theme) -> El {
    let k = &t.k;
    let Some(l) = &s.lesson else { return col() };
    let small = |words: &str| text(words.to_string()).font(k.ty.body_medium).color(k.c.text_muted);
    let count = l.tour.steps.len();
    let place = if count == 0 {
        "Claude reads the file and plans the tour.".to_string()
    } else if l.live {
        format!("Step {} of {} so far. Claude still writes.", l.step + 1, count)
    } else {
        format!("Step {} of {}", l.step + 1, count)
    };
    let mut body = col().w_full().gap(MARGIN).px(MARGIN).py(MARGIN).child(
        col().w_full().gap(4.0).child(text(l.title.clone()).font(k.ty.body_medium).color(k.c.text_muted).wrap()).child(text(place).key("tour-count").font(k.ty.body).color(k.c.text_muted).wrap()),
    );
    if let Some(step) = l.tour.steps.get(l.step) {
        let words = step.say.split_whitespace().collect::<Vec<_>>().join(" ");
        body = body.child(
            col()
                .w_full()
                .gap(GAP)
                .child(text(step.title.clone()).key("tour-title").font(TextStyle::new(22.0, 620.0).lh(30.0)).color(k.c.text_base).wrap())
                .child(text(words).key("tour-say").font(TextStyle::new(18.0, 450.0).lh(28.0)).color(k.c.text_base).wrap()),
        );
        let mut roles: Vec<tour::Role> = Vec::new();
        for a in l.tour.board(l.step) {
            if let tour::Action::Mark { role, .. } = a
                && !roles.contains(role) {
                    roles.push(*role);
                }
        }
        if !roles.is_empty() {
            let mut legend = col().w_full().gap(GAP).child(small("What the colours mean"));
            for r in roles {
                legend = legend.child(
                    row()
                        .w_full()
                        .gap(GAP)
                        .child(col().py(2.0).child(text(r.name()).font(k.ty.body_medium).color(k.c.text_base)).px(GAP).radius(4.0).fill(t.role(r)))
                        .child(text(r.meaning()).font(k.ty.body).color(k.c.text_muted).wrap().grow(1.0)),
                );
            }
            body = body.child(legend);
        }
        let mut notes = col().w_full().gap(GAP);
        let mut any = false;
        for a in &step.actions {
            match a {
                tour::Action::Note { line, text: words } => {
                    let line = *line;
                    any = true;
                    notes = notes.child(
                        col()
                            .w_full()
                            .padding(GAP)
                            .radius(6.0)
                            .hover(k.c.hover)
                            .cursor(Cursor::Pointer)
                            .help("Go to this line")
                            .on_press_tx(move |s: &mut App, tx: &mut Tx| s.jump_line(line, tx))
                            .child(text(format!("Note on line {line}")).font(k.ty.body_medium).color(k.c.text_base))
                            .child(text(words.clone()).font(k.ty.body).color(k.c.text_muted).wrap()),
                    );
                }
                tour::Action::Arrow { from, to } => {
                    any = true;
                    notes = notes.child(text(format!("“{}” on line {} leads to “{}” on line {}.", from.phrase, from.line, to.phrase, to.line)).font(k.ty.body).color(k.c.text_muted).wrap());
                }
                _ => {}
            }
        }
        if any {
            body = body.child(notes);
        }
    }
    let button = |label: &str, help: &str| Button::new(label).variant(ButtonVariant::Outline).help(help);
    let quiet = |label: &str, help: &str| Button::new(label).variant(ButtonVariant::Ghost).help(help);
    let voice = if s.store.settings.voice { "Voice is on" } else { "Voice is off" };
    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(col().key("tour-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(body))
        .child(
            col()
                .w_full()
                .gap(GAP)
                .padding(MARGIN)
                .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
                .child(
                    row()
                        .w_full()
                        .gap(GAP)
                        .child(button("Back", "Previous step (Shift+F7)").disabled(l.step == 0).on_press(|s: &mut App| s.lesson_go(-1)).build(k))
                        .child(button("Next", "Next step (F7)").disabled(l.step + 1 >= count).on_press(|s: &mut App| s.lesson_go(1)).build(k))
                        .child(spacer())
                        .child(quiet("End tour", "End the tour (Esc)").on_press(|s: &mut App| s.end_lesson()).build(k)),
                )
                .child(
                    row()
                        .w_full()
                        .gap(GAP)
                        .child(quiet(voice, "Turn the teacher's voice on or off").on_press(|s: &mut App| s.toggle_voice()).build(k))
                        .child(quiet("Say it again", "Speak this step once more").on_press(|s: &mut App| s.say_again()).build(k)),
                ),
        )
}

/// The talk with Claude: questions, answers with the sections they used, the box to ask in, and the model.
fn chat_panel(s: &App, t: &Theme) -> El {
    let k = &t.k;
    let small = |words: &str| text(words.to_string()).font(k.ty.body_medium).color(k.c.text_muted);
    let mut talk = col().w_full().gap(MARGIN).px(MARGIN).py(MARGIN);
    if s.chat.turns.is_empty() && s.chat.problem.is_empty() {
        talk = talk.child(text("Ask a question about this file. Claude answers from the file and names the sections it used. Press a section name to go there.").font(k.ty.body).color(k.c.text_muted).wrap());
    }
    let last = s.chat.turns.len().saturating_sub(1);
    for (n, turn) in s.chat.turns.iter().enumerate() {
        let mut block = col().w_full().gap(GAP);
        match turn.who {
            Who::You => {
                block = block.child(small("You")).child(text(turn.text.clone()).key(format!("chat-you-{n}")).font(k.ty.body).color(k.c.text_base).wrap());
            }
            Who::Claude => {
                block = block.child(small("Claude"));
                if turn.text.is_empty() && !turn.stopped {
                    let wait = if s.chat.reading.is_some() { "Claude reads the file." } else { "Claude writes the answer." };
                    block = block.child(text(wait).key("chat-wait").font(k.ty.body).color(k.c.text_muted));
                } else if turn.tour {
                    block = block.child(text("This answer is a tour. It is in the tour panel (F5 asks for a new one).").font(k.ty.body).color(k.c.text_base).wrap());
                } else if !turn.text.is_empty() {
                    let shown = tour::linkify(&turn.text, &s.doc);
                    let answer = Markdown::new(&shown).style(theme::markdown(t, 1.0)).selectable(true).on_link_tx(|s: &mut App, url: &str, tx: &mut Tx| s.open_link(url, tx)).build(k);
                    block = block.child(col().key(format!("chat-claude-{n}")).w_full().child(answer));
                }
                if turn.stopped {
                    block = block.child(text("You stopped this answer.").key("chat-stopped").font(k.ty.body).color(k.c.text_muted));
                }
                let used = if turn.tour || (s.chat.busy && n == last) { Vec::new() } else { tour::sections_used(&turn.text, &s.doc) };
                if !used.is_empty() {
                    let mut list = col().w_full().child(small("Sections used"));
                    for h in used {
                        list = list.child(
                            col()
                                .key(format!("chat-used-{n}-{h}"))
                                .w_full()
                                .padding(GAP)
                                .radius(6.0)
                                .hover(k.c.hover)
                                .cursor(Cursor::Pointer)
                                .help("Go to this section")
                                .on_press_tx(move |s: &mut App, tx: &mut Tx| s.jump(h, tx))
                                .child(text(s.doc.headings[h].text.clone()).font(k.ty.body).color(t.accent).wrap()),
                        );
                    }
                    block = block.child(list);
                }
            }
        }
        talk = talk.child(block);
    }
    if !s.chat.problem.is_empty() {
        talk = talk.child(text(s.chat.problem.clone()).key("chat-problem").font(k.ty.body).color(k.c.text_base).wrap());
        if !s.chat.busy && s.chat.again.is_some() {
            talk = talk.child(row().w_full().child(row().key("chat-try-again").child(Button::new("Try again").variant(ButtonVariant::Outline).help("Ask the same question again").on_press(|s: &mut App| s.try_again()).build(k))));
        }
    }
    let field = TextInput::new(&s.chat.input)
        .placeholder("Ask about this file")
        .on_edit(|s: &mut App| &mut s.chat.input)
        .on_submit(|s: &mut App, _tx: &mut Tx| s.ask_claude())
        .on_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| app::on_key(s, ev, tx))
        .build(k);
    let act = if s.chat.busy {
        Button::new("Stop").variant(ButtonVariant::Outline).help("Stop this answer (Esc)").on_press(|s: &mut App| s.stop_claude()).build(k)
    } else {
        Button::new("Ask").variant(ButtonVariant::Outline).help("Send the question (Enter)").disabled(s.chat.input.text.trim().is_empty()).on_press(|s: &mut App| s.ask_claude()).build(k)
    };
    let mut models = col().gap(4.0).child(small("Claude model"));
    for pair in claude::MODELS.chunks(2) {
        let mut line = row().w_full().gap(GAP);
        for (id, name) in pair.iter().copied() {
            let on = s.store.settings.model == id;
            let help = if on { "Claude answers with this model" } else { "Answer with this model. The talk starts again" };
            line = line.child(Button::new(name).variant(if on { ButtonVariant::Outline } else { ButtonVariant::Ghost }).help(help).on_press(move |s: &mut App| s.set_model(id)).build(k));
        }
        models = models.child(line);
    }
    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(col().key("chat-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: true }).child(talk))
        .child(
            col()
                .w_full()
                .gap(GAP * 2.0)
                .padding(MARGIN)
                .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
                .child(field)
                .child(row().w_full().items_end().child(models.grow(1.0)).child(act)),
        )
}

/// How many rows the toolbar buttons take under the band when the band is this wide; 0 when they fit in the band itself.
/// The width of the text column in whole points.
fn doc_width(column: [f32; 4]) -> u32 {
    column[2].round() as u32
}

fn tool_rows(band: [f32; 4]) -> usize {
    // With the outline hidden the band starts at the window's edge and the outline button sits in it.
    let room = band[2] - if band[0] < 1.0 { app::OUTLINE_BUTTON } else { 0.0 };
    if room >= app::ONE_LINE {
        0
    } else if room >= app::TWO_ROWS {
        2
    } else {
        3
    }
}

/// A file name cut to fit one line of a question; the full name stays in the title bar.
fn short_name(name: &str) -> String {
    const MOST: usize = 28;
    if name.chars().count() <= MOST {
        return name.to_string();
    }
    let head: String = name.chars().take(MOST - 1).collect();
    format!("{head}\u{2026}")
}

/// The question the window waits on: unsaved changes, or a file that changed on disk.
fn ask(s: &App, t: &Theme, layer: &mut Vec<El>) {
    let k = &t.k;
    let (title, words, yes, no, cancel) = match &s.ask {
        Some(Ask::ChangedOnDisk) => ("The file changed on disk", format!("Another program changed {}.", short_name(&s.name)), "Load the new text", "Keep my text", false),
        _ => ("Save your changes?", format!("{} has changes that are not saved.", short_name(&s.name)), "Save", "Do not save", true),
    };
    let mut buttons = row().w_full().gap(GAP).child(spacer());
    if cancel {
        buttons = buttons.child(Button::new("Cancel").variant(ButtonVariant::Ghost).on_press_tx(|s: &mut App, tx: &mut Tx| s.answer(None, tx)).build(k));
    }
    buttons = buttons
        .child(Button::new(no).variant(ButtonVariant::Outline).on_press_tx(|s: &mut App, tx: &mut Tx| s.answer(Some(false), tx)).build(k))
        .child(Button::new(yes).variant(ButtonVariant::Contrast).on_press_tx(|s: &mut App, tx: &mut Tx| s.answer(Some(true), tx)).build(k));
    Dialog::new("ask", title)
        .open(s.ask.is_some())
        .description(words)
        .width(480.0)
        .fit()
        .click_outside(false)
        .on_close(|s: &mut App| s.ask = None)
        .child(buttons)
        .build(k, layer);
}

/// The command list: type some words of a command, Enter runs the picked one.
fn palette(s: &App, t: &Theme, layer: &mut Vec<El>) {
    let k = &t.k;
    let Some(p) = &s.palette else {
        Dialog::new("palette", "Commands").open(false).build(k, layer);
        return;
    };
    let field = TextInput::new(&p.query)
        .placeholder("Type some words of a command")
        .on_edit(|s: &mut App| &mut s.palette.as_mut().expect("the command list is open").query)
        .on_change(|s: &mut App, _tx: &mut Tx| {
            if let Some(p) = &mut s.palette {
                p.pick = 0;
            }
        })
        .on_submit(|s: &mut App, tx: &mut Tx| s.palette_run(None, tx))
        .on_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| app::on_key(s, ev, tx))
        .build(k);
    let list = s.palette_list();
    let mut rows = col().w_full().gap(2.0);
    if list.is_empty() {
        rows = rows.child(text("No command has these words.").font(k.ty.body).color(k.c.text_muted).px(12.0).py(GAP));
    }
    for (i, (name, key, _)) in list.into_iter().enumerate() {
        rows = rows.child(
            row()
                .key(format!("cmd-{i}"))
                .w_full()
                .px(12.0)
                .py(6.0)
                .gap(MARGIN)
                .radius(6.0)
                .fill(if i == p.pick { t.hit } else { t.hit.alpha(0.0) })
                .cursor(Cursor::Pointer)
                .on_press_tx(move |s: &mut App, tx: &mut Tx| s.palette_run(Some(i), tx))
                .child(text(name).font(k.ty.body).color(k.c.text_base).grow(1.0))
                .child(text(key).font(k.ty.body).color(k.c.text_muted)),
        );
    }
    Dialog::new("palette", "Commands")
        .open(true)
        .width(560.0)
        .fit()
        .on_close(|s: &mut App| s.palette = None)
        .child(col().w_full().px(16.0).child(field))
        .child(col().key("palette-scroll").w_full().max_h(380.0).px(GAP).py(GAP).scroll(ScrollSpec { stick_bottom: false }).child(rows))
        .build(k, layer);
}

fn find_bar(s: &App, t: &Theme) -> El {
    let k = &t.k;
    let count = if s.find.text.trim().is_empty() {
        String::new()
    } else if s.hits.is_empty() {
        "No match".to_string()
    } else {
        format!("{} of {}", s.hit + 1, s.hits.len())
    };
    let field = TextInput::new(&s.find)
        .placeholder("Find in this file")
        .on_edit(|s: &mut App| &mut s.find)
        .on_change(|s: &mut App, tx: &mut Tx| {
            s.search();
            if !s.hits.is_empty() {
                s.go_hit(0, tx);
            }
        })
        .on_submit(|s: &mut App, tx: &mut Tx| s.go_hit(1, tx))
        .on_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| app::on_key(s, ev, tx))
        .build(k);
    let button = |label: &str, help: &str| Button::new(label).variant(ButtonVariant::Ghost).help(help);
    let mut bar = col().key("find-bar").w_full().px(MARGIN).py(GAP).gap(GAP).border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted);
    // The Replace line is there while editing: it changes the source.
    let second = (s.mode == View::Edit).then(|| {
        let with = TextInput::new(&s.replace)
            .placeholder("Replace with")
            .on_edit(|s: &mut App| &mut s.replace)
            .on_submit(|s: &mut App, tx: &mut Tx| s.replace_one(tx))
            .on_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| app::on_key(s, ev, tx))
            .build(k);
        row()
            .w_full()
            .gap(GAP)
            .items_center()
            .child(col().key("replace-field").w(360.0).child(with))
            .child(row().key("replace-one").child(button("Replace", "Change this match and go to the next (Enter in this field)").on_press_tx(|s: &mut App, tx: &mut Tx| s.replace_one(tx)).build(k)))
            .child(row().key("replace-all").child(button("Replace all", "Change every match in the file").on_press_tx(|s: &mut App, tx: &mut Tx| s.replace_all(tx)).build(k)))
    });
    let first = row()
        .w_full()
        .gap(GAP)
        .items_center()
        .child(col().w(360.0).child(field))
        .child(text(count).key("find-count").font(k.ty.body).color(k.c.text_muted))
        .child(spacer())
        .child(button("Previous", "Previous match (Shift+F3)").on_press_tx(|s: &mut App, tx: &mut Tx| s.go_hit(-1, tx)).build(k))
        .child(button("Next", "Next match (Enter or F3)").on_press_tx(|s: &mut App, tx: &mut Tx| s.go_hit(1, tx)).build(k))
        .child(button("Close", "Close Find (Esc)").on_press(|s: &mut App| s.close_find()).build(k));
    bar = bar.child(first);
    if let Some(second) = second {
        bar = bar.child(second);
    }
    bar
}

fn help(s: &App, t: &Theme, layer: &mut Vec<El>) {
    let k = &t.k;
    let lines = KEYS.iter().map(|(key, what)| {
        row()
            .w_full()
            .gap(MARGIN)
            .child(text(*key).font(k.ty.body_medium).color(k.c.text_base).w(120.0))
            .child(text(*what).font(k.ty.body).color(k.c.text_muted).wrap().grow(1.0))
    });
    Dialog::new("help", "Keys")
        .open(s.help)
        .width(560.0)
        .fit()
        .on_close(|s: &mut App| s.help = false)
        .child(col().key("help-scroll").w_full().max_h(480.0).scroll(ScrollSpec { stick_bottom: false }).child(col().w_full().gap(GAP).px(16.0).py(GAP).children(lines)))
        .build(k, layer);
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dark = match s.store.settings.theme {
        Mode::Dark => true,
        Mode::Light => false,
        Mode::System => cx.system_dark(),
    };
    let t = theme::theme(dark);
    let k = t.k.clone();
    let shown = s.shown();
    let page: El = if shown.is_empty() {
        let words = if !s.problem.is_empty() { s.problem.as_str() } else { "This file is empty. Press Ctrl+E to write in it." };
        let mut empty = col().key("doc-empty").w_full().max_w(MEASURE).py(MARGIN * 2.0).gap(GAP * 2.0).child(text(words).font(k.ty.body).color(k.c.text_muted).wrap());
        if s.no_file() {
            empty = empty.child(
                row()
                    .gap(GAP)
                    .child(Button::new("Open a file").variant(ButtonVariant::Contrast).help("Open a Markdown file (Ctrl+O)").on_press_tx(|s: &mut App, tx: &mut Tx| s.leave(Next::Open, tx)).build(&k))
                    .child(Button::new("New file").variant(ButtonVariant::Outline).help("Start a new file (Ctrl+N)").on_press_tx(|s: &mut App, tx: &mut Tx| s.leave(Next::New, tx)).build(&k)),
            );
            if !s.recent.is_empty() {
                empty = empty.child(text("Files you opened before").font(k.ty.body_medium).color(k.c.text_muted).pt(GAP * 2.0));
                let mut list = col().key("recent").w_full().gap(GAP / 2.0);
                for (i, p) in s.recent.iter().enumerate() {
                    let part = |p: Option<&std::ffi::OsStr>| p.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let label = format!("{}  in  {}", short_name(&part(p.file_name())), short_name(&part(p.parent().and_then(|d| d.file_name()))));
                    let to = p.clone();
                    list = list.child(row().w_full().child(row().key(format!("recent-{i}")).child(
                        Button::new(label).variant(ButtonVariant::Ghost).help(p.display().to_string()).on_press_tx(move |s: &mut App, tx: &mut Tx| s.leave(Next::Go(to.clone(), false), tx)).build(&k),
                    )));
                }
                empty = empty.child(list);
            }
        }
        empty
    } else {
        let dark_rows = dark;
        let width = cx.layout_with("doc-rows", doc_width).unwrap_or(0);
        // Where the phrases the teacher's pen draws on are, each inside its own row, as the last frame laid them out.
        let ink: Rc<Vec<Placed>> = Rc::new(s.lesson.as_ref().map_or_else(Vec::new, |l| {
            // The lines of paint `n` inside the row at `o`: where its words are, with the words on one line joined.
            let lines = |n: usize, o: [f32; 4]| {
                let p = &l.paints[n];
                let count = s.rows.get(p.row).map(|r| row_text(s, r)).and_then(|src| Some(words_in(src, &phrase_in(src, &p.phrase)?).len())).unwrap_or(0);
                let mut words: Vec<[f32; 4]> = (0..count).filter_map(|w| cx.layout(&format!("tour-{n}-{w}"))).map(|r| [r[0] - o[0], r[1] - o[1], r[2], r[3]]).collect();
                words.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
                let mut lines: Vec<[f32; 4]> = Vec::new();
                for r in words {
                    match lines.last_mut() {
                        Some(line) if (line[1] - r[1]).abs() < r[3] / 2.0 => line[2] = r[0] + r[2] - line[0],
                        _ => lines.push(r),
                    }
                }
                lines
            };
            let one = |(n, p): (usize, &Paint)| {
                let Some(o) = s.rows.get(p.row).and_then(|row| cx.layout(&row.key)).filter(|_| p.traced()) else { return Placed::default() };
                // Both ends of an arrow are asked for in one build: a rectangle is known one frame after it is first asked for.
                Placed { lines: lines(n, o), to: p.to.filter(|&m| m < l.paints.len()).map(|m| lines(m, o)).unwrap_or_default() }
            };
            l.paints.iter().enumerate().map(one).collect()
        }));
        col()
            .key("doc-rows")
            .w_full()
            .max_w(MEASURE * s.scale().max(1.0) * s.store.settings.width)
            .growth(GrowthSpec::default())
            .virtual_rows(
                s.drawn(),
                64.0,
                |s: &App, i| Cow::Borrowed(s.rows[s.row_at(i)].key.as_str()),
                move |s: &App, i| page_row(s, s.row_at(i), &theme::theme(dark_rows), width as f32, &ink),
            )
            .virtual_rows_version(s.version.wrapping_mul(4099).wrapping_add(u64::from(width)))
            .on_visible_rows(|s: &mut App, seen: Range<usize>| s.saw_rows(seen))
    };
    let scroll = col()
        .key("doc-scroll")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .px(MARGIN * 2.0)
        .py(MARGIN)
        .items_center()
        .scroll(ScrollSpec { stick_bottom: false })
        .child(page);
    let mut parts: Vec<El> = Vec::new();
    if s.find_open {
        parts.push(find_bar(s, &t));
    }
    let editing = s.mode == View::Edit;
    parts.push(if editing { row().w_full().grow(1.0).min_h(0.0).child(editor(s, &t)).child(scroll.h_full()) } else { scroll.w_full() });
    let notice = if s.working.is_empty() { s.notice.clone() } else { s.working.clone() };
    if !notice.is_empty() {
        parts.push(
            row()
                .key("notice")
                .w_full()
                .px(MARGIN)
                .py(GAP)
                .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
                .child(text(notice).key("notice-text").font(k.ty.body).color(k.c.text_base).wrap().shrink()),
        );
    }
    let button = |label: &str, help: &str| Button::new(label).variant(ButtonVariant::Ghost).help(help);
    // Short labels: the row must still fit when "Edit" reads "Read" and Save is on.
    let focus_label = if s.focus.is_some() { "Whole file" } else { "One section" };
    // With no file there is nothing to find, score, explain or print: those buttons are off.
    let nofile = s.no_file();
    let tools: Vec<El> = vec![
        button("Find", "Find in this file (Ctrl+F)").disabled(nofile).on_press(|s: &mut App| s.open_find()).build(&k),
        button(focus_label, "Show only the section you are in, larger; or go back to the whole file (Ctrl+.)").disabled(nofile).on_press_tx(|s: &mut App, tx: &mut Tx| s.toggle_focus(tx)).build(&k),
        button("Mark", "Mark the selected words so they stay marked (Ctrl+H)").disabled(nofile).on_press_tx(|s: &mut App, tx: &mut Tx| s.mark_selection(tx)).build(&k).keeps_text_selection(),
        button(if editing { "Read" } else { "Edit" }, "Edit the file with the result beside it, or go back to reading (Ctrl+E)").on_press_tx(|s: &mut App, tx: &mut Tx| s.toggle_edit(tx)).build(&k),
        button("Save", "Save the file (Ctrl+S)").disabled(!s.dirty).on_press_tx(|s: &mut App, tx: &mut Tx| s.save(tx)).build(&k),
        button("Score", "Score this file out of 100, with every deduction and its line (F8)").disabled(nofile).on_press(|s: &mut App| s.toggle_score()).build(&k),
        button("Explain file", "Claude gives a tour of this file, step by step, and speaks (F5)").disabled(nofile).on_press(|s: &mut App| s.explain(true)).build(&k),
        button("Explain section", "Claude gives a tour of the section you are in (Shift+F5)").disabled(nofile).on_press(|s: &mut App| s.explain(false)).build(&k),
        button("Ask Claude", "Ask Claude about this file (Ctrl+K)").disabled(nofile).on_press(|s: &mut App| s.toggle_chat()).build(&k),
        button("PDF", "Save this file as a PDF (Ctrl+P)").disabled(nofile).on_press_tx(|s: &mut App, tx: &mut Tx| s.pdf(tx)).build(&k),
        button("Keys", "Every key Gloss answers to (F1)").on_press(|s: &mut App| s.help = true).build(&k),
    ];
    // The buttons sit in the band when they fit in one line. In a narrower window they go under it in two or three short rows, so none is cut off.
    let rows = cx.layout_with("toolbar", tool_rows).unwrap_or(0);
    let mut band = Toolbar::new();
    if rows == 0 {
        band = band.trailing(row().key("tools").gap(GAP).items_center().children(tools));
    } else {
        let per_row = tools.len().div_ceil(rows);
        let mut under = col().key("tools-wrapped").w_full().px(GAP).pb(GAP).gap(GAP / 2.0);
        let mut rest = tools.into_iter();
        loop {
            let line: Vec<El> = rest.by_ref().take(per_row).collect();
            if line.is_empty() {
                break;
            }
            under = under.child(row().gap(GAP).items_center().children(line));
        }
        parts.insert(0, under);
    }
    let main = col().w_full().h_full().min_h(0.0).children(parts);
    let side: El = match s.panel {
        Panel::Score => score_panel(s, &t),
        Panel::Chat => chat_panel(s, &t),
        Panel::Tour => tour_panel(s, &t),
        Panel::None => col(),
    };
    let base = SplitView::new(main)
        .sidebar(&s.sidebar, |s: &mut App| &mut s.sidebar, outline(s, &t, dark))
        .inspector(&s.inspector, |s: &mut App| &mut s.inspector, side)
        .toolbar(band)
        .titlebar_inset(cx.titlebar_inset())
        .reduced_motion(cx.is_reduced_motion())
        .build(&k);
    let mut layer: Vec<El> = Vec::new();
    help(s, &t, &mut layer);
    palette(s, &t, &mut layer);
    ask(s, &t, &mut layer);
    rune_kit::root(base, layer).on_drop_files(|s: &mut App, files: &[std::path::PathBuf], tx: &mut Tx| s.dropped(files, tx))
}

#[cfg(test)]
mod tests {
    use super::short_name;

    #[test]
    fn a_long_file_name_is_cut_to_one_line_and_a_short_one_is_kept() {
        assert_eq!(short_name("notes.md"), "notes.md");
        let cut = short_name("a-very-long-file-name-that-would-not-fit-in-the-question.md");
        assert_eq!(cut.chars().count(), 28);
        assert!(cut.starts_with("a-very-long-file-name-that-") && cut.ends_with('\u{2026}'), "{cut}");
        // Arabic letters take more than one byte each: the cut must count letters, not bytes.
        assert_eq!(short_name(&"\u{645}\u{644}\u{641}".repeat(20)).chars().count(), 28);
    }
}
