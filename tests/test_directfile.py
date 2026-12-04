"""IRS Direct File's test scenarios, translated by tools/directfile/translate.py, against what
Direct File's own fact graph works out for them."""

import os
import unittest
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from bracton import cli

ROOT = Path(__file__).resolve().parent.parent
CASES = ROOT / "cases" / "title26" / "directfile"

# Direct File treats a filer as another's dependent on the filer's word that another may claim the
# filer. Section 152 asks who the other is, and what each is to the other, which Direct File does
# not ask; with nothing to go on it finds no one, and the filer has the whole standard deduction
# (and, where section 152(b)(1) would leave the filer no dependents, has them). With the ages and
# incomes stated, most of these filers could be no one's dependent: no qualifying child at their
# age, nor a qualifying relative with their gross income.
KNOWN_DIFFERENCES = {"hoh-20k", "HOH-32k-EITC", "ny-rejected-0126", "single-10k-eitc-qcs-without-ssn",
                     "single-can-be-claimed-no-job-est-payments-pay-later-didnt-file-last-year"}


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
