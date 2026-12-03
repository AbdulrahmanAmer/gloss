//! One test per scorer rule family. Each asserts the line and the reason, not just the number.
use gloss_core::doc::Doc;
use gloss_core::score::{parse_judgement, score, Judge, Part, Score};
use std::path::Path;

const FENCE: &str = "\x60\x60\x60";

fn run(src: &str) -> Score {
    score(&Doc::parse(src), src, Some(Path::new(env!("CARGO_MANIFEST_DIR"))))
}

fn has(s: &Score, part: Part, line: usize, needle: &str) -> bool {
    s.part(part).deductions.iter().any(|d| d.line == line && d.points > 0 && d.reason.contains(needle))
}

fn dump(s: &Score) -> String {
    s.to_markdown("test")
}

#[test]
fn a_clean_direct_file_keeps_full_markdown_marks() {
    let s = run("# Build plan for the reader\n\nThis file explains what we must build first.\n\n- one\n- two\n");
    assert_eq!(s.part(Part::Markdown).score, 25, "{}", dump(&s));
    assert_eq!(s.part(Part::Goal).score, 25, "{}", dump(&s));
    assert_eq!(s.total, s.parts.iter().map(|p| p.score).sum::<u32>());
    assert_eq!(s.parts.len(), 4);
}

#[test]
fn broken_file_links_and_anchors_name_their_lines() {
    let s = run("# Title\n\nThis file explains the plan. You must read [the spec](missing-file.md).\n\nSee [top](#title), [real](Cargo.toml) and [bad](#nowhere).\n");
    assert!(has(&s, Part::Markdown, 3, "does not exist: missing-file.md"), "{}", dump(&s));
    assert!(has(&s, Part::Markdown, 5, "#nowhere"), "{}", dump(&s));
    let all: String = s.part(Part::Markdown).deductions.iter().map(|d| d.reason.clone()).collect();
    assert!(!all.contains("#title") && !all.contains("Cargo.toml"), "good links must not be reported: {all}");
    assert_eq!(s.part(Part::Markdown).score, 25 - 6);
}

#[test]
fn a_skipped_heading_level_is_reported() {
    let s = run("# A title\n\ntext here\n\n### Deep\n\ntext\n");
    assert!(has(&s, Part::Markdown, 5, "jumps from level 1 to level 3"), "{}", dump(&s));
}

#[test]
fn an_unclosed_code_fence_is_reported_and_a_closed_one_is_not() {
    let open = run(&format!("# A title\n\n{FENCE}rust\nfn a() {{}}\n"));
    assert!(has(&open, Part::Markdown, 3, "never closed"), "{}", dump(&open));
    let closed = run(&format!("# A title\n\n{FENCE}rust\nfn a() {{}}\n{FENCE}\n"));
    assert!(!closed.part(Part::Markdown).deductions.iter().any(|d| d.reason.contains("never closed")), "{}", dump(&closed));
}

#[test]
fn a_table_row_with_missing_cells_is_reported() {
    let s = run("# A title\n\n| a | b |\n|---|---|\n| 1 | 2 |\n| 1 |\n");
    assert!(has(&s, Part::Markdown, 6, "Table row has 1 cells; the header has 2"), "{}", dump(&s));
}

#[test]
fn images_without_alt_text_and_missing_image_files_are_reported() {
    let s = run("# A title\n\n![](http://example.test/a.png)\n\n![shot](no-such-picture.png)\n");
    assert!(has(&s, Part::Markdown, 3, "no alternative text"), "{}", dump(&s));
    assert!(has(&s, Part::Markdown, 5, "Image points to a file that does not exist: no-such-picture.png"), "{}", dump(&s));
}

#[test]
fn undefined_and_unused_footnotes_are_reported() {
    let s = run("# A title\n\nText[^1] and more[^zz].\n\n[^1]: note\n[^2]: unused\n");
    assert!(has(&s, Part::Markdown, 3, "used but never defined"), "{}", dump(&s));
    assert!(has(&s, Part::Markdown, 6, "[^2] is defined but never used"), "{}", dump(&s));
}

#[test]
fn an_empty_file_does_not_panic_and_scores_low() {
    let s = run("");
    assert_eq!(s.parts.len(), 4);
    assert!(s.total <= 25, "{}", dump(&s));
    assert!(has(&s, Part::Goal, 1, "empty"));
}

#[test]
fn filler_phrases_name_their_lines() {
    let s = run("# Plan for the build\n\nThis file explains the plan.\n\nBasically, we need to ship.\nIt is important to note that tests pass.\n");
    assert!(has(&s, Part::Point, 5, "\"basically\""), "{}", dump(&s));
    assert!(has(&s, Part::Point, 6, "\"it is important to note\""), "{}", dump(&s));
    assert_eq!(s.part(Part::Point).score, 23);
}

