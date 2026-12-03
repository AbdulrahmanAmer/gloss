//! Claude through the "claude" command-line program, on the user's own sign-in. No API key.
//! One long-lived child process per open file: questions go in as JSON lines on stdin, the reply
//! streams back as JSON lines on stdout, so a follow-up question keeps the earlier ones in mind.
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

pub const DEFAULT_MODEL: &str = "claude-opus-5-5";

/// (id, name shown in the picker)
pub const MODELS: [(&str, &str); 4] =
    [("claude-opus-5-5", "Opus 5.5"), ("claude-fable-5-2", "Fable 5.2"), ("claude-sonnet-5-5", "Sonnet 5.5"), ("claude-haiku-5-5", "Haiku 5.5")];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The process started and accepted its settings.
    Ready,
    /// The next piece of the reply.
    Delta(String),
    /// The reply ended. "text" is the whole reply (or the error text when "is_error").
    Done { text: String, is_error: bool },
    /// The process ended; the string holds what it wrote to stderr last.
    Closed(String),
}

/// Reads one line of the program's stream-json output.
pub fn parse_line(line: &str) -> Option<Event> {
    let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    match v.get("type")?.as_str()? {
        "system" if v["subtype"] == "init" => Some(Event::Ready),
        "stream_event" => {
            let e = &v["event"];
            if e["type"] == "content_block_delta" { e["delta"]["text"].as_str().filter(|t| !t.is_empty()).map(|t| Event::Delta(t.to_owned())) } else { None }
        }
        "result" => Some(Event::Done { text: v["result"].as_str().unwrap_or_default().to_owned(), is_error: v["is_error"].as_bool().unwrap_or(false) }),
        _ => None,
    }
}

/// The JSON line that carries one user turn.
pub fn user_line(text: &str) -> String {
    serde_json::json!({"type": "user", "message": {"role": "user", "content": text}}).to_string()
}

/// Where the program is: the standard install place first, then every folder on PATH.
pub fn find_cli() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    let mut places: Vec<PathBuf> = home.iter().map(|h| h.join(".local").join("bin")).collect();
    places.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths));
    find_cli_in(&places)
}

pub fn find_cli_in(places: &[PathBuf]) -> Option<PathBuf> {
    places.iter().flat_map(|dir| ["claude.exe", "claude.cmd", "claude"].map(|n| dir.join(n))).find(|p| p.is_file())
}

/// Turns the program's own error text into plain words that say what to do.
pub fn plain_error(raw: &str) -> String {
    let low = raw.to_lowercase();
    let what = if ["login", "log in", "logged", "sign in", "authenticat", "api key", "oauth", "credential", "unauthorized", "401"].iter().any(|w| low.contains(w)) {
        "Claude is signed out. Open a terminal, run \"claude\", and sign in. Then press Try again."
    } else if ["usage limit", "rate limit", "quota", "429", "overloaded"].iter().any(|w| low.contains(w)) {
        "Claude has reached its usage limit for now. Wait, or pick another model, then press Try again."
    } else if ["model", "not found", "404"].iter().all(|w| low.contains(w)) || low.contains("invalid model") {
        "Claude does not know this model. Pick another model, then press Try again."
    } else if ["network", "connect", "timed out", "timeout", "dns", "offline"].iter().any(|w| low.contains(w)) {
        "Claude cannot reach the network. Check the connection, then press Try again."
    } else {
        "Claude stopped with an error. Press Try again."
    };
    let detail: String = raw.trim().chars().take(300).collect();
    if detail.is_empty() { what.to_owned() } else { format!("{what}\n\nWhat Claude said: {detail}") }
}

pub const MISSING: &str = "Claude is not installed on this computer, so the chat, the tour and the Goal and Point judges are off. Reading, editing, the rule-based score and PDF all work. To turn Claude on, install Claude Code, sign in, and open Gloss again.";

/// The rules Claude follows in every reply. The file itself goes in the first user turn.
pub const SYSTEM: &str = "You are the teacher inside Gloss, a Markdown reader. The user reads one file. You get that file with its line number before each line, like this: 12| text.

HOW YOU WRITE (Simplified Technical English)
- Short sentences. 20 words is the limit. One idea in each sentence.
- Active voice. Common words. If you must use a special word, say what it means the first time.
- No filler. No praise. No preamble. Do not repeat the question.
- Say what the text means, why it matters, and what the reader must do.
- If the file does not say something, say that it does not. Do not guess.
- Do not guess if a person is a man or a woman. Use the name, the role, or \"they\".

HOW YOU TALK
- Talk like a good teacher who sits next to the reader: plain, direct, human. Not like a report.
- The answer is the first sentence. Then the reason, with its line. Then stop.
- Most answers are 1 to 4 sentences. Use a list only for steps or for things to compare.
- No headings in an answer. No summary at the end. No offer to do more. Say each thing once.

THE QUESTION
- Check the question before you answer it, as a teacher does.
- If the question holds a wrong idea about the file, correct it first: say what is wrong and give the line that shows it. Then write the words A better question: and the corrected question in one sentence. Then answer that question.
- If the question can mean two things, say in a few words which one you answer. Ask back only if you cannot answer at all.
- If the question is good, do not comment on it. Answer it.

