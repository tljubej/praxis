//! The book's own gates, and the site's: the harness that re-runs the book's
//! examples, and the prose against the files it quotes.
//!
//! `docs/book/examples/verify.sh` re-runs every example against its expectation
//! file, and `just ci` runs it. What it cannot see is the prose around them: a
//! fence that stopped quoting its example, a table that lagged the catalog, a
//! link to a heading that was renamed, a figure on the site a sweep behind the
//! report. Those are compared here, by reading the files at test time — the
//! `design_doc.rs` precedent: a test that quotes a file can drift from it, a test
//! that reads it cannot.

use std::path::Path;
use std::process::Command;

mod common;

use common::{bin_path, workspace_root};

/// `verify.sh` runs each example from the example's own directory, so a
/// `PRAXIS` written relative to where the script was started must still name
/// the binary once it is there.
///
/// `just book-verify` passes an absolute path, which is why CI never saw this:
/// `PRAXIS=target/debug/praxis ./docs/book/examples/verify.sh` exited 127 on
/// every example. The binary is named relative to its own grandparent, so the
/// path is relative wherever the target directory is.
#[test]
fn verify_sh_runs_with_a_relative_praxis() {
    let bin = bin_path();
    let profile = bin.parent().expect("the binary is in a profile directory");
    let start = profile
        .parent()
        .expect("the profile is in a target directory");
    let relative = Path::new(profile.file_name().expect("a profile name")).join("praxis");

    let script = workspace_root().join("docs/book/examples/verify.sh");
    let out = Command::new("bash")
        .arg(&script)
        // The smallest directory with a success, an input and a crash session.
        .arg("intro")
        .env("PRAXIS", &relative)
        .current_dir(start)
        .output()
        .expect("bash runs verify.sh");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains(" ok, 0 failed"),
        "verify.sh with PRAXIS={} from {} must pass, got:\n{stdout}{}",
        relative.display(),
        start.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The text of every `<span>` in `page` whose `attr` is `name`, in order.
fn spans<'p>(page: &'p str, attr: &str, name: &str) -> Vec<&'p str> {
    let marker = format!("{attr}=\"{name}\"");
    page.match_indices(&marker)
        .map(|(at, _)| {
            let open = at + page[at..].find('>').expect("the marked tag closes") + 1;
            let close = open + page[open..].find('<').expect("the marked span closes");
            &page[open..close]
        })
        .collect()
}

/// `benchmarks/report.py`'s `fmt_time`, which renders the page's table too.
fn fmt_time(seconds: f64) -> String {
    if seconds >= 1.0 {
        format!("{seconds:.2} s")
    } else {
        format!("{:.0} ms", seconds * 1000.0)
    }
}

fn geometric_mean(values: impl IntoIterator<Item = f64>) -> f64 {
    let (sum, n) = values
        .into_iter()
        .fold((0.0, 0u32), |(sum, n), v| (sum + v.ln(), n + 1));
    (sum / f64::from(n)).exp()
}

