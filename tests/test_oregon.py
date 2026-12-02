"""Oregon withholding against the tables of 150-206-430 (2026).

The rules are the computer formula of 150-206-436, and were frozen before the tables were opened.
The tables do not follow the formula. What they do was worked out afterwards, from the
differences, and is the list in `Tables` below; so that all the amounts come out with these
adjustments is a description of the tables, and not evidence that the rules are right."""

import csv
import dataclasses
import unittest
from datetime import date
from fractions import Fraction

from bracton import lang
from bracton.engine import Model
from bracton.lang import Atom, Lit
from bracton.proof import verify
from bracton.values import Money, Symbol, round_half_up

from .test_withholding import DAY, ROOT, event

TABLES = ROOT / "cases" / "oregon-2026.csv"
PERIODS = {"monthly": 12, "semimonthly": 24, "biweekly": 26, "weekly": 52, "daily": 260}
OLD = date(2019, 1, 1)
FIRM = Symbol("firm")
# (status, allowances); 3 to 14 are one column for single or married.
COLUMNS = [("single", n) for n in range(3)] + [("married", n) for n in range(3)] \
    + [("either", n) for n in range(3, 15)]


@dataclasses.dataclass(frozen=True)
class Tables:
    """How the published tables part from the formula and from the federal rules."""
    no_leading_credit: bool = False     # below $50,000 the formula starts "263 +"; the tables don't
    single_base: bool = False           # federal base for married at 12% is $1,240, not $2,480
    last_row_bottom: bool = False       # the short last row uses its bottom, but not biweekly
    ties_down: bool = False             # exactly 50 cents is dropped


AS_WRITTEN = Tables()
AS_PRINTED = Tables(True, True, True, True)


def program_for(tables):
    program = lang.load(ROOT / "cases" / "oregon_wages.brac")
    rules = []
    for r in program.rules:
        if tables.no_leading_credit and r.label == "oregon/low":
            *front, base = r.head.args
            args = (*front, Lit(Money(base.value.amount - 263)))
            r = dataclasses.replace(r, head=Atom(r.head.pred, args, r.head.value),
                                    key=Atom(r.head.pred, args))
        if tables.single_base and r.label == "fit/p12-standard-joint" \
                and r.head.args[-1] == Lit(Money(Fraction(2480))):
            args = (*r.head.args[:-1], Lit(Money(Fraction(1240))))
            r = dataclasses.replace(r, head=Atom(r.head.pred, args, r.head.value),
                                    key=Atom(r.head.pred, args))
        rules.append(r)
    return dataclasses.replace(program, rules=rules)


def old_form(w, status, n):
    return [event("old_w4", FIRM, w, OLD, value=Symbol(status)),
            event("old_w4_allowances", FIRM, w, OLD, value=Fraction(n))]


def new_form(w, status, n):
    return [event("w4", FIRM, w, date(2026, 1, 1),
                  value=Symbol("joint" if status == "married" else "single"))]


def rounded(exact, tables):
    if tables.ties_down and exact % 1 == Fraction(1, 2):
        return int(exact)
    return round_half_up(exact)


def row_model(program, row, either, federal, tables, last):
    """One worker for each column, at the middle of the range (or where the tables have it)."""
    low, high = Fraction(row["at_least"]), Fraction(row["less_than"])
    bottom = tables.last_row_bottom and last and row["frequency"] != "biweekly"
    wage = Money(low if bottom else (low + high) / 2)
    events = []
    for i, (status, n) in enumerate(COLUMNS):
        w = Symbol(f"w{i}")
        status = either if status == "either" else status
        events += [event("wages_paid", FIRM, w, DAY, value=wage),
                   event("paid_every", FIRM, w, value=Symbol(row["frequency"])),
                   event("works_in_oregon", FIRM, w),
                   event("or_w4", FIRM, w, date(2026, 1, 1), value=Symbol(status)),
                   event("or_w4_allowances", FIRM, w, date(2026, 1, 1), value=Fraction(n)),
                   *federal(w, status, n)]
    m = Model(dataclasses.replace(program, events=events))
    assert not m.warnings, m.warnings
    out = []
    for i, _ in enumerate(COLUMNS):
        args = (FIRM, Symbol(f"w{i}"), DAY)
        tax = m.cell("or_tax", args).winner
        verify(m, tax)
        exact = tax.value.amount / PERIODS[row["frequency"]]
        out.append(rounded(exact, tables))
    return out


