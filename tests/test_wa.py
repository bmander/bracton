"""Washington payroll law: paid leave and WA Cares premiums, the minimum wage, and overtime."""

import tempfile
import unittest
from pathlib import Path

from bracton import lang
from bracton.engine import Model
from bracton.values import show
from tests.test_bracton import ROOT

TERMS = ROOT / "cases" / "wa" / "terms.brac"
HIRED = """event employs(acme, bo) on 2026-01-05 attested by acme
event works_in_washington(acme, bo) on 2026-01-05 attested by acme
"""


def model(events, use=TERMS):
    with tempfile.TemporaryDirectory() as d:
        path = Path(d) / "l.brac"
        path.write_text(f'ledger l\nuse "{use}"\n' + events)
        return Model(lang.load(path))


def value(m, pred, *args):
    cell = m.cell(pred, tuple(lang.ground_term(lang.parse_factor(lang.Tokens(a, "t", ground=True)), "t")
                              for a in args))
    if cell is None or not cell.holding:
        return None                     # nothing holds: every rule for it failed
    return show(cell.winner.value) if cell.winner else "undecided"


def hourly(rate="$40", hours=45, week="2026-03-02", extra=""):
    return (HIRED + "event agreed_nonexempt(acme, bo) on 2026-01-05 attested by acme\n"
            f"event agreed_rate(acme, bo) = {rate} on 2026-01-05 attested by acme\n"
            f"event hours(acme, bo, {week}) = {hours} on 2026-03-08 attested by acme\n" + extra)


class PaidLeave(unittest.TestCase):
    def test_a_paycheck(self):
        m = model(hourly())                      # $1,800 and $100 of federal overtime
        self.assertEqual(value(m, "pfml_premium", "acme", "bo", "2026-03-02"), "$21.47")
        self.assertEqual(value(m, "withheld", "acme", "bo", "2026-03-02", "pfml"), "$15.34")
        self.assertEqual(value(m, "employer_tax", "acme", "bo", "2026-03-02", "pfml"), "$6.13")
        self.assertEqual(value(m, "owes", "acme", "esd", "premiums", "2026-04-30"), "$32.49")

    def test_a_small_employer_pays_no_employer_portion(self):
        m = model(hourly(extra="event pfml_size(acme, 2026) = 12 on 2025-09-30 attested by esd\n"))
        self.assertEqual(value(m, "employer_tax", "acme", "bo", "2026-03-02", "pfml"), "$0.00")
        self.assertEqual(value(m, "owes", "acme", "esd", "premiums", "2026-04-30"), "$26.36")

    def test_an_employer_paying_half_the_employee_share(self):
        m = model(hourly(extra="event pfml_covers(acme, bo, 2026) = 0.5 on 2026-01-05 attested by acme\n"))
        self.assertEqual(value(m, "withheld", "acme", "bo", "2026-03-02", "pfml"), "$7.67")
        self.assertEqual(value(m, "employer_tax", "acme", "bo", "2026-03-02", "pfml"), "$13.80")

    def test_the_cap(self):
        # $5,000 an hour for 40 hours: $200,000 in the first week, over the $184,500 base.
        m = model(hourly(rate="$5,000", hours=40))
        self.assertEqual(value(m, "pfml_wages", "acme", "bo", "2026-03-02"), "$184,500.00")
        self.assertEqual(value(m, "pfml_premium", "acme", "bo", "2026-03-02"), "$2,084.85")
        self.assertEqual(value(m, "ltss_premium", "acme", "bo", "2026-03-02"), "$1,160.00")  # no cap

    def test_kinds_of_pay(self):
        def out(kind):
            return model(hourly(hours=40, extra=f"event excluded_pay(acme, bo, 2026-03-02, x, {kind}) = $100 "
                                                "on 2026-03-08 attested by acme\n"))
        self.assertEqual(value(out("retirement_plan"), "premium_wages", "acme", "bo", "2026-03-13", "2026-03-02"),
                         "$1,500.00")
        self.assertEqual(value(out("meals_or_lodging"), "premium_wages", "acme", "bo", "2026-03-13", "2026-03-02"),
                         "$1,600.00")
        self.assertEqual(value(out("cafeteria_plan"), "premium_wages", "acme", "bo", "2026-03-13", "2026-03-02"),
                         "undecided")

    def test_quarters(self):
        m = model(hourly(week="2026-09-28"))     # paid on 9 October: the fourth quarter
        self.assertIsNotNone(m.cell("owes", tuple(lang.Symbol(x) for x in ("acme", "esd", "premiums"))
                                    + (lang.date(2027, 1, 31),)))

    def test_a_year_not_listed(self):
        m = model(hourly(week="2028-03-06"))
        self.assertEqual(value(m, "pfml_premium", "acme", "bo", "2028-03-06"), "undecided")


