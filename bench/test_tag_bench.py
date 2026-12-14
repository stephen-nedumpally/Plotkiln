#!/usr/bin/env python3
"""Tests for bench/tag_bench.py's bookkeeping (phase 4, D12 preparation).

No plotkiln binary needed, standard library only:

    python3 bench/test_tag_bench.py

They fail if phase 3's synthetic rows change (the baseline compares by
name), if a baseline row that is no longer native stops counting as a
failure, or if a tag's median is judged below 5 figures.
"""

import hashlib
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import tag_bench  # noqa: E402

# sha256 over the names and files of phase 3's 17 synthetic rows, as the
# phase-3 tag_bench.py wrote them (bench/results/phase3/synthetic_baseline.json)
PHASE3_ROWS = "e8d44cef1e3c5808cfe9bb3e3506bdbb39b547d88047390de6bb8983874c8f6b"


def stages(total=10.0):
    return {s: total / len(tag_bench.STAGES) for s in tag_bench.STAGES}


class Synthetic(unittest.TestCase):
    def test_phase3_rows_unchanged_and_first(self):
        with tempfile.TemporaryDirectory() as tmp:
            figs = tag_bench.synthetic_figures(tmp)
            names = list(figs)
            h = hashlib.sha256()
            for name in names[:17]:
                h.update(name.encode())
                with open(figs[name], "rb") as fh:
                    h.update(fh.read())
        self.assertEqual(h.hexdigest(), PHASE3_ROWS)
        self.assertEqual(names[17:], list(tag_bench.phase4_figures()))

    def test_phase4_rows(self):
        rows = tag_bench.phase4_figures()
        for name in ("histogram_1k", "histogram_100k", "histogram_dates_100k_M1", "box_1k_all_points",
                     "violin_10k", "colorscale_1k", "colorscale_1k_colorbar", "log_scatter_20_decades",
                     "limit_histogram_5000_bins", "limit_histograms_50000_bins", "limit_box_budget"):
            self.assertIn(name, rows)
        self.assertEqual(len(rows["histogram_100k"]["data"][0]["x"]), 100_000)
        self.assertEqual(sum(1 for _ in rows["limit_histograms_50000_bins"]["data"]), 10)
        self.assertEqual(len(rows["limit_box_budget"]["data"][0]["x"]), 10_000)
        # seeded: the same data every time
        self.assertEqual(tag_bench.phase4_figures()["histogram_1k"], rows["histogram_1k"])


class Baseline(unittest.TestCase):
    def test_compare(self):
        base = {"a": {"median_ms": 10.0}, "b": {"median_ms": 10.0}, "c": {"median_ms": 10.0},
                "gone": {"median_ms": 5.0}}
        syn = {"a": {"median_ms": 11.0}, "b": {"median_ms": 12.0}, "c": {"error": "not native"},
               "new": {"median_ms": 3.0}, "violin_10k": {"error": "not native"}}
        f = tag_bench.compare(syn, base)
        self.assertFalse(f["a"]["regression"])
        self.assertTrue(f["b"]["regression"])
        self.assertEqual(f["c"]["status"], "no longer native")
        self.assertTrue(f["c"]["regression"])
        self.assertEqual(f["new"]["status"], "not in baseline")
        self.assertFalse(f["new"]["regression"])
        self.assertFalse(f["violin_10k"]["regression"])
        self.assertTrue(f["gone"]["regression"])


class Rows(unittest.TestCase):
    def test_judged_only_at_five(self):
        four = [(12.0, stages(), 100, ["t"])] * 4
        r = tag_bench.row(four)
        self.assertFalse(r["judged"])
        self.assertIsNone(r["target_met"])
        r = tag_bench.row(four + [(12.0, stages(), 100, ["t"])])
        self.assertTrue(r["judged"])
        self.assertFalse(r["target_met"])

    def test_floor_and_overhead(self):
        st = {s: 0.0 for s in tag_bench.STAGES}
        st.update(svg_parse=1.0, raster=3.0, png=2.0, native_layout=1.5)
        r = tag_bench.row([(8.0, st, 100, [])], run_medians=[7.5, 8.5])
        self.assertEqual(r["floor_ms"], 6.0)
        self.assertEqual(r["overhead_ms"], 2.0)
        self.assertEqual(r["median_range_ms"], [7.5, 8.5])

    def test_merge_runs(self):
        runs = [{"p": (10.0, stages(10), 1, ["t"])}, {"p": (14.0, stages(14), 1, ["t"])},
                {"p": (11.0, stages(11), 1, ["t"]), "q": (5.0, stages(5), 1, [])}]
        m = tag_bench.merge_runs(runs)
        self.assertEqual(m["p"][0], 11.0)
        self.assertEqual(m["q"][0], 5.0)
        rows = tag_bench.tag_rows(m, runs)
        self.assertEqual(rows["t"]["median_range_ms"], [10.0, 14.0])


if __name__ == "__main__":
    unittest.main()
