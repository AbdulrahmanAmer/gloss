//! The PDF promises of check 9, each tested on the laid-out pages.
use gloss_pdf::render;
use std::path::Path;

const FENCE: &str = "\x60\x60\x60";

fn page_of(pages: &[String], needle: &str) -> usize {
    let hits: Vec<usize> = pages.iter().enumerate().filter(|(_, p)| p.contains(needle)).map(|(i, _)| i).collect();
    assert_eq!(hits.len(), 1, "{needle} must be on exactly one page, found on {hits:?}");
    hits[0]
}

#[test]
fn headings_text_and_inline_styles_come_out_as_selectable_text() {
    let pdf = render("# Title here\n\nPlain **bold** *slanted* ~~gone~~ and a [link](https://example.test).\n\n## Second\n\n- one\n- [x] done\n\n> quoted words\n", "t", Path::new(".")).unwrap();
    assert!(pdf.bytes.starts_with(b"%PDF-"));
    assert_eq!(pdf.pages.len(), 1);
    for word in ["Title here", "bold", "slanted", "gone", "link", "Second", "one", "done", "quoted words"] {
        assert!(pdf.pages[0].contains(word), "{word} missing from: {}", pdf.pages[0]);
    }
}

#[test]
fn a_page_break_never_cuts_a_table_row() {
    let mut md = String::from("# Long table\n\n| Key | Notes |\n|---|---|\n");
    for r in 0..90 {
        md.push_str(&format!("| row{r}start | {} row{r}end |\n", "words that fill the cell and make it wrap over several lines ".repeat(4)));
    }
    let pdf = render(&md, "t", Path::new(".")).unwrap();
    assert!(pdf.pages.len() >= 3, "the table must run over pages, got {}", pdf.pages.len());
    for r in 0..90 {
        assert_eq!(page_of(&pdf.pages, &format!("row{r}start ")), page_of(&pdf.pages, &format!("row{r}end ")), "row {r} is cut by a page break");
    }
    assert!(pdf.pages.iter().all(|p| p.contains("Notes")), "the header row repeats on every page");
}

#[test]
fn a_page_break_never_cuts_a_line_of_code_and_code_keeps_colours() {
    let mut md = format!("# Code\n\n{FENCE}rust\n");
    // Each line wraps to about six lines on the page: long enough that Typst would split it if it could.
    for l in 0..80 {
        md.push_str(&format!("let line{l}a = \"{}\"; // line{l}z\n", "long text that wraps past the right edge of the page ".repeat(8)));
    }
    md.push_str(FENCE);
    let pdf = render(&md, "t", Path::new(".")).unwrap();
    assert!(pdf.pages.len() >= 3);
    for l in 0..80 {
        assert_eq!(page_of(&pdf.pages, &format!("line{l}a ")), page_of(&pdf.pages, &format!("line{l}z")), "code line {l} is cut by a page break");
    }
    assert!(pdf.text_colours.len() >= 4, "rust code is drawn in several colours, got {:?}", pdf.text_colours);
    let plain = render(&md.replace("rust\n", "\n"), "t", Path::new(".")).unwrap();
    assert!(plain.text_colours.len() < pdf.text_colours.len(), "code with no language named has fewer colours");
}

fn crc(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// A plain-colour PNG, written by hand (stored, not compressed) so the test needs no picture crate.
fn png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut raw = Vec::new();
    for _ in 0..h {
        raw.extend(std::iter::once(0).chain((0..w).flat_map(|_| rgb)));
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    let mut z = vec![0x78, 0x01, 0x01];
    z.extend((raw.len() as u16).to_le_bytes());
    z.extend((!(raw.len() as u16)).to_le_bytes());
    z.extend(&raw);
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut head = Vec::new();
    head.extend(w.to_be_bytes());
    head.extend(h.to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    for (kind, body) in [(b"IHDR", head), (b"IDAT", z), (b"IEND", Vec::new())] {
        out.extend((body.len() as u32).to_be_bytes());
        let mut chunk = kind.to_vec();
        chunk.extend(&body);
        out.extend(&chunk);
        out.extend(crc(&chunk).to_be_bytes());
    }
    out
}

#[test]
fn a_local_picture_is_put_in_and_a_missing_one_is_named() {
    let dir = std::env::temp_dir().join(format!("gloss pdf {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("red dot.png"), png(8, 8, [220, 30, 30])).unwrap();
    let md = "# Pictures\n\n![a red dot](red%20dot.png)\n\n![gone](nowhere.png)\n\n![far](https://example.test/x.png)\n";
    let (src, images) = gloss_pdf::typst_source(&gloss_core::doc::Doc::parse(md), "t", &dir);
    assert_eq!(images.len(), 1, "{src}");
    assert!(src.contains("Picture not found: gone (nowhere.png)") && src.contains("Picture on the web: far"));
    let pdf = render(md, "t", &dir).unwrap();
    assert!(pdf.bytes.windows(6).any(|w| w == b"/Image"), "the PDF holds an image object");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn odd_input_still_gives_a_pdf() {
    for md in ["", "\n\n", "| a |\n|---|\n", "[[x]] #let y = 1 \\ \" $ @ <b> * _ \x60", "1. one\n   - deep\n     1. deeper\n\n[^1]: note\n\ntext[^1]\n", "---\ntitle: x\n---\n\n> [!WARNING]\n> careful\n\n<details><summary>More</summary>\n\nhidden\n\n</details>\n"] {
        let pdf = render(md, "t", Path::new(".")).unwrap_or_else(|e| panic!("{md:?}: {e}"));
        assert!(pdf.bytes.starts_with(b"%PDF-"), "{md:?}");
    }
}