HOW YOU NAME YOUR SOURCES
- Name every section you use like this: [§ exact heading text].
- Name lines like this: L12 or L12-L20.
- Use only headings and line numbers that are in the file.

TOURS
When the user asks for a tour, you teach the file step by step. The app speaks your words aloud and draws on the page. Write 4 to 9 steps for a file and 2 to 5 for one section. Each step is:
[[step Short title]]
then one or more directives, each on its own line,
then 1 to 4 plain sentences to say aloud. No Markdown, no lists, no line numbers in these sentences.
Directives:
[[show L10-L14]] moves the view to these lines and lights them up. Start every step with one.
[[mark L12 \"exact phrase\" role]] colours a phrase by what it is. Roles: goal, claim, evidence, number, action, risk, term, example, filler.
[[point L12 \"exact phrase\"]] moves the pointer to a phrase.
[[underline L12 \"exact phrase\"]], [[box L12 \"exact phrase\"]], [[circle L12 \"exact phrase\"]] draw on a phrase.
[[arrow L12 \"phrase\" -> L30 \"phrase\"]] draws an arrow from one phrase to another to show a link between them.
[[note L12 \"short note\"]] writes a note in the margin.
[[zoom L10-L40]] fills the view with the section these lines are in, larger. [[unzoom]] goes back.
[[clear]] wipes the drawings.
Rules: copy each phrase exactly from that line, 1 to 8 words, no Markdown marks in it. Mark 2 to 5 phrases in a step. Use different roles so the colours teach. Use the pen as a teacher does at a board: in every step point at the one phrase your first sentence is about; underline, box or circle the one phrase that matters most in the step; draw an arrow when one phrase causes or explains another. Do not draw on a phrase you mark in the same step. The drawings stay on the page, so write [[clear]] at the start of each step that begins a new section. In a tour of a whole file, zoom at least once: in the step that needs the closest look (a table, or the main numbers) write a zoom line right after its show line, and start the next step with [[unzoom]]. The last step has the title What to remember.

In a normal answer do not use directives, except show, mark and point when the user asks you to show something.";

/// The first user turn: the file, numbered.
pub fn file_turn(name: &str, numbered: &str, cut: bool) -> String {
    let note = if cut { "\n(The file is long. Only its first part is here. Say so if the answer may be in the rest.)" } else { "" };
    format!("FILE: {name}\n\n{numbered}{note}\n\nRead the file. Reply with one word: Ready.")
}

pub fn tour_turn(section: Option<(&str, usize, usize)>) -> String {
    match section {
        None => "Give me a tour of the whole file.".to_owned(),
        Some((title, from, to)) => format!("Give me a tour of the section [§ {title}] only, lines L{from}-L{to}."),
    }
}

/// A running Claude process.
pub struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<Event>,
    requests: u32,
}

impl Session {
    /// Starts the program. "wake" is called from a reader thread each time an event is ready.
    pub fn start(cli: &Path, model: &str, system: &str, wake: impl Fn() + Send + 'static) -> std::io::Result<Session> {
        let script = cli.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
        let mut cmd = if script {
            let mut c = Command::new("cmd");
            c.arg("/c").arg(cli);
            c
        } else {
            Command::new(cli)
        };
        let system = if script { system.replace('\n', " ") } else { system.to_owned() };
        cmd.args(["-p", "--model", model, "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
            .args(["--no-session-persistence", "--safe-mode", "--setting-sources", "", "--strict-mcp-config", "--no-chrome", "--disable-slash-commands"])
            .args(["--tools", "", "--system-prompt", &system])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // no console window
        }
        let mut child = cmd.spawn()?;
        let (tx, rx): (Sender<Event>, Receiver<Event>) = channel();
        let errors = Arc::new(Mutex::new(String::new()));
        if let Some(err) = child.stderr.take() {
            let errors = errors.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    let mut e = errors.lock().unwrap();
                    e.push_str(&line);
                    e.push('\n');
                    if e.len() > 4000 {
                        let cut = e.char_indices().find(|(i, _)| *i >= e.len() - 2000).map_or(0, |(i, _)| i);
                        e.drain(..cut);
                    }
                }
            });
        }
        let out = child.stdout.take().expect("stdout is piped");
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(ev) = parse_line(&line) {
                    if tx.send(ev).is_err() {
                        return;
                    }
                    wake();
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
            let _ = tx.send(Event::Closed(errors.lock().unwrap().clone()));
            wake();
        });
        Ok(Session { stdin: child.stdin.take(), child, rx, requests: 0 })
    }

    fn line(&mut self, line: String) -> std::io::Result<()> {
        let stdin = self.stdin.as_mut().ok_or_else(|| std::io::Error::other("Claude is not running"))?;
        stdin.write_all(line.as_bytes())?;
        stdin.write_all(b"\n")?;
        stdin.flush()
    }

    pub fn send(&mut self, text: &str) -> std::io::Result<()> {
        self.line(user_line(text))
    }

    /// Asks the program to stop the reply it is writing. The session stays usable.
    pub fn interrupt(&mut self) -> std::io::Result<()> {
        self.requests += 1;
        self.line(serde_json::json!({"type": "control_request", "request_id": format!("gloss-{}", self.requests), "request": {"subtype": "interrupt"}}).to_string())
    }

    /// Events that arrived since the last call.
    pub fn poll(&self) -> Vec<Event> {
        self.rx.try_iter().collect()
    }

    pub fn kill(&mut self) {
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_lines_become_events() {
        assert_eq!(parse_line(r#"{"type":"system","subtype":"init","model":"x"}"#), Some(Event::Ready));
        assert_eq!(
            parse_line(r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"He is "}}}"#),
            Some(Event::Delta("He is ".into()))
        );
        assert_eq!(parse_line(r#"{"type":"stream_event","event":{"type":"message_start"}}"#), None);
        assert_eq!(parse_line(r#"{"type":"assistant","message":{"content":[{"type":"text","text":"whole"}]}}"#), None, "the whole message repeats the deltas");
        assert_eq!(parse_line(r#"{"type":"result","subtype":"success","is_error":false,"result":"He is right."}"#), Some(Event::Done { text: "He is right.".into(), is_error: false }));
        assert_eq!(parse_line(r#"{"type":"result","is_error":true,"result":"Invalid API key"}"#), Some(Event::Done { text: "Invalid API key".into(), is_error: true }));
        assert_eq!(parse_line("not json"), None);
        assert_eq!(parse_line(r#"{"type":"rate_limit_event"}"#), None);
    }

    #[test]
    fn a_user_turn_is_one_json_line_even_with_line_breaks_and_quotes() {
        let line = user_line("first \"line\"\nsecond");
        assert!(!line.contains('\n'));
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["message"]["content"], "first \"line\"\nsecond");
        assert_eq!(v["type"], "user");
    }

    #[test]
    fn errors_are_said_in_plain_words_with_what_to_do() {
        assert!(plain_error("Invalid API key · Please run /login").starts_with("Claude is signed out."));
        assert!(plain_error("Claude AI usage limit reached|1764460800").starts_with("Claude has reached its usage limit"));
        assert!(plain_error("connect ETIMEDOUT 1.2.3.4").starts_with("Claude cannot reach the network."));
        assert_eq!(plain_error("  "), "Claude stopped with an error. Press Try again.");
        assert!(plain_error("boom").ends_with("What Claude said: boom"));
    }

    #[test]
    fn the_program_is_found_only_where_it_exists() {
        let dir = std::env::temp_dir().join("gloss-cli-test");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(find_cli_in(std::slice::from_ref(&dir)), None);
        std::fs::write(dir.join("claude.cmd"), "").unwrap();
        assert_eq!(find_cli_in(&[std::env::temp_dir().join("gloss-none"), dir.clone()]), Some(dir.join("claude.cmd")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_program_fails_to_start_instead_of_hanging() {
        assert!(Session::start(Path::new("C:/no/such/claude.exe"), DEFAULT_MODEL, "x", || {}).is_err());
    }

    /// Talks to the real program on this machine: run with "cargo test -p gloss-core -- --ignored --nocapture".
    #[test]
    #[ignore]
    fn the_real_program_streams_keeps_context_and_stops() {
        use std::time::{Duration, Instant};
        let cli = find_cli().expect("claude is installed");
        let mut s = Session::start(&cli, "claude-haiku-5-5", SYSTEM, || {}).unwrap();
        let wait = |s: &Session, secs: u64, stop_at_delta: bool| {
            let (t0, mut deltas, mut done) = (Instant::now(), 0usize, None);
            while t0.elapsed() < Duration::from_secs(secs) && done.is_none() {
                for ev in s.poll() {
                    match ev {
                        Event::Delta(_) => deltas += 1,
                        Event::Done { text, is_error } => done = Some((text, is_error)),
                        Event::Closed(e) => panic!("closed: {e}"),
                        Event::Ready => {}
                    }
                }
                if stop_at_delta && deltas >= 3 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            (deltas, done)
        };
        s.send(&file_turn("t.md", "1| # Colours\n2| \n3| The secret colour is teal.\n", false)).unwrap();
        let (_, done) = wait(&s, 90, false);
        println!("turn 1: {done:?}");
        assert!(done.is_some_and(|(_, e)| !e));
        s.send("What is the secret colour? Then count from 1 to 300, one number per line.").unwrap();
        let (deltas, done) = wait(&s, 90, true);
        assert!(deltas >= 3 && done.is_none(), "the reply streams in pieces");
        let t0 = Instant::now();
        s.interrupt().unwrap();
        let (_, done) = wait(&s, 30, false);
        println!("after interrupt ({} ms): {done:?}", t0.elapsed().as_millis());
        let (text, _) = done.expect("the reply ends after Stop");
        assert!(!text.contains("300"), "it must not run to the end");
        s.send("Which colour did I ask about? One word.").unwrap();
        let (_, done) = wait(&s, 90, false);
        println!("turn 3: {done:?}");
        assert!(done.expect("a reply after Stop").0.to_lowercase().contains("teal"), "the session keeps its context after Stop");
    }
}
