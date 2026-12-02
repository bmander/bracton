"""Seattle's taxes against the worked examples in the Director's Rules, and by hand beyond them."""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from bracton import cli, lang
from bracton.engine import Model
from bracton.proof import verify
from bracton.values import show

ROOT = Path(__file__).resolve().parent.parent
CASES = ROOT / "cases" / "seattle"
# The City figures tax on 40 percent for 770 hours of 1,920, where example 28 of the same rule uses
# 46.875 percent for 900. No one way of rounding does both.
KNOWN_DIFFERENCES = {"5-981-10"}


class Examples(unittest.TestCase):
    def test_all(self):
        paths = sorted(CASES.glob("*.brac"))
        self.assertEqual(len(paths), 66)
        differ = {p.stem for p in paths if cli.run_case(p)}
        self.assertEqual(differ, KNOWN_DIFFERENCES)

    def test_files_are_what_the_tool_writes(self):
        with tempfile.TemporaryDirectory() as d:
            subprocess.run([sys.executable, "-I", ROOT / "tools" / "seattle_cases.py", d], check=True)
            self.assertEqual({p.name: p.read_text() for p in Path(d).iterdir()},
                             {p.name: p.read_text() for p in CASES.iterdir()})


class Files(unittest.TestCase):
    RULES = ("seattle-payroll", "seattle-housing", "seattle-bo")

    def model(self, events):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "l.brac"
            path.write_text("ledger l\n" + "".join(f'use "{ROOT}/rules/{r}.brac"\n'
                                                   for r in self.RULES) + events)
            m = Model(lang.load(path))
        self.assertEqual(m.warnings, [])
        return m

    def value(self, m, text):
        """What is concluded for p(args), as text; None for nothing; the issues if undecided."""
        pred, _, rest = text.partition("(")
        args = [a.strip() for a in rest.rstrip(")").split(",")]
        for key, cell in m.cells(pred).items():
            if [show(k) for k in key] == args and cell.holding:
                if cell.winner is None:
                    return {i.kind for i in cell.issues}
                verify(m, cell.winner)
                return show(cell.winner.value)
        return None

    def ev(self, text, by="co"):
        return f"event {text} on 2026-12-31 attested by {by}\n"

    def person(self, w, amount, year=2026, kind="salary"):
        return (self.ev(f"payment(co, {w}, {year}, 4, pay, {kind}) = ${amount}")
                + self.ev(f"duties_at(co, {w}, {year}, hq) = 100%"))

    def base(self, year=2026, prior=20000000):
        return (self.ev("business_location(co, hq) = seattle")
                + self.ev(f"reported_payroll(co, {year - 1}) = ${prior}"))

    def pet(self, m, year=2026):
        return self.value(m, f"owes(co, seattle, payroll_expense_tax, {year})")


class Payroll(Files):
    def test_cliff(self):
        # 0.746% of the whole at the floor, and nothing a dollar below it
        self.assertEqual(self.pet(self.model(self.base() + self.person("a", 194452))), "$1,450.61")
        self.assertIsNone(self.pet(self.model(self.base() + self.person("a", 194451))))

    def test_threshold(self):
        for prior, want in ((9074409, "$1,492.00"), (9074408, None)):
            m = self.model(self.base(prior=prior) + self.person("a", 200000))
            self.assertEqual(self.pet(m), want)

    def test_unlisted_kind_is_undecided(self):
        m = self.model(self.base() + self.person("a", 500000, kind="crypto"))
        self.assertEqual(self.pet(m), {"gap"})

    def test_unrecorded_place_is_undecided(self):
        m = self.model(self.base() + self.ev("payment(co, a, 2026, 4, pay, salary) = $500000"))
        self.assertEqual(self.pet(m), {"gap"})

    def test_year_without_thresholds_is_undecided(self):
        m = self.model(self.base(2031) + self.person("a", 500000, year=2031))
        self.assertEqual(self.pet(m, 2031), {"gap"})

    def test_stipend_turns_on_a_judgment(self):
        events = (self.base() + self.person("a", 190000)
                  + self.ev("payment(co, a, 2026, 2, phone, stipend) = $6000"))
        self.assertEqual(self.pet(self.model(events)), {"judgment"})
        for answer, want in (("yes", None), ("no", "$1,462.16")):       # 0.746% of 196,000
            m = self.model(events + f"answer covers_job_cost(co, a, phone) is {answer} "
                                    'on 2026-12-31 by cfo for co because "x"\n')
            self.assertEqual(self.pet(m), want)

    def test_draws_are_limited_by_net_income(self):
        m = self.model(self.base() + self.person("a", 900000, kind="draw")
                       + self.ev("net_income(co, a, 2026) = $300000"))
        self.assertEqual(self.value(m, "compensation(co, a, 2026, 4)"), "$300,000.00")

    def test_half_in_each_of_two_cities(self):
        m = self.model(self.base() + self.ev("payment(co, a, 2026, 4, pay, salary) = $500000")
                       + self.ev("service_in(co, a, 2026, seattle) = 50%")
                       + self.ev("service_in(co, a, 2026, kent) = 50%"))
        self.assertEqual(self.value(m, "in_seattle(co, a, 2026, payroll)"), "1")

    def test_methods_are_elected_for_each_tax(self):
        m = self.model(self.base() + self.person("a", 2000000)
                       + self.ev("elects_hours(co, housing, 2026)")
                       + self.ev("hours_in_seattle(co, a, 2026) = 480")
                       + self.ev("full_time(co, a, 2026)"))
        self.assertEqual(self.value(m, "in_seattle(co, a, 2026, payroll)"), "1")
        self.assertEqual(self.value(m, "in_seattle(co, a, 2026, housing)"), "0.25")

    def test_healthcare_range_was_not_adjusted_before_2024(self):
        # 410,000 is in the first level for 2022 but above the deduction's 400,000: 0.7%
        for amount, want in ((399999, None), (410000, "$2,870.00")):
            m = self.model(self.base(2022) + self.person("a", amount, year=2022)
                           + self.ev("healthcare_claimed(co, 2022)")
                           + 'answer nonprofit_healthcare(co, 2022) is yes on 2026-12-31 '
                             'by cfo for co because "x"\n')
            self.assertEqual(self.pet(m, 2022), want)

    def test_wholly_preempted_is_a_judgment(self):
        events = self.base() + self.person("a", 200000) + self.ev("preemption_claimed(co, 2026)")
        self.assertEqual(self.pet(self.model(events)), {"judgment"})
        m = self.model(events + 'answer preempted(co, 2026) is yes on 2026-12-31 by cfo for co '
                                'because "an insurer"\n')
        self.assertIsNone(self.pet(m))


    def test_methods_must_match_for_the_exemption(self):    # 5.38.025.D
        events = (self.ev("business_location(co, hq) = seattle") + self.person("a", 200000)
                  + self.person("b", 10000000, year=2025) + self.ev("elects_hours(co, payroll, 2026)")
                  + self.ev("only_in_seattle(co, a, 2026)"))
        self.assertEqual(self.pet(self.model(events)), {"gap"})

    def test_temporary_workers_from_an_agency(self):        # 5.38.050.D against example 32
        events = (self.base() + self.person("a", 200000)
                  + self.ev("engaged_from_agency(co, t, 2026) = temps"))
        self.assertEqual(self.pet(self.model(events)), {"gap"})