class Cares(unittest.TestCase):
    def test_exemption_shown(self):
        m = model(hourly(extra="event ltss_exemption_shown(acme, bo) = 2026-03-01 on 2026-03-01 attested by bo\n"))
        self.assertIsNone(value(m, "withheld", "acme", "bo", "2026-03-02", "wa_cares"))
        m = model(hourly(extra="event ltss_exemption_shown(acme, bo) = 2026-03-20 on 2026-03-20 attested by bo\n"))
        self.assertEqual(value(m, "withheld", "acme", "bo", "2026-03-02", "wa_cares"), "$11.02")

    def test_temporary_visa_and_opting_in(self):
        visa = "event temporary_worker_visa(acme, bo) on 2026-01-05 attested by bo\n"
        self.assertIsNone(value(model(hourly(extra=visa)), "withheld", "acme", "bo", "2026-03-02", "wa_cares"))
        # Asking starts premiums in the next quarter, or at once for a new employee.
        opted = visa + "event ltss_participates(acme, bo) = 2025-12-01 on 2025-12-01 attested by bo\n"
        self.assertEqual(value(model(hourly(extra=opted)), "withheld", "acme", "bo", "2026-03-02", "wa_cares"),
                         "$11.02")
        late = visa + "event ltss_participates(acme, bo) = 2026-02-01 on 2026-02-01 attested by bo\n"
        self.assertIsNone(value(model(hourly(extra=late)), "withheld", "acme", "bo", "2026-03-02", "wa_cares"))
        new = late + "event hired(acme, bo) = 2026-02-01 on 2026-02-01 attested by acme\n"
        self.assertEqual(value(model(hourly(extra=new)), "withheld", "acme", "bo", "2026-03-02", "wa_cares"),
                         "$11.02")

    def test_not_before_july_2023(self):
        self.assertIsNone(value(model(hourly(week="2023-03-06")), "ltss_premium", "acme", "bo", "2023-03-06"))


SALARIED = HIRED + """event weekly_salary(acme, bo) = $1,200 on 2026-01-05 attested by acme
event salary_basis(acme, bo) = $1,200 on 2026-01-05 attested by acme
event salary_for(acme, bo) = 50 on 2026-01-05 attested by acme
event hours(acme, bo, 2026-03-02) = 50 on 2026-03-08 attested by acme
answer exempt_capacity(acme, bo, executive) is yes on 2026-01-05 by owner for acme because "runs the shop"
"""


