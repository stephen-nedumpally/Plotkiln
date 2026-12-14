#!/usr/bin/env python3
"""Tests for bench/approve.py's rule (phase 4, D6 (d); review finding S8).

Synthetic figures only, standard library only:

    python3 bench/test_approve.py

Each test fails if one part of the rule regresses: the twin rule (a proxy
`tmpl_X` and mock `X` are one source, of the mocks), the evidence-set cap
(at most 4 of the 10), the two-corpus rule (the set is never a corpus), and
the phase-3 rule that a carrier not compared fails its tag, and the
phase-4 build review's fixes: tags that always come together approved as a
group (B1), pixels checked per figure so the rule cannot oscillate (B4), no
evidence from a figure whose pictures could not be compared (B5), the
duplicate-free count (B6), tags of a native error taken from `auto` (B7),
the evidence-set hash check (B9) and the `plotkiln info` check (B14).
"""

import hashlib
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import approve  # noqa: E402


INF = approve.NO_REF


def fig(corpus, name, tags=("t",), compared=True, mismatch=False, error=False, native=0.0, fallback=0.0,
        data=None):
    return {
        "name": name, "corpus": corpus, "call": corpus, "tags": list(tags), "diff": None,
        "compared": compared, "mismatch": mismatch, "native_error": error,
        "ref_native": native, "ref_fallback": fallback, "kaleido": None,
        "trace_types": ["scatter"], "data_hash": data,
    }


def put(fs, f):
    fs[(f["corpus"], f["name"])] = f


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



class JointApproval(unittest.TestCase):
    """B1: tags that always come together pass as a group."""

    def pair(self, n_mocks=8, n_real=8, tags=("a", "b")):
        fs = {}
        for i in range(n_mocks):
            put(fs, fig("mocks", f"m{i}", tags))
        for i in range(n_real):
            put(fs, fig("realistic", f"r{i}", tags))
        return fs

    def test_cooccurring_pair_passes_jointly(self):
        approved, rows = approve.decide(self.pair(), [])
        self.assertEqual(approved, {"a", "b"})
        self.assertEqual(rows["a"]["joint_with"], ["b"])
        self.assertEqual(rows["b"]["joint_with"], ["a"])
        self.assertEqual(rows["a"]["counted"], 16)

    def test_one_failing_member_fails_the_group(self):
        fs = self.pair()
        put(fs, fig("realistic", "bad", ("b",), mismatch=True))
        approved, rows = approve.decide(fs, [])
        self.assertEqual(approved, set())
        self.assertIn("1 figure(s) differ or fail", rows["b"]["why_not"])
        # a's evidence all carries b, which is not approved
        self.assertEqual(rows["a"]["counted"], 0)

    def test_group_keeps_the_two_corpus_rule(self):
        approved, _ = approve.decide(self.pair(n_mocks=16, n_real=0), [])
        self.assertEqual(approved, set())

    def test_group_keeps_the_twin_rule_and_cap(self):
        fs = {}
        for i in range(4):
            put(fs, fig("mocks", f"m{i}", ("a", "b")))
            put(fs, fig("proxy", f"tmpl_m{i}", ("a", "b")))
        for i in range(2):
            put(fs, fig("realistic", f"r{i}", ("a", "b")))
        for i in range(9):
            put(fs, fig("evidence", f"e{i}", ("a", "b")))
        approved, rows = approve.decide(fs, [])
        # 4 mock sources + 2 realistic + at most 4 from the set = 10
        self.assertEqual(rows["a"]["counted"], 10)
        self.assertEqual(approved, {"a", "b"})
        del fs[("realistic", "r1")]
        approved, rows = approve.decide(fs, [])
        self.assertEqual(approved, set())
        # even counting b as approved, a has 9
        self.assertEqual(approve.evaluate(fs, "a", {"a", "b"}, [])["counted"], 9)

    def test_chained_approval_is_not_joint(self):
        fs = {}
        for i in range(6):
            put(fs, fig("mocks", f"b{i}", ("bar",)))
            put(fs, fig("realistic", f"rb{i}", ("bar",)))
            put(fs, fig("mocks", f"h{i}", ("histogram", "bar")))
            put(fs, fig("realistic", f"rh{i}", ("histogram", "bar")))
        approved, rows = approve.decide(fs, [])
        self.assertEqual(approved, {"bar", "histogram"})
        self.assertEqual(rows["bar"]["joint_with"], [])
        self.assertEqual(rows["histogram"]["joint_with"], [])

    def test_group_never_lets_an_unclean_tag_in(self):
        # a and b come together; c rides along on some of their figures but
        # one of c's own carriers was not compared
        fs = self.pair()
        for i in range(3):
            fs[("mocks", f"m{i}")]["tags"].append("c")
        put(fs, fig("realistic", "c_only", ("c",), compared=False))
        approved, rows = approve.decide(fs, [])
        self.assertEqual(approved, {"a", "b"})
        self.assertEqual(rows["a"]["counted"], 13)


