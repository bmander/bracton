"""Federal withholding against the wage bracket tables of IRS Publication 15-T (2026).

Each amount in those tables is taken to be the percentage method at the middle of the wage
range, rounded to the dollar, or in the daily tables to ten cents. The dime was learned from
the tables; the rest was said before they were opened. Rounding to the dollar is something an
employer may elect, and is a rule. Rounding to ten cents is not, so for the daily tables it is
done here."""

import csv
import dataclasses
import unittest
from datetime import date
from fractions import Fraction
from pathlib import Path

from bracton import lang
from bracton.engine import Model
from bracton.lang import Assumption, Atom, Event, Lit
from bracton.proof import verify
from bracton.values import Money, Symbol, round_half_up

ROOT = Path(__file__).resolve().parent.parent
TABLES = ROOT / "cases" / "p15t-2026.csv"
DAY = date(2026, 3, 6)
NEW = [("joint", False), ("joint", True), ("head", False), ("head", True),
       ("single", False), ("single", True)]


def event(pred, *args, value=True, by="w"):
    who = args[1] if by == "w" and len(args) > 1 and isinstance(args[1], Symbol) else Symbol("firm")
    return Event(Atom(pred, tuple(Lit(a) for a in args), Lit(value)), date(2026, 1, 1),
                 ((who, ""),), "test")


def base_program():
    return lang.load(ROOT / "cases" / "wages.brac")


def row_model(program, row):
    """One worker for each column of a row, paid the middle of its wage range."""
    firm = Symbol("firm")
    wage = Money((Fraction(row["at_least"]) + Fraction(row["less_than"])) / 2)
    daily = row["frequency"] == "daily"
    events = [] if daily else [event("rounds_withholding", firm, Fraction(2026))]
    amounts = row["amounts"].split()
    for i in range(len(amounts)):
        w = Symbol(f"w{i}")
        events += [event("wages_paid", firm, w, DAY, value=wage),
                   event("paid_every", firm, w, value=Symbol(row["frequency"]))]
        if row["form"] == "new":
            status, box = NEW[i]
            events.append(event("w4", firm, w, date(2026, 1, 1), value=Symbol(status)))
            if box:
                events.append(event("w4_two_jobs", firm, w, date(2026, 1, 1)))
        else:
            old = date(2019, 1, 1)
            events += [event("old_w4", firm, w, old, value=Symbol(row["marital"])),
                       event("old_w4_allowances", firm, w, old, value=Fraction(i))]
    m = Model(dataclasses.replace(program, events=events))
    out = []
    for i, a in enumerate(amounts):
        args = (firm, Symbol(f"w{i}"), DAY)
        cell = m.cell("withholding", args)
        got = cell.winner.value if cell and cell.winner else None
        if daily and got is not None:
            exact = m.cell("annual_tax", args).winner.value.amount / 260     # before the cent
            got = Money(Fraction(round_half_up(exact * 10), 10))
        out.append((cell, got, Money(Fraction(a))))
    return m, out


def score(rows, check=lambda m, cell: None):
    program = base_program()
    cells, wrong = 0, []
    for row in rows:
        m, results = row_model(program, row)
        assert not m.warnings, m.warnings
        for i, (cell, got, want) in enumerate(results):
            cells += 1
            if got != want:
                wrong.append((row, i, str(want), str(got)))
            else:
                check(m, cell)
    return cells, wrong


def read_rows():
    with TABLES.open() as f:
        return list(csv.DictReader(f))


MANUAL = ROOT / "cases" / "p15t-2026-manual.csv"
TOLERANCE = Fraction(20, 100)


def score_manual():
    """Section 4 gives the same tax by the pay period, with thresholds rounded to the dollar. Moving
    each by at most 50 cents moves the tax by at most 50 cents times the top rate, 18.5 cents."""
    program, firm, worst, points = base_program(), Symbol("firm"), Fraction(0), 0
    with MANUAL.open() as f:
        rows = list(csv.DictReader(f))
    for row in rows:
        low = Fraction(row["at_least"])
        high = Fraction(row["less_than"]) if row["less_than"] else low * 3
        for wage in (low, (low + high) / 2):
            if wage == 0:
                continue
            wage = Fraction(round_half_up(wage * 100), 100)
            w = Symbol("w")
            events = [event("wages_paid", firm, w, DAY, value=Money(wage)),
                      event("paid_every", firm, w, value=Symbol(row["frequency"])),
                      event("w4", firm, w, date(2026, 1, 1), value=Symbol(row["status"]))]
            if row["schedule"] == "checkbox":
                events.append(event("w4_two_jobs", firm, w, date(2026, 1, 1)))
            m = Model(dataclasses.replace(program, events=events))
            winner = m.cell("withholding", (firm, w, DAY)).winner
            verify(m, winner)
            want = Fraction(row["base"]) + (wage - low) * Fraction(row["rate"]) / 100
            off = abs(winner.value.amount - want)
            points += 1
            worst = max(worst, off)
            if off > TOLERANCE:
                print("off by", float(off), dict(row), float(wage), winner.value)
    return points, worst