class Overtime(unittest.TestCase):
    def test_threshold(self):
        m = model(SALARIED)
        self.assertEqual(value(m, "wa_salary_threshold", "acme", "2026-03-02"), "$1,541.70")

    def test_exempt_federally_but_not_here(self):
        m = model(SALARIED + 'answer wa_exempt_capacity(acme, bo, owner_executive) is no on 2026-01-05 '
                             'by owner for acme because "owns none of it"\n'
                             'answer wa_exempt_capacity(acme, bo, outside_salesperson) is no on 2026-01-05 '
                             'by owner for acme because "works in the shop"\n')
        self.assertEqual(value(m, "premium", "acme", "bo", "2026-03-02"), None)
        # $1,200 for 50 hours: $24 an hour, half of it for the ten hours over forty.
        self.assertEqual(value(m, "earned", "acme", "bo", "2026-03-02", "wa_overtime"), "$120.00")

    def test_asked_only_what_could_exempt(self):
        # Below the threshold, and neither an owner nor told of being an outside salesperson.
        self.assertEqual(model(SALARIED).open_issues(), [])
        owner = SALARIED + "event equity_share(acme, bo) = 25% on 2026-01-05 attested by acme\n"
        asked = {(i.pred, tuple(map(show, i.args))) for i in model(owner).open_issues()}
        self.assertEqual(asked, {("wa_exempt_capacity", ("acme", "bo", "owner_executive"))})

    def test_above_the_threshold(self):
        m = model(SALARIED.replace("$1,200", "$1,600"))
        asked = {tuple(map(show, i.args))[2] for i in m.open_issues() if i.pred == "wa_exempt_capacity"}
        self.assertEqual(asked, {"executive", "administrative", "professional", "computer_professional"})

    def test_computer_professional_by_the_hour(self):
        events = HIRED + """event agreed_rate(acme, bo) = $40 on 2026-01-05 attested by acme
event hourly_rate_of(acme, bo) = $40 on 2026-01-05 attested by acme
event hours(acme, bo, 2026-03-02) = 45 on 2026-03-08 attested by acme
answer exempt_capacity(acme, bo, computer_employee) is yes on 2026-01-05 by owner for acme because "writes software"
"""
        m = model(events)
        self.assertEqual(value(m, "wa_computer_hourly", "acme", "2026-03-02"), "$59.955")
        self.assertEqual(value(m, "earned", "acme", "bo", "2026-03-02", "wa_overtime"), "$100.00")

    def test_nothing_added_when_federal_law_pays(self):
        m = model(hourly())
        self.assertIsNone(value(m, "earned", "acme", "bo", "2026-03-02", "wa_overtime"))
        self.assertEqual([i for i in m.open_issues()], [])


class MinimumWage(unittest.TestCase):
    PERIOD = HIRED + """event wa_hours(acme, bo, 2026-03-01) = 80 on 2026-03-15 attested by acme
event wages_due(acme, bo, 2026-03-01) = 2026-03-20 on 2026-03-15 attested by acme
"""

    def test_shortfall(self):
        m = model(self.PERIOD + "event wages_for(acme, bo, 2026-03-01) = $1,300 on 2026-03-15 attested by acme\n")
        self.assertEqual(value(m, "owes", "acme", "bo", "state_minimum_wage", "2026-03-01"), "$70.40")
        m = model(self.PERIOD + "event wages_for(acme, bo, 2026-03-01) = $1,400 on 2026-03-15 attested by acme\n")
        self.assertIsNone(value(m, "owes", "acme", "bo", "state_minimum_wage", "2026-03-01"))

    def test_with_seattle(self):
        seattle = ROOT / "rules" / "seattle_wage.brac"
        base = self.PERIOD.replace("event employs(acme, bo) on 2026-01-05 attested by acme\n", "")
        base += "event wages_for(acme, bo, 2026-03-01) = $1,300 on 2026-03-15 attested by acme\n"
        all_here = base + "event seattle_hours(acme, bo, 2026-03-01) = 80 on 2026-03-15 attested by acme\n"
        m = model(all_here, use=seattle)
        self.assertIsNone(value(m, "owes", "acme", "bo", "state_minimum_wage", "2026-03-01"))
        self.assertEqual(value(m, "owes", "acme", "bo", "minimum_wage", "2026-03-01"), "$404.00")
        partly = base + "event seattle_hours(acme, bo, 2026-03-01) = 30 on 2026-03-15 attested by acme\n"
        m = model(partly, use=seattle)
        self.assertEqual(value(m, "state_shortfall", "acme", "bo", "2026-03-01"), "undecided")


if __name__ == "__main__":
    unittest.main()
