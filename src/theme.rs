//! The look, decided once. One margin, five type sizes (14, 16, 18, 22, 30), one accent.
//! The accent is marker ink: it means "this is the place": the section you are in, a passage you
//! marked, the match you are on. Nothing else uses it.
use rune::{Color, TextStyle, oklch};
use rune_kit::{Kit, MarkdownStyle, PaletteSeed};

/// The one margin: the edge of every region and the gap between regions.
pub const MARGIN: f32 = 24.0;
/// The gap between parts inside one region.
pub const GAP: f32 = 8.0;
/// Width of the reading column in points.
pub const MEASURE: f32 = 760.0;

pub struct Theme {
    pub k: Kit,
    pub accent: Color,
    /// Fill behind a passage the reader marked.
    pub mark: Color,
    /// Fill behind a search match, and behind the match the reader is on.
    pub hit: Color,
    pub hit_current: Color,
    /// Fill behind a whole block: the lines a tour step is about, the place a jump landed on.
    pub lit: Color,
    /// Fill behind a phrase the teacher coloured, one per role, in the order of Role::ALL.
    pub roles: [Color; 9],
    /// The teacher's pen: what a tour draws on the page.
    pub ink: Color,
}

impl Theme {
    pub fn role(&self, role: gloss_core::tour::Role) -> Color {
        self.roles[gloss_core::tour::Role::ALL.iter().position(|r| *r == role).unwrap_or(0)]
    }
}

thread_local! {
    static MADE: [std::cell::OnceCell<std::rc::Rc<Theme>>; 2] = const { [std::cell::OnceCell::new(), std::cell::OnceCell::new()] };
}

/// The dark or the light look. Each is built once and shared.
pub fn theme(dark: bool) -> std::rc::Rc<Theme> {
    MADE.with(|made| made[usize::from(dark)].get_or_init(|| std::rc::Rc::new(build(dark))).clone())
}

fn build(dark: bool) -> Theme {
    // Marker ink fills behind words. As text on the light page it is too pale to read, so text and lines get a darker one there.
    let marker = if dark { oklch(0.84, 0.15, 85.0) } else { oklch(0.66, 0.15, 72.0) };
    let accent = if dark { marker } else { oklch(0.52, 0.13, 65.0) };
    let bg = if dark { oklch(0.185, 0.006, 85.0) } else { oklch(0.985, 0.006, 85.0) };
    let fg = if dark { oklch(0.93, 0.012, 85.0) } else { oklch(0.25, 0.012, 80.0) };
    // goal, claim, evidence, number, action, risk, term, example, filler
    let hues: [(f32, f32); 9] = [(0.11, 150.0), (0.11, 255.0), (0.10, 200.0), (0.12, 305.0), (0.11, 55.0), (0.13, 25.0), (0.12, 340.0), (0.11, 110.0), (0.0, 0.0)];
    let roles = hues.map(|(chroma, hue)| if dark { oklch(0.42, chroma, hue) } else { oklch(0.88, chroma * 0.7, hue) });
    let ink = if dark { oklch(0.76, 0.17, 30.0) } else { oklch(0.56, 0.21, 30.0) };
    let mut k = Kit::from_palette(PaletteSeed { bg, fg, accent });
    // Nothing on screen is smaller than 14 points.
    let ty = &mut k.ty;
    for st in [
        &mut ty.ui,
        &mut ty.ui_medium,
        &mut ty.ui_compact,
        &mut ty.small,
        &mut ty.small_medium,
        &mut ty.body,
        &mut ty.body_medium,
        &mut ty.text_small,
        &mut ty.text_small_medium,
        &mut ty.text_xsmall,
        &mut ty.text_xsmall_medium,
        &mut ty.mono,
    ] {
        if st.size < 14.0 {
            st.size = 14.0;
            if st.line_height > 0.0 && st.line_height < 20.0 {
                st.line_height = 20.0;
            }
        }
    }
    Theme { accent, mark: marker.alpha(if dark { 0.34 } else { 0.42 }), hit: marker.alpha(0.22), hit_current: marker.alpha(0.75), lit: marker.alpha(if dark { 0.1 } else { 0.22 }), roles, ink, k }
}

/// How the document is drawn. "scale" is the reader's text zoom.
pub fn markdown(t: &Theme, scale: f32) -> MarkdownStyle {
    let f = |size: f32, weight: f32, line: f32| TextStyle::new(size * scale, weight).lh(line * scale);
    MarkdownStyle::from_kit(&t.k)
        .body_font(f(16.0, 400.0, 26.0))
        .heading_font(1, f(30.0, 650.0, 38.0))
        .heading_font(2, f(22.0, 620.0, 30.0))
        .heading_font(3, f(18.0, 620.0, 26.0))
        .heading_font(4, f(16.0, 650.0, 26.0))
        .heading_font(5, f(16.0, 650.0, 26.0))
        .heading_font(6, f(16.0, 650.0, 26.0))
        .code_block_font(f(14.0, 400.0, 21.0).mono())
        .table_font(f(14.0, 400.0, 21.0))
        // No box round a table: a table narrower than the column would sit in a box as wide as the column.
        .table_outline(None)
        .highlight_bg(t.hit)
        .highlight_current_bg(t.hit_current)
}