#[test]
fn a_paragraph_that_says_an_earlier_one_again_points_back_at_it() {
    let s = run("# Speed goal\n\nThe release build must start in under half a second on this laptop with the real file.\n\nOn this laptop the release build must start in under half a second with the real file.\n");
    assert!(has(&s, Part::Point, 5, "Says the same as line 3 again"), "{}", dump(&s));
}

#[test]
fn goal_rules_report_a_missing_title_purpose_and_ask() {
    let none = run("The weather was nice and the birds sang all day long.\n");
    assert!(has(&none, Part::Goal, 1, "does not start with a title heading"), "{}", dump(&none));
    let vague = run("# Kitchen\n\nThe weather was nice and the birds sang all day long.\n");
    assert!(has(&vague, Part::Goal, 1, "does not say what the file is about"), "{}", dump(&vague));
    assert!(has(&vague, Part::Goal, 3, "do not say what this file is"), "{}", dump(&vague));
    assert!(has(&vague, Part::Goal, 3, "do not say what the file wants"), "{}", dump(&vague));
    let warm = run("# Report on the build\n\nFirst of all, it is no secret that builds are slow.\n");
    assert!(has(&warm, Part::Goal, 3, "warms up"), "{}", dump(&warm));
}

#[test]
fn structure_rules_report_missing_headings_empty_sections_and_walls() {
    let long: String = (0..50).map(|i| format!("Paragraph {i} talks about topic{i} alpha{i} beta{i} gamma{i} delta{i}.\n\n")).collect();
    let s = run(&long);
    assert!(has(&s, Part::Structure, 1, "no headings"), "{}", dump(&s));
    let s = run("# A title\n\n## Bee\n\n## Sea\n\ntext\n");
    assert!(has(&s, Part::Structure, 3, "Section \"Bee\" is empty"), "{}", dump(&s));
    assert!(!s.part(Part::Structure).deductions.iter().any(|d| d.reason.contains("\"A title\"")), "{}", dump(&s));
    let wall = (0..130).map(|i| format!("word{i}")).collect::<Vec<_>>().join(" ");
    let s = run(&format!("# A title\n\n{wall}.\n"));
    assert!(has(&s, Part::Structure, 3, "Paragraph has 130 words"), "{}", dump(&s));
}

#[test]
fn a_rule_stops_costing_points_at_its_cap_but_still_lists_the_fault() {
    let body: String = (0..12).map(|i| format!("Basically point {i} stands.\n\n")).collect();
    let s = run(&format!("# Plan for the build\n\nThis file explains what we must do.\n\n{body}"));
    let fillers: Vec<_> = s.part(Part::Point).deductions.iter().filter(|d| d.reason.contains("basically")).collect();
    assert_eq!(fillers.len(), 12);
    assert_eq!(fillers.iter().map(|d| d.points).sum::<u32>(), 8);
    assert!(fillers.last().unwrap().reason.contains("limit"));
}

#[test]
fn claudes_judgement_is_read_from_json_and_scores_are_recomputed() {
    let reply = format!(
        "Here it is:\n{FENCE}json\n{}\n{FENCE}\n",
        r#"{"goal":{"score":99,"deductions":[{"line":3,"points":4,"reason":"No ask."},{"line":999,"points":2.6,"reason":"Late."},{"line":1,"points":0,"reason":"x"}]},"point":{"deductions":[]}}"#
    );
    let (goal, point) = parse_judgement(&reply, 10).unwrap();
    assert_eq!((goal.score, goal.judge, goal.deductions.len()), (18, Judge::Claude, 2));
    assert_eq!(goal.deductions[1].line, 10, "a line past the end is pulled back into the file");
    assert_eq!(point.score, 25);
    assert!(parse_judgement("Sorry, I cannot.", 10).is_err());
    assert!(parse_judgement("{\"goal\":3}", 10).is_err());

    let mut s = run("# Kitchen\n\nThe weather was nice and the birds sang all day long.\n");
    s.replace(goal);
    assert_eq!(s.part(Part::Goal).score, 18);
    assert_eq!(s.total, s.parts.iter().map(|p| p.score).sum::<u32>());
    assert!(s.to_markdown("x.md").contains("- line 3: -4  No ask."));
}

#[test]
fn the_fixture_that_circles_its_point_scores_clearly_lower_than_the_direct_one() {
    let circling = include_str!("../../../fixtures/circling.md");
    let direct = include_str!("../../../fixtures/direct.md");
    let (c, d) = (run(circling), run(direct));
    println!("{}\n{}", c.to_markdown("circling.md"), d.to_markdown("direct.md"));
    assert!(d.total >= c.total + 25, "direct {} vs circling {}", d.total, c.total);
    assert!(c.part(Part::Point).score <= 8, "circling Point = {}", c.part(Part::Point).score);
    assert!(d.part(Part::Point).score >= 22, "direct Point = {}", d.part(Part::Point).score);
}