class Pixels(unittest.TestCase):
    """B4 and B5."""

    def test_two_tag_pixel_case_settles(self):
        # the reviewer's oscillating case: a figure worse than the fallback
        # carries t and u, and a u-only figure is better than the fallback
        fs = {}
        for i in range(5):
            put(fs, fig("mocks", f"t{i}", ("t",)))
            put(fs, fig("realistic", f"rt{i}", ("t",)))
            put(fs, fig("mocks", f"u{i}", ("t", "u")))
            put(fs, fig("realistic", f"ru{i}", ("t", "u")))
        fs[("mocks", "u0")]["ref_native"] = 0.05
        put(fs, fig("realistic", "uonly", ("u",), native=0.0, fallback=0.05))
        approved, rows = approve.decide(fs, [])  # used to raise "did not settle"
        self.assertEqual(approved, set())
        self.assertEqual(rows["t"]["pixel_worse"], ["u0"])
        self.assertEqual(rows["u"]["pixel_worse"], ["u0"])

    def test_worse_figure_with_unapproved_other_tag_still_fails(self):
        fs = figs(("mocks", "m", 5), ("realistic", "r", 5))
        put(fs, fig("realistic", "z", ("t", "never"), native=0.02, fallback=0.0))
        put(fs, fig("realistic", "z2", ("never",), compared=False))
        approved, rows = approve.decide(fs, [])
        self.assertNotIn("t", approved)
        self.assertEqual(rows["t"]["pixel_worse"], ["z"])
        self.assertEqual(rows["t"]["counted"], 10)

    def test_native_not_comparable_is_worse(self):
        fs = figs(("mocks", "m", 5), ("realistic", "r", 5))
        fs[("mocks", "m0")]["ref_native"] = INF
        self.assertFalse(run(fs)[0])

    def test_no_usable_comparison_is_no_evidence(self):
        fs = figs(("mocks", "m", 5))
        for i in range(5):
            put(fs, fig("realistic", f"r{i}", native=INF, fallback=INF))
        ok, row = run(fs)
        self.assertEqual(row["counted"], 5)
        self.assertEqual(row["reference_not_comparable"], 5)
        self.assertEqual(row["pixel_scored"], 5)
        self.assertFalse(ok)

    def test_no_reference_is_no_evidence(self):
        fs = figs(("mocks", "m", 5))
        for i in range(5):
            put(fs, fig("realistic", f"r{i}", native=None, fallback=None))
        ok, row = run(fs)
        self.assertEqual(row["without_reference"], 5)
        self.assertFalse(ok)


class Duplicates(unittest.TestCase):
    """B6: report only."""

    def test_identical_data_collapses(self):
        fs = figs(("mocks", "m", 5), ("realistic", "r", 5))
        for i in range(3):
            put(fs, fig("evidence", f"e{i}", data=f"h{i}"))
            fs[("realistic", f"r{i}")]["data_hash"] = f"h{i}"
        fs[("mocks", "m3")]["data_hash"] = "same"
        fs[("mocks", "m4")]["data_hash"] = "same"
        ok, row = run(fs)
        self.assertEqual(row["counted"], 13)
        self.assertEqual(row["dup_free"], 9)
        self.assertTrue(ok)  # does not gate