class Housing(Files):
    def test_before_2025(self):
        m = self.model(self.base(2024) + self.person("a", 3000000, year=2024))
        self.assertEqual([k for k, c in m.obligations() if show(k[2]) == "social_housing_tax"], [])

    def test_preempted(self):
        m = self.model(self.base() + self.person("a", 3000000)
                       + self.ev("preemption_claimed(co, 2026)")
                       + 'answer preempted(co, 2026) is yes on 2026-12-31 by cfo for co because "x"\n')
        self.assertEqual(m.obligations(), [])


class BusinessTax(Files):
    def gross(self, *rows):
        return "".join(self.ev(f"gross_income(co, 2026, {q}, {c}) = ${a}") for q, c, a in rows)

    def tax(self, events):
        return self.value(self.model(events), "owes(co, seattle, business_license_tax, 2026)")

    def test_highest_rate_first(self):
        # 1.5M of service all deducted; 0.5M of retail's 1.5M
        self.assertEqual(self.tax(self.gross((4, "service", 1500000), (4, "retailing", 1500000))),
                         "$3,420.00")

    def test_exactly_at_the_threshold(self):
        self.assertIsNone(self.tax(self.gross((4, "service", 2000000))))

    def test_quarterly_takes_the_earliest_quarter_first(self):
        rows = self.gross((1, "retailing", 2000000), (2, "service", 2000000))
        self.assertEqual(self.tax(rows), "$6,840.00")       # by the year: service all deducted
        self.assertEqual(self.tax(rows + self.ev("files_quarterly(co, 2026)")), "$13,160.00")

    def test_the_taxpayer_may_choose(self):         # 5.45.100.W
        rows = self.gross((4, "service", 1500000), (4, "retailing", 1500000))
        chosen = self.ev("deduction_chosen(co, 2026, 4, retailing) = $1500000") + self.ev(
            "deduction_chosen(co, 2026, 4, service) = $500000")
        self.assertEqual(self.tax(rows + chosen), "$6,580.00")     # what is left: 1M of service

    def test_whether_the_threshold_counts_the_deduction(self):      # 5.55.040.D.1
        rows = self.gross((4, "service", 3000000)) + self.ev("contests_threshold(co, 2026)")
        self.assertEqual(self.tax(rows), {"judgment"})
        ruled = 'answer all_deductions(co, 2026) is {} on 2026-12-31 by examiner for hearing_examiner because "x"\n'
        self.assertIsNone(self.tax(rows + ruled.format("yes")))
        self.assertEqual(self.tax(rows + ruled.format("no")), "$6,580.00")

    def test_annual_return_due_april_15(self):      # 5.55.040.A, RCW 82.32.045(3)
        m = self.model(self.gross((4, "service", 3000000)))
        self.assertEqual([str(k[3]) for k, c in m.obligations()], ["2026"])
        self.assertEqual(str(m.obligations()[0][1].winner.due), "2027-04-15")

    def test_unlisted_class_is_undecided(self):
        self.assertEqual(self.tax(self.gross((4, "wizardry", 9000000))), {"gap"})


if __name__ == "__main__":
    unittest.main()
