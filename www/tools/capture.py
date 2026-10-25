#!/usr/bin/env python3
"""Re-record every terminal on the website from the binary in this tree.

    python3 www/tools/capture.py [--praxis target/release/praxis] [--stats-only]

Everything the page shows as terminal output is produced here and inlined into
`www/index.html`, so the site cannot drift from what the compiler prints. The
debugger recording is three stages:

  1. `record.py` drives the debugger on a **sized pty** and logs its raw output
     with timestamps. A pipe would take the line-oriented prompt instead of the
     full-screen TUI, and `script(1)` reports a 0x0 window, so the pty and its
     `TIOCSWINSZ` are the point rather than an implementation detail.
  2. `vt.py` replays that stream through a small VT emulator and emits one
     row-diff per redraw.
  3. `pack.py` interns the SGR attributes and writes the blob the page reads.

The `.px` files under `demos/` are the programs shown on the page. Two of them
are copies of book examples (`tiles.px`, `maze.px`) and the rest are written for
the site; all of them are run, not transcribed.

`--stats-only` re-runs the snippets and re-counts the book and the benchmark
sweep, and records nothing. The recording changes on every run even when
nothing else did, so a change that only moves a count should not carry one.
"""
import argparse
import json
import os
import pathlib
import re
import statistics
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
DEMOS = HERE / "demos"
PAGE = HERE.parent / "index.html"
BENCH = ROOT / "benchmarks"

# `report.py` renders `REPORT.md` from the same sweep, and its order and time
# format are the page's, so the table here and the table there cannot disagree.
sys.path.insert(0, str(BENCH))
import report  # noqa: E402

OPEN = '<script id="demo-data" type="application/json">'
CLOSE = "</script>"

# The plain (non-interactive) terminals on the page, in the order they appear.
CAPTURES = {
    "segments": ["run", "segments.px", "--input", "segments.in"],
    "typo": ["check", "typo.px"],
    "points": ["run", "points.px", "--input", "points.in", "--debug", "never"],
    "tiles": ["check", "tiles.px"],
    "maze": ["run", "maze.px", "--input", "maze.in"],
}

# The debugger recording. 104x32 is wide enough that the source pane shows a
# real line and narrow enough to fit the page's column at a legible size. It is
# too narrow for the locals pane's `@ "expr"` provenance column, which wants
# ~132 — so the take presses `l` to put the same values, provenance and all, in
# the wider output pane.
TUI_COLS, TUI_ROWS = 104, 32

# `climb.px` carries a `:bp` and then faults, so one run draws both screens the
# debugger has: the breakpoint stop and the crash. `--debug always` is what asks
# for them; the pty is what makes them the full-screen ones.
TUI_CMD = ["run", "climb.px", "--input", "climb.in", "--debug", "always"]

# The widest line a snippet may have. It is what fits a feature card at the
# page's smallest two-column width without wrapping.
SNIPPET_COLS = 50


def run_px(praxis, path):
    """Run one demo program against its `.in`, if it has one."""
    argv = [praxis, "run", path.name, "--debug", "never"]
    if path.with_suffix(".in").exists():
        argv += ["--input", path.with_suffix(".in").name]
    p = subprocess.run(argv, cwd=path.parent, capture_output=True, text=True)
    return p.returncode, p.stdout + p.stderr