class Published(unittest.TestCase):
    """Part of the tables, to be quick. `python3 -m tests.test_withholding` does all of them."""

    def test_brackets(self):
        cells, wrong = score(read_rows()[::25], lambda m, cell: verify(m, cell.winner))
        self.assertGreater(cells, 600)
        self.assertEqual(wrong, [])

    def test_a_wrong_figure_would_show(self):
        program = base_program()
        rules = [dataclasses.replace(r, head=Atom(r.head.pred, r.head.args, Lit(Fraction(53))))
                 if r.key.pred == "periods" and r.head.value == Lit(Fraction(52)) else r
                 for r in program.rules]
        weekly = [r for r in read_rows() if r["frequency"] == "weekly"][::25]
        original = globals()["base_program"]
        globals()["base_program"] = lambda: dataclasses.replace(program, rules=rules)
        try:
            self.assertNotEqual(score(weekly)[1], [])
        finally:
            globals()["base_program"] = original


class Forms(unittest.TestCase):
    """Worked by hand from Worksheet 1A: $2,000 every two weeks unless it says otherwise."""

    def withheld(self, *events, day=DAY, wage=2000, frequency="biweekly", pred="withholding"):
        f, w = Symbol("firm"), Symbol("w")
        events = [event("wages_paid", f, w, day, value=Money(Fraction(wage))),
                  event("paid_every", f, w, value=Symbol(frequency)), *events]
        assumed = [e for e in events if isinstance(e, Assumption)]
        m = Model(dataclasses.replace(base_program(), events=[e for e in events if e not in assumed],
                                      assumptions=assumed))
        self.assertEqual(m.warnings, [])
        cell = m.cell(pred, (f, w, day, Symbol("income_tax")) if pred == "withheld" else (f, w, day))
        if cell is None or not cell.holding:
            return None
        if cell.winner is None:
            return {i.kind for i in cell.issues}
        verify(m, cell.winner)
        return str(cell.winner.value)

    def w4(self, pred, value=True, at=date(2026, 1, 1)):
        return event(pred, Symbol("firm"), Symbol("w"), at, value=value)

    def new(self, status="single", at=date(2026, 1, 1)):
        return self.w4("w4", Symbol(status), at)

    def usd(self, x):
        return Money(Fraction(x))

    def test_no_form_is_single(self):
        # 52,000 - 8,600 = 43,400;  1,240 + 12% of 23,500 = 4,060;  / 26
        self.assertEqual(self.withheld(), "$156.15")
        self.assertEqual(self.withheld(self.new()), "$156.15")

    def test_no_form_but_paid_before_2020(self):
        # 52,000 less nothing;  1,240 + 12% of 32,100 = 5,092;  / 26
        first = event("first_paid", Symbol("firm"), Symbol("w"), value=date(2018, 5, 1))
        self.assertEqual(self.withheld(first), "$195.85")

    def test_steps_3_and_4(self):
        # 52,000 + 5,200 - 2,600 - 8,600 = 46,000;  1,240 + 12% of 26,100 = 4,372;
        # / 26 = 168.1538;  less 2,200 / 26 = 84.6154;  plus 10
        self.assertEqual(self.withheld(
            self.new(), self.w4("w4_other_income", self.usd(5200)),
            self.w4("w4_deductions", self.usd(2600)), self.w4("w4_credits", self.usd(2200)),
            self.w4("w4_extra", self.usd(10))), "$93.54")

    def test_credits_cannot_go_below_zero_but_extra_still_counts(self):
        self.assertEqual(self.withheld(self.new(), self.w4("w4_credits", self.usd(99000)),
                                       self.w4("w4_extra", self.usd(10))), "$10.00")

    def test_latest_form_counts_from_its_date(self):
        # joint: 52,000 - 12,900 = 39,100;  10% of 19,800 = 1,980;  / 26
        forms = self.new(), self.new("joint", date(2026, 3, 1))
        self.assertEqual(self.withheld(*forms), "$76.15")
        self.assertEqual(self.withheld(*forms, day=date(2026, 2, 20)), "$156.15")
        # entries on the form that was replaced do not carry over
        self.assertEqual(self.withheld(*forms, self.w4("w4_extra", self.usd(50))), "$76.15")

    def test_new_form_replaces_old(self):
        old = self.w4("old_w4", Symbol("married"), date(2019, 1, 1))
        self.assertEqual(self.withheld(old, self.new()), "$156.15")

    def test_married_at_single_rate(self):
        # 52,000 - 4,300 = 47,700;  1,240 + 12% of 27,800 = 4,576;  / 26 = 176;  plus 5
        self.assertEqual(self.withheld(
            self.w4("old_w4", Symbol("married_at_single_rate"), date(2019, 1, 1)),
            self.w4("old_w4_allowances", Fraction(1), date(2019, 1, 1)),
            self.w4("old_w4_extra", self.usd(5), date(2019, 1, 1))), "$181.00")

    def test_exempt(self):
        self.assertIsNone(self.withheld(self.new(), self.w4("w4_exempt")))

    def test_other_years_are_a_gap_and_not_zero(self):
        self.assertEqual(self.withheld(day=date(2027, 3, 5)), {"gap"})

    def test_unknown_pay_period_is_a_gap(self):
        self.assertEqual(self.withheld(frequency="fortnightly"), {"gap"})

    def test_a_later_form_takes_effect_by_the_30th_day(self):       # 31.3402(f)(3)-1(b)
        forms = (self.new(), self.new("joint", date(2026, 4, 1)),
                 self.w4("w4_furnished", date(2026, 1, 20), date(2026, 4, 1)))
        self.assertEqual(self.withheld(*forms), "$76.15")       # in effect from 19 February

    def test_exemption_lapses_after_15_february(self):              # 31.3402(f)(4)-1(b)
        claim = (self.new(at=date(2025, 6, 1)), self.w4("w4_exempt", at=date(2025, 6, 1)))
        self.assertIsNone(self.withheld(*claim, day=date(2026, 2, 13)))
        self.assertEqual(self.withheld(*claim, day=date(2026, 2, 27)), "$156.15")

    def supplemental(self, amount, *more, day=DAY):
        bonus = event("supplemental", Symbol("firm"), Symbol("w"), day, Symbol("bonus"),
                      value=Money(Fraction(amount)))
        return self.withheld(self.new(), bonus, *more, wage=2000 + amount, day=day, pred="withheld")

    def test_supplemental_aggregated(self):                         # 31.3402(g)-1(a)(6)
        # 3,000 every two weeks: 78,000 - 8,600 = 69,400; 5,800 + 22% of 11,500 = 8,330; / 26
        self.assertEqual(self.supplemental(1000), "$320.38")

    def test_supplemental_at_the_flat_rate(self):                   # (a)(7)
        elect = (event("flat_rate_elected", Symbol("firm"), Fraction(2026)),
                 event("regular_withheld", Symbol("firm"), Symbol("w"), Fraction(2026)))
        self.assertEqual(self.supplemental(1000, *elect), "$376.15")     # 156.15 + 220
        self.assertEqual(self.supplemental(1000, *elect[:1]), "$320.38")  # nothing withheld before

    def test_over_a_million(self):                                  # (a)(2): 37% on the excess
        elect = (event("flat_rate_elected", Symbol("firm"), Fraction(2026)),
                 event("regular_withheld", Symbol("firm"), Symbol("w"), Fraction(2026)))
        self.assertEqual(self.supplemental(1_000_100, *elect), "$220,193.15")   # 156.15 + 220,000 + 37

    def test_excluded_from_wages(self):                             # 3401(a)(12)
        excluded = event("income_tax_excluded", Symbol("firm"), Symbol("w"), DAY, Symbol("k"),
                         Symbol("elective_deferral"), value=Money(Fraction(200)))
        # 1,800: 46,800 - 8,600 = 38,200; 1,240 + 12% of 18,300 = 3,436; / 26
        self.assertEqual(self.withheld(excluded), "$132.15")

    def test_other_methods_are_an_open_issue(self):
        self.assertEqual(self.withheld(event("withholding_method", Symbol("firm"), Symbol("w"),
                                             value=Symbol("wage_bracket"), by="firm")), {"gap"})

    def test_nonresident_alien_in_the_publication(self):
        # Page 7: $31, by the bracket table. $526.90 * 52 - 4,300 = 23,098.80;
        # 1,240 + 12% of 3,198.80 = 1,623.856;  / 52 = 31.23
        alien = dataclasses.replace(event("alien", Symbol("w"), Fraction(2026), by="self"),
                                    attested=((Symbol("w"), ""),))      # and so, never present, a nonresident alien
        old = (self.w4("old_w4", Symbol("single"), date(2019, 1, 1)),
               self.w4("old_w4_allowances", Fraction(1), date(2019, 1, 1)))
        self.assertEqual(self.withheld(alien, *old, wage=300, frequency="weekly"), "$31.23")
        india = dataclasses.replace(
            event("student_from_india", Symbol("w"), Fraction(2026), by="self"),
            attested=((Symbol("w"), ""),))
        # 15,600 - 4,300 = 11,300;  10% of 3,800 = 380;  / 52
        self.assertEqual(self.withheld(alien, india, *old, wage=300, frequency="weekly"), "$7.31")


if __name__ == "__main__":
    cells, wrong = score(read_rows())
    print(f"{cells - len(wrong)} of {cells} published amounts agree")
    by = {}
    for row, i, want, got in wrong:
        by.setdefault((row["form"], row["frequency"], row["marital"]), []).append(
            (row["at_least"], row["less_than"], i, want, got))
    for k, v in by.items():
        print(k, len(v), v[:8])
    points, worst = score_manual()
    print(f"section 4: {points} points, the worst off by {float(worst):.3f}, "
          f"{'within' if worst <= TOLERANCE else 'OUTSIDE'} {float(TOLERANCE):.2f}")