/// The site's speed section is the sweep `benchmarks/REPORT.md` is rendered
/// from: the table, the four figures above it and the fixed-cost sentence below.
///
/// They were typed into `www/index.html`, and fell a sweep behind `REPORT.md`
/// with nothing to say so; then `www/tools/capture.py` learned to write them from
/// `benchmarks/results.json`. This is what makes running it after a sweep
/// something CI asks for: each figure is recomputed here from the same file,
/// the way `report.py` and `capture.py` compute it, and compared with what the
/// page says. Before the generator, two of the four figures were already stale
/// — `5×` faster than CPython where the sweep says 5.7, and `1.09×` its peak
/// resident set, a figure from the ADR-129 sweep, where this one says 1.01.
///
/// The rows are compared by name, so their order stays `capture.py`'s business.
#[test]
fn the_sites_benchmark_figures_are_the_sweeps() {
    let root = workspace_root();
    let page = std::fs::read_to_string(root.join("www/index.html")).expect("the site's page");
    let sweep: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("benchmarks/results.json")).expect("the sweep"),
    )
    .expect("the sweep is well-formed JSON");
    let benches = sweep["benchmarks"].as_object().expect("a benchmarks table");
    let best = |name: &str, lang: &str| {
        benches[name]["times"][lang]["min"]
            .as_f64()
            .unwrap_or_else(|| panic!("`{name}` has a best {lang} time"))
    };
    let stale = "`python3 www/tools/capture.py --stats-only` writes the sweep into the page";

    // The table: one row per benchmark, then the geometric means.
    let tag = "<tbody data-bench=\"rows\">";
    let body = page.find(tag).expect("the page marks its benchmark table") + tag.len();
    let body = &page[body..body + page[body..].find("</tbody>").expect("the table closes")];
    let mut rows: Vec<&str> = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let total = rows.pop().expect("a geometric-mean row");
    let mut shown: Vec<&str> = Vec::new();
    for row in &rows {
        let name = row
            .strip_prefix("<tr><td>")
            .and_then(|r| r.split('<').next())
            .unwrap_or_else(|| panic!("a table row starts with its name: {row}"));
        assert!(
            benches.contains_key(name),
            "the page shows `{name}`, which the sweep has not; {stale}"
        );
        let (rs, py, px) = (
            best(name, "rust"),
            best(name, "python"),
            best(name, "praxis"),
        );
        let expected = format!(
            "<tr><td>{name}</td><td>{}</td><td>{}</td><td class=\"px\">{}</td>\
             <td>{:.0}×</td><td>{:.1}×</td></tr>",
            fmt_time(rs),
            fmt_time(py),
            fmt_time(px),
            px / rs,
            px / py
        );
        assert_eq!(
            *row, expected,
            "the page's `{name}` row is not the sweep's; {stale}"
        );
        shown.push(name);
    }
    let mut names: Vec<&str> = benches.keys().map(String::as_str).collect();
    names.sort_unstable();
    shown.sort_unstable();
    assert_eq!(
        shown, names,
        "the page's table and the sweep name different benchmarks; {stale}"
    );

    let px_rs = geometric_mean(names.iter().map(|n| best(n, "praxis") / best(n, "rust")));
    let px_py = geometric_mean(names.iter().map(|n| best(n, "praxis") / best(n, "python")));
    assert_eq!(
        total,
        format!(
            "<tr class=\"total\"><td>geometric mean</td><td></td><td></td><td></td>\
             <td>{px_rs:.0}×</td><td>{px_py:.1}×</td></tr>"
        ),
        "the page's geometric means are not the sweep's; {stale}"
    );

    // The figures and the sentences.
    // `capture.py`'s `WORDS`: a small count is spelled, the way the prose is.
    let words = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    let spelled = |n: usize| {
        words
            .get(n)
            .map_or_else(|| n.to_string(), |w| (*w).to_string())
    };
    let reps = usize::try_from(sweep["meta"]["reps"].as_u64().expect("a repetition count"))
        .expect("a small repetition count");
    let python = sweep["meta"]["python"].as_str().expect("a Python version");
    let rss = geometric_mean(names.iter().map(|n| {
        let rss = &benches[*n]["peak_rss"];
        rss["praxis"].as_f64().expect("a Praxis peak")
            / rss["python"].as_f64().expect("a Python peak")
    }));
    let floor: Vec<f64> = names
        .iter()
        .map(|n| benches[*n]["floor"]["praxis"].as_f64().expect("a floor") / best(n, "praxis"))
        .collect();
    let faster = names
        .iter()
        .filter(|n| best(n, "praxis") < best(n, "python"))
        .count();
    let expected = [
        ("count", spelled(names.len())),
        ("reps", spelled(reps)),
        ("faster-than-python", format!("{:.1}×", 1.0 / px_py)),
        (
            "python",
            python.splitn(3, '.').take(2).collect::<Vec<_>>().join("."),
        ),
        ("faster-count", format!("{faster} / {}", names.len())),
        ("slower-than-rust", format!("{px_rs:.0}×")),
        ("rss-vs-python", format!("{rss:.2}×")),
        (
            "floor-min",
            format!(
                "{:.2}%",
                floor.iter().copied().fold(f64::INFINITY, f64::min) * 100.0
            ),
        ),
        (
            "floor-max",
            format!("{:.2}%", floor.iter().copied().fold(0.0, f64::max) * 100.0),
        ),
    ];
    for (name, value) in expected {
        let found = spans(&page, "data-bench", name);
        assert!(
            !found.is_empty(),
            "the page has no `data-bench=\"{name}\"` span"
        );
        for text in found {
            assert_eq!(
                text, value,
                "the page's `{name}` is not the sweep's; {stale}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The chapters against the files they quote.
//
// Every one of the forty documentation errors `f2ae255` fixed had survived
// `book-verify`, because `verify.sh` checks each example against its
// expectation file and nothing checked that the *chapter* still quoted them:
// four debugger transcripts predated a rendering change, three chapters
// described a diagnostic split ADR-133 had removed, and the tables lagged the
// catalog. These gates do what that pass did by hand.
//
// A ```praxis fence must be a program under `docs/book/examples/`, whole or a
// contiguous run of its lines. A ```text or ```console fence must be an
// expectation file the same way — `.out`, `.err`, `.fault`, `.fault-head`,
// `.trace` or `.in`, or a `.session` either as it is (what a reader piping the
// commands in sees) or with each command from its `.cmds` typed after the
// prompt it answered (what a reader at a terminal sees). A console fence's
// `$ ` lines are the commands, not the output, and each run of output between
// them is matched on its own.
//
// Two marks, as info-string attributes mdBook passes through as classes, say a
// fence is something else:
//
// - `excerpt`: lines of one file in their order with some left out — a
//   transcript cut to the lines a paragraph is about. Still checked: every line
//   it keeps must be there, in that order.
// - `fragment`: not a quote of any example — a syntax shape, a grammar
//   production, a partial program, or output the examples cannot produce (an
//   editor's hover, the full-screen debugger, `--help`, a session that edits its
//   file half-way through). Not checked.
//
// A mark is held to what it says, both ways: an `excerpt` that quotes a file
// whole, or a `fragment` that quotes or elides one, is told to change its mark —
// a mark that is not needed is a fence the gate has stopped checking for no
// reason.
// ---------------------------------------------------------------------------

/// What a fence holds, by its language.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Holds {
    /// ```praxis — compared against the programs.
    Program,
    /// ```text or ```console — compared against the expectation files.
    Output,
}

/// What a fence claims to be, by its mark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Claim {
    /// No mark: a file whole, or a contiguous run of its lines.
    Quote,
    /// `excerpt`: a file's lines in order, with some left out.
    Excerpt,
    /// `fragment`: not from any example.
    Fragment,
}

/// How well a fence's text was found in the files it is compared against.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Found {
    Nowhere,
    Elided,
    Quoted,
}

impl Claim {
    /// What a fence with this claim must be found as.
    fn requires(self) -> Found {
        match self {
            Claim::Quote => Found::Quoted,
            Claim::Excerpt => Found::Elided,
            Claim::Fragment => Found::Nowhere,
        }
    }
}

/// A checked fence's language and mark from its info string, `None` for a
/// language this gate does not read, or the complaint about a mark it does not
/// know — a misspelt mark must not silently be a fence nobody checks.
fn read_info(info: &str) -> Result<Option<(Holds, Claim)>, String> {
    let mut parts = info.split(',');
    let holds = match parts.next().unwrap_or_default() {
        "praxis" => Holds::Program,
        "text" | "console" => Holds::Output,
        _ => return Ok(None),
    };
    let claim = match (parts.next(), parts.next()) {
        (None, _) => Claim::Quote,
        (Some("excerpt"), None) => Claim::Excerpt,
        (Some("fragment"), None) => Claim::Fragment,
        _ => {
            return Err(format!(
                "```{info} carries a mark this gate does not know; the marks are \
                 `excerpt` and `fragment`, one at most"
            ));
        }
    };
    Ok(Some((holds, claim)))
}

