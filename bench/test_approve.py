#!/usr/bin/env python3
"""Tests for bench/approve.py's rule (phase 4, D6 (d); review finding S8).

Synthetic figures only, standard library only:

    python3 bench/test_approve.py

Each test fails if one part of the rule regresses: the twin rule (a proxy
`tmpl_X` and mock `X` are one source, of the mocks), the evidence-set cap
(at most 4 of the 10), the two-corpus rule (the set is never a corpus), and
the phase-3 rule that a carrier not compared fails its tag.
"""

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import approve  # noqa: E402


def fig(corpus, name, tags=("t",), compared=True, mismatch=False, error=False, native=0.0, fallback=0.0):
    return {
        "name": name, "corpus": corpus, "call": corpus, "tags": list(tags), "diff": None,
        "compared": compared, "mismatch": mismatch, "native_error": error,
        "ref_native": native, "ref_fallback": fallback, "kaleido": None,
    }


def figs(*groups):
    """groups of (corpus, prefix, count) -> {key: figure}."""
    out = {}
    for corpus, prefix, n in groups:
        for i in range(n):
            f = fig(corpus, f"{prefix}{i}")
            out[(corpus, f["name"])] = f
    return out


def run(fs, **kw):
    approved, rows = approve.decide(fs, [], **kw)
    return "t" in approved, rows["t"]


class Paths(unittest.TestCase):
    def test_corpus_of(self):
        self.assertEqual(approve.corpus_of("/r/bench/corpus/evidence/box_1_iris.json"), "evidence")
        self.assertEqual(approve.corpus_of("/r/bench/corpus/proxy/tmpl_14.json"), "proxy")
        self.assertEqual(approve.corpus_of("/p/test/image/mocks/14.json"), "mocks")

    def test_source_of(self):
        self.assertEqual(approve.source_of("proxy", "tmpl_14"), ("mocks", "14"))
        self.assertEqual(approve.source_of("mocks", "14"), ("mocks", "14"))
        self.assertEqual(approve.source_of("proxy", "px_line_10"), ("proxy", "px_line_10"))
        self.assertEqual(approve.source_of("realistic", "tmpl_x"), ("realistic", "tmpl_x"))


class TwinRule(unittest.TestCase):
    def test_twins_count_once(self):
        # 6 mocks and their 6 tmpl_ twins, 4 realistic: 16 figures, 10 sources
        fs = figs(("mocks", "m", 6), ("proxy", "tmpl_m", 6), ("realistic", "r", 3))
        ok, row = run(fs)
        self.assertEqual(row["evidence"], 15)
        self.assertEqual(row["twin_free"], 9)
        self.assertFalse(ok)
        fs.update(figs(("realistic", "s", 1)))
        ok, row = run(fs)
        self.assertEqual(row["twin_free"], 10)
        self.assertTrue(ok)

    def test_twins_are_one_corpus(self):
        # mocks and their twins only: 10 sources, all of the mocks
        fs = figs(("mocks", "m", 10), ("proxy", "tmpl_m", 10))
        ok, row = run(fs)
        self.assertEqual(row["twin_free"], 10)
        self.assertEqual(row["sources_by_corpus"], {"mocks": 10})
        self.assertFalse(ok)

    def test_lone_tmpl_belongs_to_the_mocks(self):
        # tmpl_ figures whose mocks are not evidence still count for the mocks
        fs = figs(("mocks", "m", 5), ("proxy", "tmpl_n", 5))
        ok, row = run(fs)
        self.assertEqual(row["twin_free"], 10)
        self.assertEqual(row["sources_by_corpus"], {"mocks": 10})
        self.assertFalse(ok)

    def test_px_proxy_counts_alone(self):
        fs = figs(("mocks", "m", 5), ("proxy", "px_line_", 5))
        ok, row = run(fs)
        self.assertEqual(row["twin_free"], 10)
        self.assertEqual(row["sources_by_corpus"], {"mocks": 5, "proxy": 5})
        self.assertTrue(ok)


