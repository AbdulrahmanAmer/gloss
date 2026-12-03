//! The file as one HTML page that needs nothing else, for a reader who has no Markdown program.
use std::path::Path;

const CSS: &str = r#":root { color-scheme: light dark; }
body { margin: 0; font: 17px/1.6 "Segoe UI", system-ui, sans-serif; color: #1b1b1f; background: #fbfbf9; }
main { max-width: 46rem; margin: 0 auto; padding: 2.5rem 1.5rem 5rem; }
h1, h2, h3, h4, h5, h6 { line-height: 1.25; margin: 2em 0 0.6em; }
h1 { font-size: 2rem; margin-top: 0; }
h2 { font-size: 1.5rem; padding-bottom: 0.3em; border-bottom: 1px solid #d9d9d4; }
a { color: #1a5fb4; }
img { max-width: 100%; }
code, pre, kbd { font-family: "Cascadia Mono", Consolas, monospace; font-size: 0.9em; }
code { background: #ecece7; padding: 0.1em 0.3em; border-radius: 4px; }
pre { background: #ecece7; padding: 1em; border-radius: 8px; overflow-x: auto; }
pre code { background: none; padding: 0; }
kbd { border: 1px solid #b9b9b3; border-bottom-width: 2px; border-radius: 4px; padding: 0.05em 0.35em; }
blockquote { margin: 1em 0; padding: 0.1em 1em; border-left: 4px solid #b9b9b3; color: #55555c; }
table { border-collapse: collapse; display: block; overflow-x: auto; margin: 1em 0; }
th, td { border: 1px solid #c9c9c3; padding: 0.4em 0.75em; text-align: left; vertical-align: top; }
th { background: #ecece7; }
hr { border: 0; border-top: 1px solid #c9c9c3; margin: 2em 0; }
mark { background: #ffe58a; color: inherit; }
ul.contains-task-list { list-style: none; padding-left: 1.2em; }
.markdown-alert { margin: 1em 0; padding: 0.1em 1em; border-left: 4px solid #1a5fb4; background: #eef3fa; }
.markdown-alert-title { font-weight: 600; }
.footnotes { margin-top: 3em; border-top: 1px solid #c9c9c3; font-size: 0.92em; }
@media (prefers-color-scheme: dark) {
  body { color: #e6e6e3; background: #17171a; }
  a { color: #8ab4f8; }
  code, pre, th { background: #26262b; }
  pre code { background: none; }
  h2, th, td, hr, .footnotes { border-color: #3a3a41; }
  blockquote { color: #a8a8ae; border-color: #4a4a52; }
  mark { background: #6b5a12; }
  .markdown-alert { background: #1c2533; }
}
@media print { main { max-width: none; padding: 0; } }
"#;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The whole page. `folder` is where the Markdown file is: pictures and links with a relative path are looked for there.
/// The HTML that is in the file is kept, so keys, small letters and folded parts look as written. The page forbids
/// scripts of every kind (its Content-Security-Policy line), so a file from someone else cannot run code in the browser.
pub fn page(source: &str, title: &str, folder: Option<&Path>) -> String {
    let mut options = crate::doc::options();
    options.render.r#unsafe = true;
    let body = comrak::markdown_to_html(source, &options);
    let base = folder
        .filter(|f| f.is_absolute())
        .map(|f| format!("<base href=\"file:///{}/\">\n", escape(f.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/").trim_end_matches('/'))))
        .unwrap_or_default();
    format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src * data: file:; style-src 'unsafe-inline'\">\n{base}<title>{}</title>\n<style>\n{CSS}</style>\n</head>\n<body>\n<main dir=\"auto\">\n{body}</main>\n</body>\n</html>\n",
        escape(title)
    )
}

#[cfg(test)]
mod tests {
    use super::page;
    use std::path::Path;

    const SRC: &str = "# Plan <A&B>\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n\n~~old~~ ==lit== and <kbd>Ctrl</kbd>\n\nNote[^1].\n\n[^1]: The note.\n\n<script>alert(1)</script>\n";

    #[test]
    fn the_page_holds_every_part_of_the_file_as_html() {
        let html = page(SRC, "Plan <A&B>", None);
        for part in ["<!doctype html>", "<title>Plan &lt;A&amp;B&gt;</title>", "<h1>", "<table>", "<td>1</td>", "type=\"checkbox\"", "<del>old</del>", "<mark>lit</mark>", "<kbd>Ctrl</kbd>", "class=\"footnotes\"", "The note."] {
            assert!(html.contains(part), "the page has no {part}:\n{html}");
        }
        assert!(!html.contains("<base "), "no folder was given");
    }

    #[test]
    fn the_page_forbids_scripts() {
        let html = page(SRC, "x", None);
        assert!(html.contains("Content-Security-Policy\" content=\"default-src 'none'"), "{html}");
        assert!(!html.contains("script-src"), "nothing may allow a script");
    }

    #[test]
    fn pictures_are_looked_for_in_the_folder_of_the_file() {
        let html = page("![p](pic.png)", "x", Some(Path::new(r"C:\My Notes\a")));
        assert!(html.contains("<base href=\"file:///C:/My Notes/a/\">"), "{html}");
        assert!(html.contains("<img src=\"pic.png\""), "{html}");
    }
}
