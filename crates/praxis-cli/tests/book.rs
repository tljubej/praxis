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
