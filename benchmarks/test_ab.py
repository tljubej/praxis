#!/usr/bin/env python3
"""Tests for `ab.py`'s quiescence gate: it asks the load ceiling of *other* load.

`python3 -m unittest benchmarks/test_ab.py`, and `cargo test` runs it
(`crates/praxis-cli/tests/tools.rs`). Nothing here takes the measurement lock or
times a benchmark: the gate's arithmetic is checked against the closed form, and
the one test that runs a child runs a one-second busy loop.
"""

from __future__ import annotations

import math
import os
import stat
import sys
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import ab  # noqa: E402


def steady(seconds: float) -> float:
    """The 1-minute load one core held busy for `seconds` from idle reports."""
    return 1.0 - math.exp(-seconds / ab.LOAD_TAU_S)


class OwnLoadTests(unittest.TestCase):
    """`OwnLoad` is the kernel's exponential average, over this process's runs."""

    def test_nothing_run_is_no_load(self) -> None:
        self.assertEqual(ab.OwnLoad().at(1000.0), 0.0)

    def test_one_core_for_a_minute_is_the_closed_form(self) -> None:
        own = ab.OwnLoad()
        own.record(0.0, 60.0, 60.0)
        self.assertAlmostEqual(own.at(60.0), steady(60.0))
        # …and it decays at the same rate afterwards: a minute later, by e.
        self.assertAlmostEqual(own.at(120.0), steady(60.0) / math.e)

    def test_back_to_back_runs_add_up_to_one_long_run(self) -> None:
        # A sweep is many runs with no gap; their shares must sum to the share
        # of the one interval they cover, or the gate would drift with the count.
        split = ab.OwnLoad()
        for i in range(30):
            split.record(2.0 * i, 2.0 * i + 2.0, 2.0)
        whole = ab.OwnLoad()
        whole.record(0.0, 60.0, 60.0)
        self.assertAlmostEqual(split.at(60.0), whole.at(60.0))

    def test_a_run_counts_the_cores_it_kept_busy(self) -> None:
        half = ab.OwnLoad()
        half.record(0.0, 60.0, 30.0)
        self.assertAlmostEqual(half.at(60.0), steady(60.0) / 2)
        # A multi-threaded run holds more than one core, and the average sees it.
        two = ab.OwnLoad()
        two.record(0.0, 60.0, 120.0)
        self.assertAlmostEqual(two.at(60.0), 2 * steady(60.0))

    def test_a_zero_length_run_is_not_a_division(self) -> None:
        own = ab.OwnLoad()
        own.record(5.0, 5.0, 0.0)
        self.assertEqual(own.at(10.0), 0.0)


class QuiescenceTests(unittest.TestCase):
    """The verdict is read off the readings, and the ceiling is for other load."""

    def test_a_sweeps_own_load_does_not_void_it(self) -> None:
        # Handover 34 item 7. Forty-five seconds into a benchmark on a quiet
        # Linux machine: the sweep's own runs hold the figure past 0.5, and the
        # background is 0.15.
        own = ab.OwnLoad()
        own.record(0.0, 45.0, 45.0)
        load = own.at(45.0) + 0.15
        self.assertGreater(load, ab.MAX_LOAD_1MIN, "the case that voided sweeps")
        now = ab.Quiescence(load=load, own=own.at(45.0), busy=(), ceiling=ab.MAX_LOAD_1MIN)
        self.assertAlmostEqual(now.other, 0.15)
        self.assertTrue(now.quiet)
        # The old gate compared the whole figure, and refused.
        whole = ab.Quiescence(load=load, own=0.0, busy=(), ceiling=ab.MAX_LOAD_1MIN)
        self.assertFalse(whole.quiet)

    def test_somebody_elses_load_is_still_refused(self) -> None:
        # The same sweep with a `yes > /dev/null` beside it: a core of load the
        # sweep did not generate.
        own = ab.OwnLoad()
        own.record(0.0, 45.0, 45.0)
        load = own.at(45.0) + steady(45.0) + 0.15
        now = ab.Quiescence(load=load, own=own.at(45.0), busy=(), ceiling=ab.MAX_LOAD_1MIN)
        self.assertGreater(now.other, ab.MAX_LOAD_1MIN)
        self.assertFalse(now.quiet)

    def test_a_competing_build_is_fatal_at_any_load(self) -> None:
        now = ab.Quiescence(load=0.0, own=0.0, busy=("4242 cargo build",), ceiling=9.0)
        self.assertFalse(now.quiet)

    def test_other_load_is_never_negative(self) -> None:
        # The kernel samples every 5 s, so the reading can lag the model.
        now = ab.Quiescence(load=0.2, own=0.3, busy=(), ceiling=ab.MAX_LOAD_1MIN)
        self.assertEqual(now.other, 0.0)
        self.assertTrue(now.quiet)

    def test_the_ceiling_is_exclusive(self) -> None:
        at = ab.Quiescence(load=0.5, own=0.0, busy=(), ceiling=0.5)
        self.assertFalse(at.quiet)


class TimedRunTests(unittest.TestCase):
    """A real child: `timed_run` records the cores it used, from `getrusage`."""

    def test_a_busy_child_is_recorded_as_one_core(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            # Stands in for a `praxis` binary: `run <src>` and a second of one
            # core's work, printing nothing.
            fake = Path(tmp) / "busy"
            fake.write_text(
                f"#!{sys.executable} -I\n"
                "import time\n"
                "t = time.process_time()\n"
                "while time.process_time() - t < 1.0:\n"
                "    pass\n"
            )
            fake.chmod(fake.stat().st_mode | stat.S_IXUSR)
            own = ab.OwnLoad()
            began = time.monotonic()
            elapsed, stdout = ab.timed_run(fake, Path(os.devnull), 0, own)
            now = time.monotonic()
        self.assertEqual(stdout, b"")
        # One second of CPU over about a second of wall: about one core, so the
        # share is close to the closed form for that long a run. The bounds are
        # wide because a loaded test machine stretches the wall clock.
        expected = steady(elapsed)
        self.assertGreater(own.at(now), 0.5 * expected)
        self.assertLess(own.at(now), 1.2 * steady(now - began))


if __name__ == "__main__":
    unittest.main()
