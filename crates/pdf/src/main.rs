//! gloss-pdf <file.md> <out.pdf>: writes the Markdown file as a PDF. Exit code 0 on success; on failure
//! the reason goes to stderr and the exit code is 1.
use std::path::Path;

fn run() -> Result<String, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output] = args.as_slice() else { return Err("usage: gloss-pdf <file.md> <out.pdf>".into()) };
    let input = Path::new(input);
    let loaded = gloss_core::load::read(input).map_err(|e| format!("Cannot read {}: {e}", input.display()))?;
    let title = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let base = input.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let pdf = gloss_pdf::render(&loaded.text, &title, base)?;
    std::fs::write(output, &pdf.bytes).map_err(|e| format!("Cannot write {output}: {e}"))?;
    Ok(format!("{} pages, {} bytes", pdf.pages.len(), pdf.bytes.len()))
}

fn main() {
    match run() {
        Ok(done) => println!("{done}"),
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1);
        }
    }
}