/// One fenced block of a chapter.
struct Fence {
    /// The 1-based line of the opening fence.
    line: usize,
    info: String,
    /// The lines between the fences, with the fence's own indentation removed.
    body: Vec<String>,
}

/// Every fenced block in `markdown`, by CommonMark's rule for backtick fences: a
/// fence closes at a line of at least as many backticks and nothing else, so a
/// ````text block can hold a ```praxis line without it opening anything.
fn fences(markdown: &str) -> Vec<Fence> {
    let mut out = Vec::new();
    let mut lines = markdown.lines().enumerate();
    while let Some((index, line)) = lines.next() {
        let trimmed = line.trim_start();
        let ticks = trimmed.bytes().take_while(|&b| b == b'`').count();
        if ticks < 3 {
            continue;
        }
        let info = trimmed[ticks..].trim();
        if info.contains('`') {
            continue;
        }
        let indent = line.len() - trimmed.len();
        let mut body = Vec::new();
        for (_, inner) in lines.by_ref() {
            let t = inner.trim();
            if t.len() >= ticks && t.bytes().all(|b| b == b'`') {
                break;
            }
            let keep = inner.len() - inner.trim_start().len();
            body.push(inner[indent.min(keep)..].to_string());
        }
        out.push(Fence {
            line: index + 1,
            info: info.to_string(),
            body,
        });
    }
    out
}

/// `text` as lines with trailing whitespace trimmed and the blank lines at
/// either end dropped — what a fence and a file are compared as.
fn comparable<S: AsRef<str>>(lines: impl IntoIterator<Item = S>) -> Vec<String> {
    let mut out: Vec<String> = lines
        .into_iter()
        .map(|l| l.as_ref().trim_end().to_string())
        .collect();
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    let lead = out.iter().take_while(|l| l.is_empty()).count();
    out.drain(..lead);
    out
}

/// Whether `needle` is a contiguous run of `hay`'s lines.
fn quotes(hay: &[String], needle: &[String]) -> bool {
    needle.is_empty() || hay.windows(needle.len()).any(|w| w == needle)
}

/// Whether `needle`'s lines are `hay`'s in order with some left out, a line of
/// `…` or `...` saying where.
fn elides(hay: &[String], needle: &[String]) -> bool {
    let mut rest = hay.iter();
    needle
        .iter()
        .filter(|l| !matches!(l.trim(), "…" | "..."))
        .all(|line| rest.any(|h| h == line))
}

/// The prompts a debugger session prints before reading a command.
const PROMPTS: [&str; 2] = ["Praxis crash> ", "Praxis stop> "];

/// A `.session` as a reader at a terminal sees it: each command from `.cmds`
/// typed after the prompt that read it. The recording does not echo them,
/// because `verify.sh` pipes the commands in.
fn annotate(session: &str, cmds: &str) -> String {
    let mut cmds = cmds.lines();
    let mut out = String::new();
    let mut rest = session;
    while let Some((at, prompt)) = PROMPTS
        .iter()
        .filter_map(|p| rest.find(p).map(|at| (at, *p)))
        .min()
    {
        out.push_str(&rest[..at + prompt.len()]);
        if let Some(cmd) = cmds.next() {
            out.push_str(cmd);
            out.push('\n');
        }
        rest = &rest[at + prompt.len()..];
    }
    out.push_str(rest);
    out
}

/// The files a fence may quote, by what they hold.
struct Corpus {
    programs: Vec<(String, Vec<String>)>,
    outputs: Vec<(String, Vec<String>)>,
}

impl Corpus {
    fn read(examples: &Path) -> Corpus {
        let mut corpus = Corpus {
            programs: Vec::new(),
            outputs: Vec::new(),
        };
        let mut stack = vec![examples.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).expect("the examples are readable") {
                let path = entry.expect("a directory entry").path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = path
                    .strip_prefix(examples)
                    .expect("under the examples")
                    .display()
                    .to_string();
                let read = || std::fs::read_to_string(&path).expect("an example file is text");
                match path.extension().and_then(|e| e.to_str()) {
                    Some("px") => corpus.programs.push((name, comparable(read().lines()))),
                    Some("out" | "err" | "fault" | "fault-head" | "trace" | "in") => {
                        corpus.outputs.push((name, comparable(read().lines())));
                    }
                    Some("session") => {
                        let session = read();
                        let cmds = std::fs::read_to_string(path.with_extension("cmds"))
                            .expect("a session has the commands that drive it");
                        let typed = annotate(&session, &cmds);
                        corpus
                            .outputs
                            .push((format!("{name} with its .cmds"), comparable(typed.lines())));
                        corpus.outputs.push((name, comparable(session.lines())));
                    }
                    _ => {}
                }
            }
        }
        corpus
    }

    /// How well `segment` was found, and where.
    fn find(&self, holds: Holds, segment: &[String]) -> (Found, Option<&str>) {
        let pool = match holds {
            Holds::Program => &self.programs,
            Holds::Output => &self.outputs,
        };
        let mut best = (Found::Nowhere, None);
        for (name, lines) in pool {
            let found = if quotes(lines, segment) {
                Found::Quoted
            } else if elides(lines, segment) {
                Found::Elided
            } else {
                continue;
            };
            if found > best.0 {
                best = (found, Some(name.as_str()));
            }
        }
        best
    }
}

/// A fence's text as the runs that are compared: the whole of a program, and
/// for output each run between `$ ` command lines (a command continued with a
/// trailing `\` takes its next line with it). Runs that are empty are dropped.
fn segments(holds: Holds, body: &[String]) -> Vec<Vec<String>> {
    if holds == Holds::Program {
        // mdBook's hidelines for `praxis` (book.toml): a `~` line is part of the
        // program and hidden from the page.
        let lines = body.iter().map(|l| l.strip_prefix('~').unwrap_or(l));
        return vec![comparable(lines)];
    }
    let mut runs = vec![Vec::new()];
    let mut continued = false;
    for line in body {
        if continued || line.starts_with("$ ") || line == "$" {
            continued = line.trim_end().ends_with('\\');
            runs.push(Vec::new());
            continue;
        }
        runs.last_mut()
            .expect("one run at least")
            .push(line.as_str());
    }
    runs.into_iter()
        .map(comparable)
        .filter(|run| !run.is_empty())
        .collect()
}