class EvidenceSet(unittest.TestCase):
    def test_cap(self):
        # 6 real sources + 5 set figures: 6 + min(5, 4) = 10
        fs = figs(("mocks", "m", 3), ("realistic", "r", 3), ("evidence", "e", 5))
        ok, row = run(fs)
        self.assertEqual(row["evidence_set"], 5)
        self.assertEqual(row["evidence_set_counted"], 4)
        self.assertEqual(row["counted"], 10)
        self.assertTrue(ok)
        # 5 real sources + 5 set figures: 9, however many set figures there are
        fs = figs(("mocks", "m", 3), ("realistic", "r", 2), ("evidence", "e", 9))
        ok, row = run(fs)
        self.assertEqual(row["counted"], 9)
        self.assertFalse(ok)

    def test_set_is_never_a_corpus(self):
        # 6 mocks + 4 set figures: 10 counted, but one corpus
        fs = figs(("mocks", "m", 6), ("evidence", "e", 4))
        ok, row = run(fs)
        self.assertEqual(row["counted"], 10)
        self.assertNotIn("evidence", row["sources_by_corpus"])
        self.assertFalse(ok)
        self.assertTrue(any("corpus" in w for w in row["why_not"]))

    def test_without_the_set(self):
        fs = figs(("mocks", "m", 3), ("realistic", "r", 3), ("evidence", "e", 4))
        self.assertTrue(run(fs)[0])
        ok, row = run(fs, use_set=False)
        self.assertEqual(row["counted"], 6)
        self.assertFalse(ok)

    def test_set_carrier_not_compared_fails(self):
        fs = figs(("mocks", "m", 5), ("realistic", "r", 5))
        fs[("evidence", "e0")] = fig("evidence", "e0", compared=False)
        ok, row = run(fs)
        self.assertFalse(ok)
        self.assertEqual(row["not_compared"], ["e0"])
        # it fails the tag with the set left out of the evidence too
        self.assertFalse(run(fs, use_set=False)[0])

    def test_planned_tag_without_carriers(self):
        approved, rows = approve.decide(figs(("mocks", "m", 10)), [], planned=["log_axis"])
        self.assertNotIn("log_axis", approved)
        self.assertEqual(rows["log_axis"]["carriers"], 0)


class Phase3Rule(unittest.TestCase):
    def test_baseline_passes(self):
        self.assertTrue(run(figs(("mocks", "m", 5), ("realistic", "r", 5)))[0])

    def test_not_compared_fails(self):
        fs = figs(("mocks", "m", 5), ("realistic", "r", 5))
        fs[("mocks", "x")] = fig("mocks", "x", compared=False)
        ok, row = run(fs)
        self.assertFalse(ok)
        self.assertIn("1 figure(s) not compared", row["why_not"])

    def test_mismatch_fails(self):
        fs = figs(("mocks", "m", 5), ("realistic", "r", 5))
        fs[("proxy", "px_a")] = fig("proxy", "px_a", mismatch=True)
        self.assertFalse(run(fs)[0])

    def test_pixels_no_worse_than_fallback(self):
        fs = figs(("mocks", "m", 5), ("realistic", "r", 5))
        fs[("mocks", "m0")]["ref_native"] = 0.05
        self.assertFalse(run(fs)[0])

    def test_unapproved_other_tag_is_not_evidence(self):
        fs = figs(("mocks", "m", 5), ("realistic", "r", 4))
        fs[("realistic", "z")] = fig("realistic", "z", tags=("t", "u"))
        fs[("realistic", "z2")] = fig("realistic", "z2", tags=("u",), compared=False)
        approved, rows = approve.decide(fs, [])
        self.assertNotIn("u", approved)
        self.assertEqual(rows["t"]["counted"], 9)
        self.assertNotIn("t", approved)


if __name__ == "__main__":
    unittest.main()