class Inputs(unittest.TestCase):
    def test_native_error_takes_auto_tags(self):
        """B7: a native error whose native line has no tags takes them from auto."""
        k = ("mocks", "slow")
        report = {k: {"input": "/x/test/image/mocks/slow.json", "ok": False, "error_kind": "native",
                      "route_reason": "native_deadline", "features": None}}
        auto = {k: {"input": "/x/test/image/mocks/slow.json", "ok": True, "route": "fallback",
                    "route_reason": "native_deadline", "features": ["histogram", "bar"]}}
        figs_, untagged = approve.collect(report, {}, {}, auto, {}, hashes=False)
        self.assertEqual(untagged, [])
        self.assertEqual(figs_[k]["tags"], ["histogram", "bar"])
        self.assertTrue(figs_[k]["native_error"])
        fs = figs(("mocks", "m", 5), ("realistic", "r", 5))
        fs.update(figs_)
        approved, rows = approve.decide(fs, untagged)
        self.assertIn("t", approved)  # no longer failed by an unknown-tag error
        self.assertNotIn("histogram", approved)
        # without an auto line the tags stay unknown and every tag fails
        figs_, untagged = approve.collect(report, {}, {}, {}, {}, hashes=False)
        self.assertEqual(untagged, ["slow"])
        self.assertNotIn("t", approve.decide(figs(("mocks", "m", 5), ("realistic", "r", 5)), untagged)[0])

    def test_evidence_set_hash_check(self):
        """B9: a changed, missing or unlisted set figure is a not-compared carrier."""
        with tempfile.TemporaryDirectory() as root:
            os.makedirs(os.path.join(root, "bench/corpus/evidence"))
            entries = {}
            for name in ("a_1", "a_2", "a_3", "a_4"):
                rel = f"bench/corpus/evidence/{name}.json"
                body = json.dumps({"data": [{"y": [1, 2]}], "n": name}).encode()
                with open(os.path.join(root, rel), "wb") as fh:
                    fh.write(body)
                entries[rel] = {"tag": "t", "sha256": hashlib.sha256(body).hexdigest()}
            manifest_path = os.path.join(root, "evidence.json")
            with open(manifest_path, "w") as fh:
                json.dump({"figures": entries}, fh)
            with open(os.path.join(root, "bench/corpus/evidence/a_1.json"), "a") as fh:
                fh.write(" ")  # changed after the hashes were committed
            os.remove(os.path.join(root, "bench/corpus/evidence/a_2.json"))
            lst = os.path.join(root, "evidence.txt")
            with open(lst, "w") as fh:  # a_3 left out, x_9 not in the manifest
                fh.write("bench/corpus/evidence/a_1.json\nbench/corpus/evidence/a_4.json\n"
                         "bench/corpus/evidence/x_9.json\n")
            manifest = approve.read_manifest(manifest_path)
            problems, unlisted = approve.check_evidence_set(manifest, lst, root=root)
        self.assertEqual(sorted(problems), ["a_1", "a_2", "a_3"])
        self.assertIn("differs", problems["a_1"])
        self.assertEqual(problems["a_2"], "file missing")
        self.assertEqual(unlisted, ["x_9"])
        fs = figs(("mocks", "m", 5), ("realistic", "r", 5))
        put(fs, fig("evidence", "a_1"))
        put(fs, fig("evidence", "x_9"))
        approve.mark_set_problems(fs, manifest, problems, unlisted)
        ok, row = run(fs)
        self.assertFalse(ok)
        self.assertEqual(sorted(row["not_compared"]), ["a_1", "a_2", "a_3"])
        self.assertEqual(row["evidence_set"], 0)  # x_9 is no evidence

    def test_info_check(self):
        """B14: reported, not fatal."""
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "info.json")
            with open(p, "w") as fh:
                json.dump({"auto_native_tags": ["bar", "fill"]}, fh)
            self.assertIn("equals", approve.info_check(p, {"bar", "fill"}))
            line = approve.info_check(p, {"bar", "box"})
            self.assertIn("not in the binary: box", line)
            self.assertIn("not approved: fill", line)


if __name__ == "__main__":
    unittest.main()