def check_snippets(praxis, html):
    """Run every program the page quotes and paste the source back into it.

    The page shows these in full rather than as excerpts, and the text it shows
    is written here from the file that just ran — so a snippet cannot be stale,
    and one that stops working stops the build instead of shipping.
    """
    failures = []
    for path in sorted(DEMOS.glob("snippets/*.px")):
        code, out = run_px(praxis, path)
        want = path.with_suffix(".out").read_text()
        if code != 0 or out != want:
            failures.append(f"{path.name}: exit {code}\n--- got ---\n{out}--- want ---\n{want}")
            continue
        # The cards are a column, not a page. A line past this wraps or clips.
        wide = [n for n, l in enumerate(path.read_text().splitlines(), 1) if len(l) > SNIPPET_COLS]
        if wide:
            failures.append(f"{path.name}: line(s) {wide} are wider than {SNIPPET_COLS} columns")
            continue
        src = path.read_text().rstrip("\n")
        tag = f'<pre data-snippet="{path.stem}">'
        if tag not in html:
            failures.append(f"{path.name}: no {tag} on the page")
            continue
        i = html.index(tag) + len(tag)
        j = html.index("</pre>", i)
        html = html[:i] + esc(src) + html[j:]

        # The prose says what each one answers, so that comes from the run too.
        tag = f'<code data-out="{path.stem}">'
        if tag in html:
            i = html.index(tag) + len(tag)
            j = html.index("</code>", i)
            html = html[:i] + esc(want.strip().splitlines()[0]) + html[j:]
        print(f"  snippet  {path.stem:12} ok")

    # The parser vocabulary list is generated from the same files, so the
    # constructor spelled on the page is the one that was just run.
    items = []
    for path in sorted(DEMOS.glob("parsers/*.px")):
        code, out = run_px(praxis, path)
        want = path.with_suffix(".out").read_text()
        src = path.read_text()
        label = re.search(r"^//! (.+)$", src, re.M)
        shown = re.search(r"^//= (.+)$", src, re.M)
        if code != 0 or out != want:
            failures.append(f"{path.name}: exit {code}\n--- got ---\n{out}--- want ---\n{want}")
        elif not label or not shown:
            failures.append(f"{path.name}: needs a //! label and a //= parser expression")
        elif f"read {shown.group(1)}\n" not in src:
            failures.append(f"{path.name}: //= is not what the program reads")
        else:
            items.append(f"<li><b>{esc(shown.group(1))}</b> {esc(label.group(1))}</li>")
            print(f"  parser   {path.stem:12} ok")

    if failures:
        sys.exit("the page quotes code that does not run:\n\n" + "\n\n".join(failures))

    tag = '<ul class="plain" data-parsers>'
    i = html.index(tag) + len(tag)
    j = html.index("</ul>", i)
    return html[:i] + "\n        " + "\n        ".join(items) + "\n      " + html[j:]


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def book_stats(html):
    """Count the book rather than quoting a number that was true once."""
    book = ROOT / "docs" / "book"
    examples = list((book / "examples").rglob("*.px"))
    lines = (book / "src" / "SUMMARY.md").read_text().splitlines()
    # SUMMARY.md opens with its own `# Summary` title, so the part headings are
    # the `# ` lines after that one.
    stats = {
        "examples": str(len(examples)),
        "chapters": str(sum(1 for line in lines if line.startswith("- ["))),
        "parts": str(len([line for line in lines if line.startswith("# ")]) - 1),
    }
    for name, value in stats.items():
        html = fill(html, "data-stat", name, value)
    return html


def fill(html, attr, name, value):
    """Write `value` into every `<span>` whose `attr` is `name`.

    Every span that carries it, not the first one: a number the page shows in two
    places is two chances to go stale, and the second is the one nobody looks at.
    """
    pat = re.compile(rf'(<span[^>]*\b{attr}="{name}"[^>]*>)[^<]*(</span>)')
    html, hits = pat.subn(lambda m: m.group(1) + esc(value) + m.group(2), html)
    if not hits:
        sys.exit(f'no <span {attr}="{name}"> on the page')
    print(f"  {attr[5:]:8} {name:18} {value:>7}  in {hits}")
    return html


# The page spells a small count as a word, the way the prose around it does.
WORDS = "zero one two three four five six seven eight nine ten eleven twelve".split()