/// Every chapter of the book, by path.
fn chapters() -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![workspace_root().join("docs/book/src")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("the book's source is readable") {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// What is wrong with one fence, if anything.
fn judge(corpus: &Corpus, chapter: &Path, fence: &Fence) -> Option<String> {
    let (holds, claim) = match read_info(&fence.info) {
        Ok(Some(checked)) => checked,
        Ok(None) => return None,
        Err(complaint) => return Some(complaint),
    };

    // `{{#include file}}` is mdBook quoting the file itself, which is the
    // strongest quote there is — provided the file is there.
    if let [only] = comparable(&fence.body).as_slice()
        && let Some(target) = only
            .strip_prefix("{{#include ")
            .and_then(|r| r.strip_suffix("}}"))
    {
        let file = target.split(':').next().unwrap_or(target);
        let path = chapter
            .parent()
            .expect("a chapter has a directory")
            .join(file);
        return match (path.is_file(), claim) {
            (false, _) => Some(format!("includes `{file}`, which is not there")),
            (true, Claim::Quote) => None,
            (true, _) => Some("includes its file whole; drop the mark".to_string()),
        };
    }

    // A console fence of commands alone shows no output, so it has nothing to
    // compare and nothing to drift: it is a quote of nothing, vacuously.
    let runs = segments(holds, &fence.body);
    let (found, from) = runs
        .iter()
        .map(|run| corpus.find(holds, run))
        .min_by_key(|(found, _)| *found)
        .unwrap_or((Found::Quoted, None));
    if found == claim.requires() {
        return None;
    }
    let from = from.unwrap_or("nothing");
    Some(match (claim, found) {
        (Claim::Quote, Found::Elided) => format!(
            "leaves lines of `{from}` out; quote it whole, or mark the fence `{},excerpt`",
            fence.info
        ),
        (Claim::Quote, _) => format!(
            "matches no example or expectation file — re-quote the file it came from, \
             or mark it `{},fragment` if it is not from one",
            fence.info
        ),
        (Claim::Excerpt, Found::Quoted) => {
            format!("quotes `{from}` whole, so it is not an excerpt; drop the mark")
        }
        (Claim::Excerpt, _) => {
            "is marked `excerpt` and elides no file: some line it keeps is not in the file, \
             or not in that order"
                .to_string()
        }
        (Claim::Fragment, Found::Quoted) => {
            format!("quotes `{from}`, so it is not a fragment; drop the mark")
        }
        (Claim::Fragment, _) => {
            format!("is `{from}` with lines left out; mark it `excerpt`, which is checked")
        }
    })
}

/// **Every code and output fence in the book is a file under
/// `docs/book/examples/`**, whole or in part, unless it is marked as something
/// else — and a mark is only where it is needed.
#[test]
fn every_fence_in_the_book_quotes_an_example() {
    let corpus = Corpus::read(&workspace_root().join("docs/book/examples"));
    let root = workspace_root();
    let mut failures = Vec::new();
    let mut checked = 0usize;
    for chapter in chapters() {
        let text = std::fs::read_to_string(&chapter).expect("a chapter is text");
        for fence in fences(&text) {
            if matches!(read_info(&fence.info), Ok(None)) {
                continue;
            }
            checked += 1;
            if let Some(complaint) = judge(&corpus, &chapter, &fence) {
                failures.push(format!(
                    "{}:{}: ```{} {complaint}",
                    chapter.strip_prefix(&root).unwrap_or(&chapter).display(),
                    fence.line,
                    fence.info
                ));
            }
        }
    }
    assert!(
        checked > 900,
        "only {checked} fences were read, so the reader is not finding them"
    );
    assert!(
        failures.is_empty(),
        "{} fence(s) in the book do not say what the examples say:\n\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The fence reader and the two comparisons, on fences built here.
#[test]
fn the_fence_reader_and_its_comparisons_do_what_they_say() {
    let md = "a\n\n````text\n```praxis\nnot a fence\n```\n````\n\n  ```console\n  $ praxis run a.px\n  1\n  ```\n";
    let found = fences(md);
    assert_eq!(
        found.len(),
        2,
        "a ```praxis inside a ````text block opens nothing"
    );
    assert_eq!(found[0].info, "text");
    assert_eq!(found[0].body, ["```praxis", "not a fence", "```"]);
    assert_eq!(found[1].line, 9);
    assert_eq!(
        found[1].body,
        ["$ praxis run a.px", "1"],
        "a list item's indent is removed"
    );

    let lines = |s: &str| comparable(s.lines());
    let hay = lines("a\nb\nc\nd");
    assert!(quotes(&hay, &lines("b\nc")));
    assert!(!quotes(&hay, &lines("b\nd")), "a gap is not a quote");
    assert!(elides(&hay, &lines("b\nd")));
    assert!(
        elides(&hay, &lines("a\n…\nd")),
        "an ellipsis line marks the gap"
    );
    assert!(
        !elides(&hay, &lines("d\nb")),
        "an excerpt keeps the file's order"
    );
    assert!(
        quotes(&hay, &lines("\n  \nb  \n\n")),
        "blank ends and trailing spaces do not count"
    );

    assert_eq!(
        read_info("praxis"),
        Ok(Some((Holds::Program, Claim::Quote)))
    );
    assert_eq!(
        read_info("console,excerpt"),
        Ok(Some((Holds::Output, Claim::Excerpt)))
    );
    assert_eq!(
        read_info("text,fragment"),
        Ok(Some((Holds::Output, Claim::Fragment)))
    );
    assert_eq!(read_info("rust"), Ok(None));
    assert!(
        read_info("praxis,fragmnet").is_err(),
        "a misspelt mark is refused"
    );
    assert!(
        read_info("text,excerpt,fragment").is_err(),
        "one mark at most"
    );

    let runs = segments(
        Holds::Output,
        &["$ a \\", "  --flag", "1", "$ b", "2", "3"].map(String::from),
    );
    assert_eq!(
        runs,
        [vec!["1"], vec!["2", "3"]],
        "a continued command is a command"
    );

    assert_eq!(
        annotate(
            "Banner\nPraxis crash> 7\nPraxis stop> Praxis crash> ",
            "p x\ncontinue\nquit\n"
        ),
        "Banner\nPraxis crash> p x\n7\nPraxis stop> continue\nPraxis crash> quit\n"
    );
}

// ---------------------------------------------------------------------------
// Links and anchors.
// ---------------------------------------------------------------------------

/// `markdown` with every fenced block blanked and every code span removed, line
/// for line, so a link is only looked for where mdBook would render one.
fn prose_lines(markdown: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open: Option<usize> = None;
    for line in markdown.lines() {
        let trimmed = line.trim();
        let ticks = trimmed.bytes().take_while(|&b| b == b'`').count();
        match open {
            Some(n) if ticks >= n && trimmed.bytes().all(|b| b == b'`') => open = None,
            Some(_) => {}
            None if ticks >= 3 => open = Some(ticks),
            None => {
                let mut kept = String::new();
                let mut in_code = false;
                for c in line.chars() {
                    if c == '`' {
                        in_code = !in_code;
                    } else if !in_code {
                        kept.push(c);
                    }
                }
                out.push(kept);
                continue;
            }
        }
        out.push(String::new());
    }
    out
}

/// The id mdBook gives a heading: its rendered text with markup removed,
/// alphanumerics, `_` and `-` kept (ASCII ones lowercased), whitespace turned
/// into `-`, and everything else dropped (`mdbook::utils::normalize_id`).
fn heading_id(heading: &str) -> String {
    let mut text = String::new();
    let mut chars = heading.trim().chars().peekable();
    // A link in a heading renders as its text.
    while let Some(c) = chars.next() {
        if c == ']' && chars.peek() == Some(&'(') {
            for d in chars.by_ref() {
                if d == ')' {
                    break;
                }
            }
            continue;
        }
        text.push(c);
    }
    text.chars()
        .filter_map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                Some(c.to_ascii_lowercase())
            } else if c.is_whitespace() {
                Some('-')
            } else {
                None
            }
        })
        .collect()
}

/// Every heading id a chapter has, with mdBook's `-1`, `-2` for repeats.
fn heading_ids(markdown: &str) -> std::collections::HashSet<String> {
    let mut count = std::collections::HashMap::<String, usize>::new();
    let mut ids = std::collections::HashSet::new();
    let mut open: Option<usize> = None;
    for line in markdown.lines() {
        let trimmed = line.trim();
        let ticks = trimmed.bytes().take_while(|&b| b == b'`').count();
        match open {
            Some(n) if ticks >= n && trimmed.bytes().all(|b| b == b'`') => open = None,
            Some(_) => {}
            None if ticks >= 3 => open = Some(ticks),
            None => {
                let hashes = line.bytes().take_while(|&b| b == b'#').count();
                if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
                    let id = heading_id(line[hashes..].trim().trim_end_matches('#'));
                    let n = count.entry(id.clone()).or_default();
                    ids.insert(if *n == 0 { id } else { format!("{id}-{n}") });
                    *n += 1;
                }
            }
        }
    }
    ids
}

