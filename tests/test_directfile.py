"""IRS Direct File's test scenarios, translated by tools/directfile/translate.py, against what
Direct File's own fact graph works out for them."""

import os
import unittest
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from bracton import cli

ROOT = Path(__file__).resolve().parent.parent
CASES = ROOT / "cases" / "title26" / "directfile"

KNOWN_DIFFERENCES: set = set()


class Scenarios(unittest.TestCase):
    def test_all(self):
        paths = sorted(CASES.glob("*.brac"))
        self.assertEqual(len(paths), 161)
        with ProcessPoolExecutor(os.cpu_count() or 1) as pool:
            wrong = dict(zip((p.stem for p in paths), pool.map(cli.run_case, paths)))
        self.assertEqual({stem for stem, w in wrong.items() if w}, KNOWN_DIFFERENCES,
                         {stem: w for stem, w in wrong.items() if w and stem not in KNOWN_DIFFERENCES})


if __name__ == "__main__":
    unittest.main()
