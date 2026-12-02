"""Seattle's labor standards: against cases written from the City's Q&As by somebody who had not
seen the rules, and by hand against the ordinances where those do not reach."""

import tempfile
import unittest
from pathlib import Path

from bracton import cli, lang
from bracton.engine import Model
from bracton.proof import verify
from bracton.values import show

ROOT = Path(__file__).resolve().parent.parent
CASES = ROOT / "cases" / "seattle-labor"

KNOWN_DIFFERENCES = {
    # 14.16.015.B.1 counts the year's earlier hours; the Q&A does not say, and the case counts from 241.
    "psst-c13-occasional-300",
    # 14.16.025.F: the 90th day after the commencement of employment; the Q&A, the 90th day of it.
    "psst-f1-ninetieth-day",
    # 2018, for which no wage is encoded: undecided.
    "psst-g3-ahmed", "psst-g3-jojin",
    # 14.22.040 counts 14 days from the first day of the schedule, which the case does not give, and
    # the Q&A from the shift: undecided.
    "ss-h1-fourteen-days",
}


class Blind(unittest.TestCase):
    def test_all(self):
        paths = sorted(CASES.glob("*.brac"))
        self.assertEqual(len(paths), 201)
        self.assertEqual({p.stem for p in paths if cli.run_case(p)}, KNOWN_DIFFERENCES)


class Files(unittest.TestCase):
    def value(self, rules, events, text):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "l.brac"
            path.write_text(f'ledger l\nuse "{ROOT}/rules/{rules}.brac"\n' + "".join(
                f"event {e} on 2026-03-01 attested by {'w' if e.startswith('under_16') else 'co'}\n"
                for e in events))
            m = Model(lang.load(path))
        self.assertEqual(m.warnings, [])
        pred, _, rest = text.partition("(")
        args = [a.strip() for a in rest.rstrip(")").split(",")]
        for key, cell in m.cells(pred).items():
            if [show(k) for k in key] == args and cell.holding:
                if cell.winner is None:
                    return {i.kind for i in cell.issues}
                verify(m, cell.winner)
                return show(cell.winner.value)
        return None


class Schedule(Files):
    BASE = ["worldwide_employees(co) = 900", "business_kind(co) = retail", "hourly(co, w)",
            "at_point_of_sale(co, w)", "seattle_share(co, w) = 100%", "shift(co, w, s) = 2026-03-20",
            "shift_rate(co, w, s) = $20"]

    def pay(self, *events):
        return self.value("seattle-schedule", self.BASE + list(events), "change_pay(co, w, s, c)")

    def change(self, kind, minutes=120, made="2026-03-15"):
        return [f"change(co, w, s, c) = {kind}", f"change_made(co, w, s, c) = {made}",
                f"change_minutes(co, w, s, c) = {minutes}"]

    def test_hours_lost_are_half(self):         # 14.22.050.A.2.a to d
        for kind in ("subtracted", "moved_with_loss", "cancelled", "on_call_not_called"):
            self.assertEqual(self.pay(*self.change(kind)), "$20.00")

    def test_time_moved_without_loss_is_an_hour(self):
        self.assertEqual(self.pay(*self.change("moved", 0)), "$20.00")

    def test_fourteen_days_run_from_the_schedule(self):     # 14.22.040.A and 050.A
        early = self.change("added", made="2026-03-03")     # 17 days before the shift
        self.assertEqual(self.pay(*early), {"gap"})
        self.assertEqual(self.pay(*early, "schedule_from(co, w, s) = 2026-03-14"), "$20.00")
        self.assertIsNone(self.pay(*early, "schedule_from(co, w, s) = 2026-03-20"))

    def test_a_mass_message_excuses_only_added_hours(self):      # 14.22.050.B.2
        why = "change_reason(co, w, s, c) = mass_communication"
        self.assertIsNone(self.pay(*self.change("added"), why))
        self.assertEqual(self.pay(*self.change("subtracted"), why), "$20.00")

    def test_access_to_hours(self):             # 14.22.050.B.4
        self.assertIsNone(self.pay(*self.change("added"),
                                   "change_reason(co, w, s, c) = access_to_hours"))

    def test_discipline_excuses_only_hours_taken_and_in_writing(self):      # 14.22.050.B.6
        why = "change_reason(co, w, s, c) = discipline"
        writing = "documented(co, w, s, c)"
        self.assertEqual(self.pay(*self.change("subtracted"), why), "$20.00")
        self.assertIsNone(self.pay(*self.change("subtracted"), why, writing))
        self.assertEqual(self.pay(*self.change("added"), why, writing), "$20.00")

    def test_no_double_pay(self):               # 14.22.035.D
        rest = ["shift(co, w, b) = 2026-03-19", "ends(co, w, b) = 24", "starts(co, w, s) = 6",
                "ends(co, w, s) = 10"]
        self.assertEqual(self.value("seattle-schedule", self.BASE + rest, "rest_pay(co, w, s)"),
                         "$40.00")              # four hours, all within ten of midnight
        self.assertIsNone(self.pay(*self.change("added"), *rest))


class SickTime(Files):
    def accrued(self, hours, *more):
        return self.value("seattle-sick-time", ["ftes(co, 2026) = 300", "occasional(co, w, 2026)",
                                                f"hours_worked(co, w, 2026) = {hours}", *more],
                          "accrued(co, w, 2026)")

    def test_occasional_workers_hours_count_once_covered(self):     # 14.16.015.B.1
        self.assertIsNone(self.accrued(240))
        self.assertEqual(self.accrued(300), "10")

    def test_and_coverage_lasts(self):
        before = ["hours_worked(co, w, 2025) = 300", "occasional(co, w, 2025)", "ftes(co, 2025) = 300"]
        self.assertEqual(self.accrued(90, *before), "3")


class Wage(Files):
    def short(self, *events, hours=10):
        return self.value("seattle-wage", [f"seattle_hours(co, w, 2026-03-02) = {hours}", *events],
                          "wage_shortfall(co, w, 2026-03-02)")

    def test_tips_and_benefits_do_not_count(self):      # 14.19.010, 14.19.040.C
        self.assertEqual(self.short("wages_for(co, w, 2026-03-02) = $200",
                                    "tips_for(co, w, 2026-03-02) = $90",
                                    "benefits_for(co, w, 2026-03-02) = $90"), "$13.00")

    def test_minors(self):                      # 90-060: 85% of $21.30 is $18.105
        self.assertEqual(self.short("wages_for(co, w, 2026-03-02) = $180", "under_16(w, 2026-03-02)"),
                         "$1.05")

    def test_service_charges_count_above_the_state_wage(self):     # 90-070: $171.30 by the state
        for wages, want in ((180, "$0.00"), (160, "$11.30")):
            self.assertEqual(self.short(f"wages_for(co, w, 2026-03-02) = ${wages}",
                                        "service_charges_for(co, w, 2026-03-02) = $80"), want)

    def test_two_hours_in_two_weeks(self):      # 14.19.015.B
        outside = "mostly_outside(co, w, 2026-03-02)"
        self.assertIsNone(self.short(outside, "two_week_hours(co, w, 2026-03-02) = 2", hours=2))
        self.assertEqual(self.short(outside, "two_week_hours(co, w, 2026-03-02) = 3", hours=3),
                         "$63.90")

    def test_before_2025_is_a_gap(self):
        self.assertEqual(self.value("seattle-wage", ["seattle_hours(co, w, 2024-03-04) = 10"],
                                    "wage_floor(w, 2024-03-04)"), {"gap"})


if __name__ == "__main__":
    unittest.main()