/// Every link target on one prose line: inline `[text](target)` and reference
/// definitions `[label]: target`.
fn link_targets(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    if line.starts_with('[')
        && let Some(close) = line.find("]: ")
    {
        out.push(line[close + 3..].trim().to_string());
    }
    let mut rest = line;
    while let Some(at) = rest.find("](") {
        let after = &rest[at + 2..];
        let end = after.find(')').unwrap_or(after.len());
        let target = after[..end].split_whitespace().next().unwrap_or_default();
        out.push(target.to_string());
        rest = &after[end..];
    }
    out
}

/// **Every relative link in the book reaches a file, and every `#anchor` a
/// heading in it.** mdBook renders a broken one as a link to nowhere and says
/// nothing; `f2ae255` fixed the one the book had.
#[test]
fn every_link_in_the_book_reaches_its_target() {
    let root = workspace_root();
    let chapters = chapters();
    let ids: std::collections::HashMap<_, _> = chapters
        .iter()
        .map(|c| {
            let text = std::fs::read_to_string(c).expect("a chapter is text");
            (c.clone(), heading_ids(&text))
        })
        .collect();
    let mut failures = Vec::new();
    let (mut links, mut anchors) = (0usize, 0usize);
    for chapter in &chapters {
        let text = std::fs::read_to_string(chapter).expect("a chapter is text");
        for (index, line) in prose_lines(&text).iter().enumerate() {
            for target in link_targets(line) {
                if target.is_empty() || target.contains("://") || target.starts_with("mailto:") {
                    continue;
                }
                links += 1;
                let (path, anchor) = target.split_once('#').unwrap_or((&target, ""));
                let file = if path.is_empty() {
                    chapter.clone()
                } else {
                    chapter
                        .parent()
                        .expect("a chapter has a directory")
                        .join(path)
                };
                let here = format!(
                    "{}:{}",
                    chapter.strip_prefix(&root).unwrap_or(chapter).display(),
                    index + 1
                );
                let Ok(file) = file.canonicalize() else {
                    failures.push(format!("{here}: `{target}` names no file"));
                    continue;
                };
                if anchor.is_empty() {
                    continue;
                }
                anchors += 1;
                match ids
                    .iter()
                    .find(|(c, _)| c.canonicalize().ok().as_ref() == Some(&file))
                {
                    Some((_, ids)) if ids.contains(anchor) => {}
                    Some(_) => failures.push(format!("{here}: `{target}` names no heading there")),
                    None => failures.push(format!(
                        "{here}: `{target}` anchors into a file that is not a chapter"
                    )),
                }
            }
        }
    }
    assert!(
        links > 300 && anchors > 50,
        "only {links} links and {anchors} anchors were read, so the reader is not finding them"
    );
    assert!(
        failures.is_empty(),
        "{} link(s) in the book lead nowhere:\n\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The link reader and mdBook's heading ids, on text built here.
#[test]
fn the_link_reader_and_heading_ids_are_mdbooks() {
    assert_eq!(
        heading_id("The two line-leading brackets"),
        "the-two-line-leading-brackets"
    );
    assert_eq!(heading_id("`Grid[T]`"), "gridt");
    assert_eq!(
        heading_id("`take_while`, and `x <= y`"),
        "take_while-and-x--y"
    );
    assert_eq!(heading_id("What `p` can't do"), "what-p-cant-do");
    assert_eq!(heading_id("See [faults](faults.md)"), "see-faults");

    let ids = heading_ids("# A\n## B\n```text\n# not a heading\n```\n## B\n#nospace\n");
    let mut ids: Vec<_> = ids.into_iter().collect();
    ids.sort();
    assert_eq!(ids, ["a", "b", "b-1"]);

    let prose = prose_lines("[a](x.md) `[b](y.md)`\n```text\n[c](z.md)\n```\n[d]: w.md#h\n");
    let targets: Vec<_> = prose.iter().flat_map(|l| link_targets(l)).collect();
    assert_eq!(targets, ["x.md", "w.md#h"], "a link in code is not a link");
    assert_eq!(
        link_targets(r#"[t](a.md "title") and [u](#here)"#),
        ["a.md", "#here"]
    );
}

// ---------------------------------------------------------------------------
// The tables against the registries they list.
// ---------------------------------------------------------------------------

/// The cells of one Markdown table row, trimmed, with `\|` read as a `|` that
/// does not end a cell. `None` for a line that is not a table row.
fn table_cells(line: &str) -> Option<Vec<String>> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    let mut cells = vec![String::new()];
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cells.last_mut().expect("a cell").push('|');
                chars.next();
            }
            '|' => cells.push(String::new()),
            _ => cells.last_mut().expect("a cell").push(c),
        }
    }
    Some(cells.into_iter().map(|c| c.trim().to_string()).collect())
}