def read_rows():
    with TABLES.open() as f:
        return list(csv.DictReader(f))


def score(tables, either="married", federal=old_form, every=1):
    rows = read_rows()
    last = {r["frequency"]: r for r in rows}
    chosen = [r for n, r in enumerate(rows) if n % every == 0 or r is last[r["frequency"]]]
    program = program_for(tables)
    cells, wrong = 0, []
    for row in chosen:
        got = row_model(program, row, either, federal, tables, row is last[row["frequency"]])
        for i, (mine, want) in enumerate(zip(got, row["amounts"].split(), strict=True)):
            cells += 1
            if mine != int(want):
                wrong.append((row, i, int(want), mine))
    return cells, wrong


class Published(unittest.TestCase):
    """Part of the tables. `python3 -m tests.test_oregon` does all of them."""

    def test_tables_differ_from_the_formula(self):
        """If this fails because they agree, the state has mended one or the other."""
        cells, wrong = score(AS_WRITTEN, every=20)
        self.assertGreater(len(wrong), cells // 4)

    def test_tables_as_described(self):
        cells, wrong = score(AS_PRINTED, every=8)
        self.assertGreater(cells, 500)
        for row, i, want, mine in wrong:        # unexplained: some daily amounts, and ties
            self.assertLessEqual(abs(want - mine), 1)
        self.assertLess(len(wrong), 10)


class Formula(unittest.TestCase):
    """Worked by hand from 150-206-436. Paid monthly; federal tax given, so as to be exact."""

    def result(self, wage, *events, federal=0, day=DAY, frequency="monthly", pred="or_withholding"):
        w = Symbol("w")
        events = [event("wages_paid", FIRM, w, day, value=Money(Fraction(wage))),
                  event("paid_every", FIRM, w, value=Symbol(frequency)),
                  event("works_in_oregon", FIRM, w),
                  event("federal_given", FIRM, w, day, value=Money(Fraction(federal)), by="firm"),
                  *events]
        m = Model(dataclasses.replace(lang.load(ROOT / "cases" / "oregon_wages.brac"),
                                      events=events))
        self.assertEqual(m.warnings, [])
        cell = m.cell(pred, (FIRM, w, day))
        if cell is None or not cell.holding:
            return None
        if cell.winner is None:
            return {i.kind for i in cell.issues}
        verify(m, cell.winner)
        return str(cell.winner.value)

    def form(self, status, allowances=0, at=date(2026, 1, 1)):
        w = Symbol("w")
        return [event("or_w4", FIRM, w, at, value=Symbol(status)),
                event("or_w4_allowances", FIRM, w, at, value=Fraction(allowances))]

    def test_example_1_by_the_month(self):
        # $1,788.875 / 12. A twelfth of $25,000 is not a whole number of cents, so a nearby wage:
        # 2,100 * 12 = 25,200; less 1,200 and 2,910 = 21,090; the same base
        self.assertEqual(self.result(2100, *self.form("single"), federal=100), "$149.07")

    def test_no_statement_is_eight_percent(self):
        self.assertEqual(self.result(2100), "$168.00")

    def test_allowances(self):
        # 1,788.875 - 2 * 263 = 1,262.875; / 12
        self.assertEqual(self.result(2100, *self.form("single", 2), federal=100), "$105.24")

    def test_three_allowances_use_the_married_column(self):
        # 25,200 - 1,200 - 5,820 = 18,180;  695 + 6.75% of 9,080 = 1,307.90;  - 789 = 518.90;  / 12
        self.assertEqual(self.result(2100, *self.form("single", 3), federal=100), "$43.24")

    def test_never_below_zero(self):
        self.assertEqual(self.result(500, *self.form("single", 5)), "$0.00")

    def test_the_upper_formula_drops_the_leading_credit(self):
        # 60,000 - 4,800 - 2,910 = 52,290;  678 + 8.75% of 40,890 = 4,255.875;  / 12
        self.assertEqual(self.result(5000, *self.form("single"), federal=400), "$354.66")

    def test_exactly_50_000_is_the_upper_formula(self):
        self.assertEqual(self.result(25000, *self.form("single"), frequency="semiannually",
                                     pred="or_band"), "high")

    def test_federal_cap(self):
        # 120,000, 10,000 of it federal: 8,750 counts.  108,340;  678 + 8.75% of 96,940 = 9,160.25
        self.assertEqual(self.result(10000, *self.form("single"), federal=Fraction(10000, 12)),
                         "$763.35")

    def test_phase_out_and_no_allowances(self):
        # example 3's wage, 132,000: the cap is 5,250 and the four allowances count for nothing.
        for pred, want in (("or_cap", "$5,250.00"), ("or_allowances", "0")):
            self.assertEqual(self.result(11000, *self.form("single", 4), federal=1758, pred=pred),
                             want)

    def test_single_with_three_keeps_the_single_phase_out(self):
        self.assertEqual(self.result(11000, *self.form("single", 3), pred="or_cap"), "$5,250.00")
        self.assertEqual(self.result(11000, *self.form("married", 3), pred="or_cap"), "$8,750.00")

    def test_top_row(self):
        # 180,000: cap 0.  177,090;  10,618 + 9.9% of 52,090 = 15,774.91;  / 12
        self.assertEqual(self.result(15000, *self.form("single"), federal=3000), "$1,314.58")

    def test_exemption_and_its_lapse(self):
        claim = [*self.form("single", at=date(2025, 6, 1)),
                 event("or_w4_exempt", FIRM, Symbol("w"), date(2025, 6, 1))]
        self.assertIsNone(self.result(2100, *claim, day=date(2026, 2, 15)))
        self.assertEqual(self.result(2100, *claim, day=date(2026, 2, 16)), "$168.00")
        renewed = [*claim, *self.form("single", at=date(2026, 2, 20)),
                   event("or_w4_exempt", FIRM, Symbol("w"), date(2026, 2, 20))]
        self.assertIsNone(self.result(2100, *renewed))

    def test_extra(self):
        extra = event("or_w4_extra", FIRM, Symbol("w"), date(2026, 1, 1), value=Money(Fraction(25)))
        self.assertEqual(self.result(2100, *self.form("single"), extra, federal=100), "$174.07")

    def test_not_wages(self):                   # ORS 316.162(2)
        w = Symbol("w")
        kind = event("not_oregon_wages", FIRM, w, value=Symbol("domestic_service"))
        self.assertIsNone(self.result(2100, kind))
        self.assertIsNone(self.result(2100, kind, *self.form("single"), federal=100))

    def test_tables_are_an_open_issue(self):
        method = event("oregon_method", FIRM, value=Symbol("tables"))
        self.assertEqual(self.result(2100, *self.form("single"), method, federal=100), {"gap"})

    def test_other_years_are_a_gap(self):
        self.assertEqual(self.result(2100, *self.form("single"), day=date(2027, 3, 5)), {"gap"})


if __name__ == "__main__":
    print("the formula as written, 3 or more allowances taken as single or as married:")
    for either in ("single", "married"):
        for federal in (old_form, new_form):
            cells, wrong = score(AS_WRITTEN, either, federal)
            print(f"  {either}, federal {federal.__name__}: {cells - len(wrong)} of {cells} agree")
    cells, wrong = score(Tables(no_leading_credit=True))
    print(f"without the leading credit: {cells - len(wrong)} of {cells}")
    cells, wrong = score(AS_PRINTED)
    print(f"with every adjustment: {cells - len(wrong)} of {cells}")
    for row, i, want, mine in wrong[:20]:
        print("   ", row["frequency"], row["at_least"], COLUMNS[i], want, mine)
