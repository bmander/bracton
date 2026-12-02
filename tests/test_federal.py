"""Federal overtime, exemption, FICA and deposits against cases written from 29 CFR 778 and 541, the
Treasury regulations and IRS Publications 15 and 15-A, by somebody who had not seen the rules."""

import dataclasses
import unittest
from fractions import Fraction
from pathlib import Path

from bracton import cli, lang
from bracton.lang import Atom, Lit
from bracton.values import Money

CASES = Path(__file__).resolve().parent.parent / "cases" / "federal"

# Examples in part 778 whose pay is below today's minimum wage. 778.107 makes the regular rate no less
# than that, so the figures printed cannot now be right.
BELOW_THE_MINIMUM = {"778-206-1", "778-306a", "778-308b", "778-310", "778-311", "778-313", "778-322",
                     "778-325", "778-325-fixed-50", "778-326", "778-501", "778-502c2", "778-502c3"}


class Blind(unittest.TestCase):
    def test_all(self):
        paths = sorted(CASES.glob("*.brac"))
        self.assertEqual(len(paths), 204)
        self.assertEqual({p.stem for p in paths if cli.run_case(p)}, BELOW_THE_MINIMUM)

    def test_those_agree_without_the_floor(self):
        load = lang.load

        def without_floor(path):
            program = load(path)
            rules = [dataclasses.replace(r, head=Atom(r.head.pred, r.head.args, Lit(Money(Fraction(0)))))
                     if r.key.pred == "federal_minimum" else r for r in program.rules]
            return dataclasses.replace(program, rules=rules)

        cli.lang.load = without_floor
        try:
            differ = {n for n in BELOW_THE_MINIMUM if cli.run_case(CASES / f"{n}.brac")}
        finally:
            cli.lang.load = load
        self.assertEqual(differ, {"778-311"})       # which prints a rate rounded to the cent


if __name__ == "__main__":
    unittest.main()