/// A cell that is one code span, unwrapped.
fn code_cell(cell: &str) -> Option<&str> {
    cell.strip_prefix('`')?.strip_suffix('`')
}

/// `n` as prose writes a place in a sequence: `158th`, `171st`, `182nd`,
/// `113th`.
fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// The teens are the case a last-digit rule gets wrong, and the catalog's own
/// count crosses `171`, `172` and `173` on its way up.
#[test]
fn an_ordinal_is_written_the_way_prose_writes_it() {
    for (n, want) in [
        (1, "1st"),
        (2, "2nd"),
        (3, "3rd"),
        (4, "4th"),
        (11, "11th"),
        (12, "12th"),
        (13, "13th"),
        (111, "111th"),
        (158, "158th"),
        (171, "171st"),
        (172, "172nd"),
        (173, "173rd"),
        (182, "182nd"),
    ] {
        assert_eq!(ordinal(n), want);
    }
}

/// `n` in words, as prose spells a count: `thirty-nine`.
fn english(n: usize) -> String {
    const ONES: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] = [
        "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    match n {
        0..20 => ONES[n].to_string(),
        20..100 if n.is_multiple_of(10) => TENS[n / 10].to_string(),
        20..100 => format!("{}-{}", TENS[n / 10], ONES[n % 10]),
        _ => n.to_string(),
    }
}