def bench_stats(html):
    """Render the speed section from the sweep `REPORT.md` is rendered from.

    The table, the four figures above it and the fixed-cost sentence below it are
    all read from `benchmarks/results.json`, and computed the way `report.py`
    computes them. Two of the figures are claims as well as numbers — faster
    than CPython, slower than Rust — and a sweep that falsifies one stops the
    build rather than printing a figure under a label that says the opposite.
    """
    data = json.loads((BENCH / "results.json").read_text())
    meta, benches = data["meta"], data["benchmarks"]
    names = [n for n in report.ORDER if n in benches] + [n for n in benches if n not in report.ORDER]

    def t(name, lang):
        return benches[name]["times"][lang]["min"]

    px_rs = {n: t(n, "praxis") / t(n, "rust") for n in names}
    px_py = {n: t(n, "praxis") / t(n, "python") for n in names}
    geo_rs = statistics.geometric_mean(px_rs.values())
    geo_py = statistics.geometric_mean(px_py.values())
    if geo_py >= 1 or geo_rs <= 1:
        sys.exit(
            f"the page says Praxis is faster than CPython and slower than Rust, and this "
            f"sweep says {geo_py:.2f}× Python and {geo_rs:.2f}× Rust — rewrite the figures' labels"
        )
    rss = [benches[n]["peak_rss"] for n in names]
    if not all(r.get("praxis") and r.get("python") for r in rss):
        sys.exit("results.json is missing a peak resident set, and the page shows their ratio")
    rss_py = statistics.geometric_mean(r["praxis"] / r["python"] for r in rss)
    floor = [benches[n]["floor"]["praxis"] / t(n, "praxis") for n in names]

    rows = [
        f"<tr><td>{n}</td><td>{report.fmt_time(t(n, 'rust'))}</td>"
        f"<td>{report.fmt_time(t(n, 'python'))}</td>"
        f'<td class="px">{report.fmt_time(t(n, "praxis"))}</td>'
        f"<td>{px_rs[n]:.0f}×</td><td>{px_py[n]:.1f}×</td></tr>"
        for n in names
    ]
    rows.append(
        f'<tr class="total"><td>geometric mean</td><td></td><td></td><td></td>'
        f"<td>{geo_rs:.0f}×</td><td>{geo_py:.1f}×</td></tr>"
    )
    tag = '<tbody data-bench="rows">'
    if tag not in html:
        sys.exit(f"no {tag} on the page")
    i = html.index(tag) + len(tag)
    j = html.index("</tbody>", i)
    indent = "\n        "
    html = html[:i] + indent + indent.join(rows) + "\n      " + html[j:]
    print(f"  bench    {'rows':18} {len(names):>7}")

    count = len(names)
    reps = meta["reps"]
    for name, value in {
        "count": WORDS[count] if count < len(WORDS) else str(count),
        "reps": WORDS[reps] if reps < len(WORDS) else str(reps),
        "faster-than-python": f"{1 / geo_py:.1f}×",
        "python": ".".join(meta["python"].split(".")[:2]),
        "faster-count": f"{sum(1 for n in names if px_py[n] < 1)} / {count}",
        "slower-than-rust": f"{geo_rs:.0f}×",
        "rss-vs-python": f"{rss_py:.2f}×",
        "floor-min": f"{min(floor) * 100:.2f}%",
        "floor-max": f"{max(floor) * 100:.2f}%",
    }.items():
        html = fill(html, "data-bench", name, value)
    return html


def record(praxis):
    """Run the plain terminals and record the debugger, and return the blob."""
    work = HERE / ".build"
    work.mkdir(exist_ok=True)

    caps = {}
    for name, argv in CAPTURES.items():
        p = subprocess.run([praxis, "--color", "always"] + argv, cwd=DEMOS, capture_output=True, text=True)
        caps[name] = {"out": p.stdout, "err": p.stderr, "code": p.returncode}
        print(f"  {name:10} exit {p.returncode}")
    (work / "captures.json").write_text(json.dumps(caps))

    keys = (HERE / "keys-tui.json").read_text()
    subprocess.run(
        [sys.executable, str(HERE / "record.py"), str(work / "tui.json"),
         f"{TUI_COLS}x{TUI_ROWS}", "--", praxis, "--color", "always"] + TUI_CMD,
        cwd=DEMOS, input=keys, text=True, check=True,
    )
    subprocess.run([sys.executable, str(HERE / "vt.py"), str(work / "tui.json"),
                    str(work / "tui-frames.json")], check=True)
    subprocess.run([sys.executable, str(HERE / "pack.py")], cwd=work, check=True,
                   env={"PYTHONPATH": str(HERE), **os.environ})

    blob = (work / "demo-data.json").read_text()
    if CLOSE in blob:
        sys.exit("the recorded data contains a closing script tag")
    return blob


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--praxis", default=str(ROOT / "target" / "release" / "praxis"))
    ap.add_argument("--stats-only", action="store_true",
                    help="re-run the snippets and re-count the book and the benchmarks; record nothing")
    args = ap.parse_args()
    praxis = str(pathlib.Path(args.praxis).resolve())
    if not pathlib.Path(praxis).exists():
        sys.exit(f"no praxis binary at {praxis} — run `just build --release` or pass --praxis")

    blob = None if args.stats_only else record(praxis)

    html = PAGE.read_text()
    if blob is not None:
        i = html.index(OPEN) + len(OPEN)
        j = html.index(CLOSE, i)
        html = html[:i] + blob + html[j:]
    html = check_snippets(praxis, html)
    html = book_stats(html)
    html = bench_stats(html)
    PAGE.write_text(html)
    if blob is not None:
        print(f"inlined {len(blob)} bytes into {PAGE.relative_to(ROOT)}")
    else:
        print(f"refreshed the counts in {PAGE.relative_to(ROOT)}; recorded nothing")


if __name__ == "__main__":
    main()