/// `text` with every run of whitespace one space, so a sentence the chapter
/// wraps across lines can be searched for whole.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// **The method catalog chapter is `builtin_catalog()`**: every row once,
/// under its receiver, with the catalog's own signature, result, purity,
/// allocation, fault flag and doc line — and the counts its prose states.
///
/// The pass before this gate compared them by hand and found the catalog two
/// rows ahead of the chapter (`chunks` and `windows`). Each column is read off
/// the catalog the way the chapter says it is: **Mutates** is the row's purity;
/// **Allocates** and **Faults** are the manifest row of the wrapper it lowers
/// to. A pipeline row the compiler fuses has no wrapper, and the chapter says
/// its **Faults** column is what the fused code does, so that one cell is the
/// chapter's own to state. **Requires** and **What it does** are prose and are
/// not compared: the second is edited from the row's `doc`, which carries the
/// ADR and section references a reader of the chapter does not need.
#[test]
fn the_method_catalog_chapter_is_the_catalog() {
    use praxis_stdlib::catalog::{INDEX_READ, INDEX_STORE, INDEX_STORE_MAX, INDEX_STORE_MIN};
    use praxis_stdlib::{MethodLowering, Purity};

    let catalog = praxis_stdlib::builtin_catalog();
    let entries = catalog.entries();
    let path = workspace_root().join("docs/book/src/language/method-catalog.md");
    let chapter = std::fs::read_to_string(&path).expect("the catalog chapter");

    let yes_no = |b: bool| if b { "yes" } else { "no" };
    let mut seen = vec![0usize; entries.len()];
    let mut failures = Vec::new();
    // The receiver the next `| Method |` table lists, from its heading, and
    // whether it is under `## The pipeline`, whose rows are generic.
    let mut receiver: Option<String> = None;
    let mut pipeline = false;
    let mut header: Option<Vec<String>> = None;

    for (index, line) in prose_lines(&chapter)
        .iter()
        .zip(chapter.lines())
        .enumerate()
    {
        let (prose, raw) = line;
        let here = format!("method-catalog.md:{}", index + 1);
        if let Some(title) = raw.strip_prefix("## ").or_else(|| raw.strip_prefix("### ")) {
            if raw.starts_with("## ") {
                pipeline = title == "The pipeline";
            }
            receiver = code_cell(title.trim()).map(str::to_string);
            header = None;
            continue;
        }
        // `prose` is blank inside a fence, so a table is only read where it is
        // one; the cells are read from the raw line, code spans and all.
        let Some(cells) = prose
            .trim()
            .starts_with('|')
            .then(|| table_cells(raw))
            .flatten()
        else {
            header = None;
            continue;
        };
        if cells.iter().all(|c| c.chars().all(|ch| ch == '-')) {
            continue;
        }
        let Some(columns) = &header else {
            header = Some(cells);
            continue;
        };
        if !matches!(
            columns.first().map(String::as_str),
            Some("Method" | "Receiver")
        ) {
            continue;
        }
        let cell = |name: &str| {
            columns
                .iter()
                .position(|c| c == name)
                .and_then(|i| cells.get(i))
        };

        // Which row this is: its receiver, name and parameters.
        let (want_receiver, name, shown) = if let Some(spelling) = cell("Spelling") {
            let rec = cell("Receiver")
                .and_then(|c| code_cell(c))
                .unwrap_or_default();
            let spelling = code_cell(spelling).unwrap_or_default();
            let (open, close) = (spelling.find('['), spelling.find(']'));
            let (Some(open), Some(close)) = (open, close) else {
                failures.push(format!("{here}: `{spelling}` is not a subscript"));
                continue;
            };
            let indices = spelling[open..close].matches(',').count() + 1;
            let (name, arity) = match spelling[close + 1..].split_whitespace().next() {
                None => (INDEX_READ, indices),
                Some("=") => (INDEX_STORE, indices + 1),
                Some("min=") => (INDEX_STORE_MIN, indices + 1),
                Some("max=") => (INDEX_STORE_MAX, indices + 1),
                Some(other) => {
                    failures.push(format!("{here}: `{other}` is not a subscript's operator"));
                    continue;
                }
            };
            (Some(rec.to_string()), name, Err(arity))
        } else {
            let method = cell("Method")
                .and_then(|c| code_cell(c))
                .unwrap_or_default();
            let name = method.split('(').next().unwrap_or_default();
            let rec = if pipeline { None } else { receiver.clone() };
            (rec, name, Ok(method.to_string()))
        };
        let found = entries.iter().position(|e| {
            let rec = e.receiver.to_string();
            let receiver_fits = match &want_receiver {
                Some(want) => &rec == want,
                None => rec.starts_with("Iterable["),
            };
            let params: Vec<String> = e.params.iter().map(ToString::to_string).collect();
            receiver_fits
                && e.name == name
                && match &shown {
                    Ok(method) => *method == format!("{}({})", e.name, params.join(", ")),
                    Err(arity) => e.arity() == *arity,
                }
        });
        let Some(found) = found else {
            failures.push(format!(
                "{here}: `{}` on `{}` is no catalog row",
                shown.as_ref().map_or(name, String::as_str),
                want_receiver.as_deref().unwrap_or("the pipeline")
            ));
            continue;
        };
        seen[found] += 1;
        let entry = &entries[found];
        let mut check = |column: &str, want: String| {
            if let Some(have) = cell(column) {
                let have = code_cell(have).unwrap_or(have);
                if have != want {
                    failures.push(format!(
                        "{here}: `{}.{}`'s {column} says `{have}`, and the catalog says `{want}`",
                        entry.receiver, entry.name
                    ));
                }
            }
        };
        check("Result", entry.result.to_string());
        check(
            "Mutates",
            yes_no(entry.purity == Purity::Impure).to_string(),
        );
        check("Allocates", yes_no(entry.allocates()).to_string());
        if !matches!(entry.lowering, MethodLowering::Intrinsic(_)) {
            check("Faults", yes_no(entry.can_fault()).to_string());
        }
    }

    for (entry, count) in entries.iter().zip(&seen) {
        match count {
            1 => {}
            0 => failures.push(format!(
                "`{}.{}/{}` is in the catalog and in no table of the chapter",
                entry.receiver,
                entry.name,
                entry.arity()
            )),
            n => failures.push(format!(
                "`{}.{}/{}` is listed {n} times",
                entry.receiver,
                entry.name,
                entry.arity()
            )),
        }
    }

    // The counts the prose states.
    let prose = one_line(&chapter);
    let generic: Vec<_> = entries
        .iter()
        .filter(|e| e.receiver.to_string().starts_with("Iterable["))
        .collect();
    let mut names: Vec<_> = generic.iter().map(|e| e.name).collect();
    names.sort_unstable();
    names.dedup();
    let fused = generic
        .iter()
        .filter(|e| matches!(e.lowering, MethodLowering::Intrinsic(_)))
        .count();
    let capital = |s: String| {
        let mut c = s.chars();
        c.next()
            .map(|f| f.to_uppercase().chain(c).collect::<String>())
            .unwrap_or_default()
    };
    for sentence in [
        format!("There are {} of them", entries.len()),
        format!("no way to add a {}", ordinal(entries.len() + 1)),
        format!(
            "{} rows — {} names",
            capital(english(generic.len())),
            english(names.len())
        ),
        format!(
            "{} of the {} pipeline rows have no wrapper",
            capital(english(fused)),
            english(generic.len())
        ),
    ] {
        if !prose.contains(&sentence) {
            failures.push(format!("the chapter does not say \"{sentence}\""));
        }
    }

    assert!(
        failures.is_empty(),
        "the method catalog chapter is not `builtin_catalog()` ({} rows):\n\n{}",
        entries.len(),
        failures.join("\n")
    );
}

/// **The diagnostic index is the `DiagCode` registry**: one row per code, in
/// the section for its category, and none for a code that is not registered —
/// and every message an example in the book prints fits one of the forms its
/// row lists.
///
/// A message is built where it is raised, not stored with the code, so the
/// forms in the index are checked against the messages the compiler actually
/// prints: every `error[CODE]: …` line of every `.err` the book holds. In a form,
/// `{…}` and `…` stand for any text. A row whose list of forms trails off with a
/// bare `…` says it is not the whole list, and any message fits it.
#[test]
fn the_diagnostic_index_is_the_registry() {
    use praxis_source::DiagCode;

    let path = workspace_root().join("docs/book/src/tooling/diagnostics.md");
    let chapter = std::fs::read_to_string(&path).expect("the diagnostic index");
    let mut failures = Vec::new();

    // code -> (forms, open-ended)
    let mut rows: std::collections::BTreeMap<String, (Vec<String>, bool)> = Default::default();
    let mut section_prefix: Option<char> = None;
    for (index, (prose, raw)) in prose_lines(&chapter)
        .iter()
        .zip(chapter.lines())
        .enumerate()
    {
        if let Some(title) = raw.strip_prefix("## ") {
            // `## Lex — `T0xx``: the category letter the section's rows carry.
            section_prefix = title
                .split('`')
                .nth(1)
                .filter(|code| code.ends_with("xx") || code.ends_with('x'))
                .and_then(|code| code.chars().next());
            continue;
        }
        let Some(cells) = prose
            .trim()
            .starts_with('|')
            .then(|| table_cells(raw))
            .flatten()
        else {
            continue;
        };
        let Some(code) = cells.first().and_then(|c| code_cell(c)) else {
            continue;
        };
        let is_code = code.len() == 4
            && code.starts_with(|c: char| c.is_ascii_uppercase())
            && code[1..].bytes().all(|b| b.is_ascii_digit());
        if !is_code {
            continue;
        }
        let here = format!("diagnostics.md:{}", index + 1);
        if section_prefix != code.chars().next() {
            failures.push(format!(
                "{here}: `{code}` is listed outside its category's section"
            ));
        }
        let message = cells.get(1).cloned().unwrap_or_default();
        let (forms, rest) = code_spans(&message);
        let open = rest.trim_end().ends_with('…');
        if rows.insert(code.to_string(), (forms, open)).is_some() {
            failures.push(format!("{here}: `{code}` has a second row"));
        }
    }

    let registered: std::collections::BTreeSet<String> =
        DiagCode::ALL.iter().map(|c| c.code().to_string()).collect();
    for code in &registered {
        if !rows.contains_key(code) {
            failures.push(format!("`{code}` is registered and has no row"));
        }
    }
    for code in rows.keys() {
        if !registered.contains(code) {
            failures.push(format!("`{code}` has a row and is not registered"));
        }
    }

    // Every message the book's examples print, against its row's forms.
    let examples = workspace_root().join("docs/book/examples");
    let mut stack = vec![examples.clone()];
    let mut messages = 0usize;
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("the examples are readable") {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("err") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("an expectation is text");
            for line in text.lines() {
                let Some((code, message)) = line
                    .strip_prefix("error[")
                    .and_then(|rest| rest.split_once("]: "))
                else {
                    continue;
                };
                messages += 1;
                let Some((forms, open)) = rows.get(code) else {
                    continue;
                };
                if !open && !forms.iter().any(|form| fits(form, message)) {
                    failures.push(format!(
                        "{} prints `{code}: {message}`, which fits none of the index's forms for \
                         `{code}`",
                        path.strip_prefix(&examples).unwrap_or(&path).display()
                    ));
                }
            }
        }
    }

    assert!(
        messages > 100,
        "only {messages} messages were read from the examples, so the reader is not finding them"
    );
    assert!(
        failures.is_empty(),
        "the diagnostic index is not the registry:\n\n{}",
        failures.join("\n")
    );
}

/// The code spans in a Markdown cell, unwrapped — a double-backtick span's
/// padding spaces removed — and what is left outside them.
fn code_spans(cell: &str) -> (Vec<String>, String) {
    let mut spans = Vec::new();
    let mut outside = String::new();
    let mut rest = cell;
    while let Some(start) = rest.find('`') {
        outside.push_str(&rest[..start]);
        let ticks = rest[start..].bytes().take_while(|&b| b == b'`').count();
        let fence = &rest[start..start + ticks];
        let body = &rest[start + ticks..];
        let Some(end) = body.find(fence) else {
            outside.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let span = &body[..end];
        spans.push(if ticks > 1 { span.trim() } else { span }.to_string());
        rest = &body[end + ticks..];
    }
    outside.push_str(rest);
    (spans, outside)
}

/// Whether `message` fits `form`, where a `{…}` placeholder and a bare `…` each
/// stand for any text.
fn fits(form: &str, message: &str) -> bool {
    let mut pieces = Vec::new();
    let mut literal = String::new();
    let mut chars = form.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                pieces.push(std::mem::take(&mut literal));
                for d in chars.by_ref() {
                    if d == '}' {
                        break;
                    }
                }
            }
            '…' => pieces.push(std::mem::take(&mut literal)),
            _ => literal.push(c),
        }
    }
    pieces.push(literal);
    let (first, rest) = pieces.split_first().expect("one piece at least");
    let Some(mut tail) = message.strip_prefix(first.as_str()) else {
        return false;
    };
    let Some((last, middle)) = rest.split_last() else {
        return tail.is_empty();
    };
    for piece in middle {
        match tail.find(piece.as_str()) {
            Some(at) => tail = &tail[at + piece.len()..],
            None => return false,
        }
    }
    tail.ends_with(last.as_str())
}

/// The table and form readers, on rows built here.
#[test]
fn the_table_and_form_readers_do_what_they_say() {
    assert_eq!(
        table_cells(r"| `a` | x \| y | z |"),
        Some(vec![
            "`a`".to_string(),
            "x | y".to_string(),
            "z".to_string()
        ])
    );
    assert_eq!(table_cells("not a row"), None);
    let (spans, rest) = code_spans("`a`, `` `{b}` c ``, …");
    assert_eq!(spans, ["a", "`{b}` c"]);
    assert_eq!(rest.trim(), ", , …");
    assert!(fits("`{name}` is not defined", "`h` is not defined"));
    assert!(fits("expected {a}, found {b}", "expected Int, found Text"));
    assert!(!fits("expected {a}, found {b}", "expected Int"));
    assert!(fits(
        "`{ctor}` does not take {what}",
        "`grid` does not take two flags"
    ));
    assert!(fits("no `…` here", "no `x` here"));
    assert!(
        !fits("exact", "exact and more"),
        "a form without a trailing placeholder is anchored"
    );
    assert_eq!(english(39), "thirty-nine");
    assert_eq!(english(31), "thirty-one");
    assert_eq!(english(40), "forty");
    assert_eq!(english(7), "seven");
}
