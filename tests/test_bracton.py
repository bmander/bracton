import itertools
import random
import tempfile
import unittest
from datetime import date
from fractions import Fraction
from pathlib import Path

from bracton import cli, lang
from bracton.engine import Model
from bracton.proof import BadProof, compare_models, verify
from bracton.values import Money, Symbol, Unit, ValueProblem, arith

ROOT = Path(__file__).resolve().parent.parent
ANA = ROOT / "examples" / "ana"
WEEK = date(2026, 11, 2)


def sym(*names):
    return tuple(Symbol(n) for n in names)


def wages(week=WEEK):
    return (*sym("acme", "ana", "wages"), week)


def usd(text):
    return Money(Fraction(text))


class Files(unittest.TestCase):
    """Tests that write their own files."""

    def setUp(self):
        self._dir = tempfile.TemporaryDirectory()
        self.addCleanup(self._dir.cleanup)
        self.dir = Path(self._dir.name)

    def write(self, name, text):
        path = self.dir / name
        path.write_text(text)
        return path

    def value(self, m, pred, *args):
        """What holds for pred(args): None if nothing does, "undecided" if it turns on a question."""
        cell = m.cell(pred, args)
        if cell is None or not cell.holding:
            return None
        return cell.winner.value if cell.winner else "undecided"

    def model(self, rules, events="", as_of=None):
        self.write("rules.brac", "public law\n" + rules)
        return Model(lang.load(self.write(
            "ledger.brac", 'ledger books\nuse "rules.brac"\n' + events)), as_of)

    def refuses(self, rules, saying):
        with self.assertRaisesRegex(lang.LangError, saying):
            self.model(rules)


class Example(unittest.TestCase):
    def test_document_example(self):
        m = Model(lang.load(ANA / "ledger.brac"))
        w = m.cell("owes", wages()).winner
        self.assertEqual(w.value, usd("1470"))
        self.assertEqual(w.due, date(2026, 11, 13))
        verify(m, w)

    def test_stops_and_asks(self):
        m = Model(lang.load(ANA / "unanswered.brac"))
        self.assertTrue(m.cell("owes", wages()).undecided)
        self.assertEqual([str(i.args[2]) for i in m.open_issues()],
                         ["computer_employee", "lawyer_or_doctor", "outside_sales", "teacher"])

    def test_each_answer(self):
        p = lang.load(ANA / "unanswered.brac")
        asked = [(i.pred, i.args) for i in Model(p).open_issues()]
        for yes in (None, *asked):
            m = Model(p, suppose={key: key == yes for key in asked})
            self.assertEqual(m.cell("owes", wages()).winner.value, usd("1380" if yes else "1470"))

    def test_does_not_ask_what_does_not_matter(self):
        m = Model(lang.load(ANA / "november.brac"))
        self.assertEqual(m.cell("owes", wages()).winner.value, usd("1470"))
        self.assertEqual(m.open_issues(), [])

    def test_reconcile_names_the_step(self):
        a, b = (Model(lang.load(ANA / f)) for f in ("acme.brac", "ana.brac"))
        first = compare_models(a, b, "owes", wages())
        self.assertEqual({(d.kind, d.what.split("(")[0]) for d in first},
                         {("fact", "hours"), ("judgment", "exempt_capacity")})
        second = compare_models(a, b, "owes", wages(date(2026, 11, 9)))
        self.assertEqual([d.kind for d in second], ["judgment"])

    def test_month(self):
        m = Model(lang.load(ANA / "november.brac"))
        left = {k[3]: c.winner.value for k, c in m.cells("outstanding").items()}
        self.assertEqual(left[WEEK], usd("0"))
        # The release does not work: the power is taken away for overtime weeks.
        self.assertEqual(left[date(2026, 11, 16)], usd("22.99"))
        tax = m.cell("owes", (*sym("acme", "irs", "employment_tax"), date(2026, 12, 15)))
        self.assertEqual(tax.winner.value, usd("836.35"))

    def test_as_of(self):
        m = Model(lang.load(ANA / "november.brac"), date(2026, 11, 10))
        self.assertEqual(m.cell("outstanding", wages()).winner.value, usd("1246.26"))
        self.assertIsNone(m.cell("owes", wages(date(2026, 11, 9))))

    def test_every_proof_checks(self):
        for f in sorted(ANA.glob("*.brac")):
            m = Model(lang.load(f))
            for table in m.tables.values():
                for cell in table.values():
                    if cell.winner:
                        verify(m, cell.winner)


class Cases(unittest.TestCase):
    def test_settled_cases(self):
        paths = [p for p in (ROOT / "cases").glob("*.brac")
                 if p.read_text().startswith("case ")]
        self.assertEqual(len(paths), 8)
        for p in paths:
            self.assertEqual(cli.run_case(p), [], p.name)


class Exemption(Files):
    """207 < 213(a)(1) < 541.600(a) < 541.303(d) and the like."""

    def premium(self, *events, week="2026-11-02", answers=()):
        path = self.write("l.brac", f"""case c
use "{ROOT}/cases/terms.brac"
event employs(acme, ana) on 2020-01-01 attested by acme
event hours(acme, ana, {week}) = 50 on {week} attested by acme
event agreed_rate(acme, ana) = $30 on 2020-01-01 attested by acme
""" + "".join(f"event {e} on 2020-01-01 attested by acme\n" for e in events) + "".join(
            f'answer exempt_capacity(acme, ana, {c}) is {a} on 2020-01-01 by p for acme because "x"\n'
            for c, a in answers))
        m = Model(lang.load(path))
        cell = m.cell("premium", (*sym("acme", "ana"), date.fromisoformat(week)))
        if not cell or not cell.holding:
            return None
        if cell.winner is None:
            return {str(i.args[2]) if i.kind == "judgment" else i.kind for i in cell.issues}
        verify(m, cell.winner)
        return str(cell.winner.value)

    ALWAYS = {"teacher", "lawyer_or_doctor", "outside_sales"}

    def test_by_the_hour_the_salary_test_closes_most(self):
        self.assertEqual(self.premium(), self.ALWAYS)

    def test_computer_employees_by_the_hour(self):
        self.assertEqual(self.premium("hourly_rate_of(acme, ana) = $27.63"),
                         self.ALWAYS | {"computer_employee"})
        self.assertEqual(self.premium("hourly_rate_of(acme, ana) = $27.62"), self.ALWAYS)

    def test_on_salary_the_rest_open(self):
        self.assertEqual(self.premium("salary_basis(acme, ana) = $684"), self.ALWAYS | {
            "executive", "administrative", "professional", "computer_employee"})
        self.assertEqual(self.premium("salary_basis(acme, ana) = $683.99"), self.ALWAYS)

    def test_highly_compensated(self):
        paid = ["salary_basis(acme, ana) = $2,100", "annual_compensation(acme, ana, 2026) = $107,432"]
        self.assertIn("highly_compensated", self.premium(*paid))
        self.assertNotIn("highly_compensated", self.premium(*paid, "manual_worker(acme, ana)"))

    def test_one_yes_is_enough(self):
        self.assertIsNone(self.premium("salary_basis(acme, ana) = $900",
                                       answers=[("executive", "yes")]))

    def test_a_yes_that_is_closed_does_not_count(self):
        answers = [("executive", "yes"), *((c, "no") for c in sorted(self.ALWAYS))]
        self.assertEqual(self.premium(answers=answers), "$150.00")

    def test_no_claim_no_question(self):
        self.assertEqual(self.premium("agreed_nonexempt(acme, ana)"), "$150.00")

    def test_another_exemption_is_a_gap(self):
        self.assertEqual(self.premium("agreed_nonexempt(acme, ana)",
                                      "other_exemption_claimed(acme, ana, motor_carrier)"), {"gap"})

    def test_before_2020_is_a_gap(self):
        self.assertIn("gap", self.premium("salary_basis(acme, ana) = $500", week="2019-11-04"))


class Overtime(Files):
    def total(self, *events, hours=50, pred="owes"):
        path = self.write("l.brac", f"""case c
use "{ROOT}/cases/terms.brac"
event employs(firm, w) on 2026-01-01 attested by firm
event agreed_nonexempt(firm, w) on 2026-01-01 attested by firm
event hours(firm, w, 2026-11-02) = {hours} on 2026-11-08 attested by firm
""" + "".join(f"event {e} on 2026-11-08 attested by firm\n" for e in events))
        m = Model(lang.load(path))
        self.assertEqual(m.warnings, [])
        args = (*sym("firm", "w", "wages"), WEEK) if pred == "owes" else (*sym("firm", "w"), WEEK)
        cell = m.cell(pred, args)
        if cell.winner is None:
            return {i.kind for i in cell.issues}
        verify(m, cell.winner)
        return str(cell.winner.value)

    def test_a_salary_pays_only_for_the_hours_it_is_for(self):      # 778.113(a), 778.315
        salary = "weekly_salary(firm, w) = $350", "salary_for(firm, w) = 35"
        # $10 for each of the first 40, and $15 for the ten after
        self.assertEqual(self.total(*salary), "$550.00")
        self.assertEqual(self.total(*salary, hours=38), "$380.00")

    def test_a_salary_for_more_than_forty(self):
        # $500 for 50 hours: $10, and half that for ten; $15 for five more
        salary = "weekly_salary(firm, w) = $500", "salary_for(firm, w) = 50"
        self.assertEqual(self.total(*salary), "$550.00")
        self.assertEqual(self.total(*salary, hours=55), "$625.00")

    def test_monthly_salary(self):                                  # 778.113(b)
        self.assertEqual(self.total("monthly_salary(firm, w) = $1,560", "salary_for(firm, w) = 40",
                                    pred="regular_rate"), "$9.00")

    def test_excluded_and_included(self):                           # 207(e)
        base = "agreed_rate(firm, w) = $10"
        for kind, rate in (("gift", "$10.00"), ("commission", "$12.00"), ("schedule_change_pay", "$10.00"),
                           ("crypto", {"gap"})):
            self.assertEqual(self.total(base, f"other_pay(firm, w, 2026-11-02, x, {kind}) = $100",
                                        pred="regular_rate"), rate)

    def test_premiums(self):                                        # 207(e)(5)-(7), 207(h)
        base = "agreed_rate(firm, w) = $10", "premium_paid(firm, w, 2026-11-02, x) = $40"
        for reason, times, want in (("excess_hours", "1.25", "$550.00"),
                                    ("special_day", "1.5", "$550.00"),
                                    ("special_day", "1.4", "$594.00"), ("night", "1.5", "$594.00")):
            # in the rate: (500 + 40) / 50 = 10.80; 540 and ten half-hours at it
            self.assertEqual(self.total(*base, f"premium_for(firm, w, 2026-11-02, x) = {reason}",
                                        f"premium_multiple(firm, w, 2026-11-02, x) = {times}"), want)

    def test_floor(self):                                           # 206, 778.107
        # 50 hours at $5: topped up to $7.25, and half of $7.25 for ten
        self.assertEqual(self.total("agreed_rate(firm, w) = $5"), "$398.75")

    def test_retail_commissions(self):                              # 207(i)
        base = "agreed_rate(firm, w) = $12", "retail_establishment(firm, w)"
        self.assertEqual(self.total(*base, "commission_share(firm, w, 2026-11-02) = 51%"), "$600.00")
        self.assertEqual(self.total(*base, "commission_share(firm, w, 2026-11-02) = 50%"), "$660.00")


class Taxes(Files):
    def model(self, *events):
        return Model(lang.load(self.write("l.brac", f"""case c
use "{ROOT}/cases/terms.brac"
use "{ROOT}/rules/fica.brac"
event employs(firm, w) on 2026-01-01 attested by firm
event agreed_nonexempt(firm, w) on 2026-01-01 attested by firm
event agreed_rate(firm, w) = $1,000 on 2026-01-01 attested by firm
""" + "".join(f"event {e} on 2026-11-08 attested by firm\n" for e in events))))

    def tax(self, m, tax, week, pred="employee_tax"):
        cell = m.cell(pred, (*sym("firm", "w"), date.fromisoformat(week), Symbol(tax)))
        return str(cell.winner.value) if cell and cell.winner else None

    def test_base_and_additional_medicare(self):
        # 40 hours at $1,000 for five weeks: 200,000 after the fifth; the base of 184,500 in the fifth
        weeks = ["2026-03-02", "2026-03-09", "2026-03-16", "2026-03-23", "2026-03-30", "2026-04-06"]
        m = self.model(*(f"hours(firm, w, {w}) = 40" for w in weeks))
        self.assertEqual(self.tax(m, "social_security", weeks[3]), "$2,480.00")
        self.assertEqual(self.tax(m, "social_security", weeks[4]), "$1,519.00")     # on 24,500
        self.assertIsNone(self.tax(m, "social_security", weeks[5]))
        self.assertIsNone(self.tax(m, "additional_medicare", weeks[4]))
        self.assertEqual(self.tax(m, "additional_medicare", weeks[5]), "$360.00")

    def test_predecessor(self):
        m = self.model("hours(firm, w, 2026-03-02) = 40", "predecessor_wages(firm, w, 2026) = $180,000")
        self.assertEqual(self.tax(m, "social_security", "2026-03-02"), "$279.00")   # on 4,500

    def test_exclusions(self):
        week = "hours(firm, w, 2026-03-02) = 40"
        m = self.model(week, "excluded_pay(firm, w, 2026-03-02, x, cafeteria_plan) = $1,000")
        self.assertEqual(self.tax(m, "medicare", "2026-03-02"), "$565.50")
        self.assertIsNone(self.tax(self.model(
            week, "excluded_pay(firm, w, 2026-03-02, x, gold) = $1"), "medicare", "2026-03-02"))

    def due(self, payweek, hours, lookback):
        m = self.model(f"hours(firm, w, {payweek}) = {hours}", f"lookback_taxes(firm, 2026) = ${lookback}")
        return [str(k[3]) for k, c in m.obligations() if str(k[2]) == "employment_tax"]

    def test_deposits(self):                    # 26 CFR 31.6302-1; paid eleven days after the week starts
        self.assertEqual(self.due("2026-10-05", 10, 50000), ["2026-11-16"])     # 15 November a Sunday
        self.assertEqual(self.due("2026-10-05", 10, 50001), ["2026-10-21"])     # paid Friday the 16th
        self.assertEqual(self.due("2026-10-26", 10, 50001), ["2026-11-12"])     # Veterans Day between
        self.assertEqual(self.due("2026-03-02", 2000, 50000), ["2026-03-16"])   # over $100,000


class Engine(Files):
    BASE = '''
fact f(X) = V
    attested by X or :judge
judgment j(X) "is it?"
    answered by X
    open to :other
    settled by :judge
rule default
    p(X) = V
    when
        f(X) = V
rule exception
    overrides default
    p(X) = V + 1
    when
        f(X) = V
        judged j(X)
'''

    def p(self, events, as_of=None):
        self.m = self.model(self.BASE, events, as_of)
        return self.m.cell("p", sym("a"))

    EVENT = "event f(a) = 1 on 2026-01-01 attested by a\n"

    def test_undecided_then_either(self):
        self.assertTrue(self.p(self.EVENT).undecided)
        yes = 'answer j(a) is yes on 2026-01-02 by b for a because "x"\n'
        self.assertEqual(self.p(self.EVENT + yes).winner.value, 2)
        no = 'answer j(a) is no on 2026-01-02 by b for a because "x"\n'
        self.assertEqual(self.p(self.EVENT + no).winner.value, 1)

    def test_settled_answer_prevails_even_if_earlier(self):
        text = (self.EVENT + 'answer j(a) is yes on 2026-01-02 by b for judge because "x"\n'
                'answer j(a) is no on 2026-02-02 by b for a because "x"\n')
        self.assertEqual(self.p(text).winner.value, 2)

    def test_answer_by_the_wrong_party_is_ignored(self):
        text = self.EVENT + 'answer j(a) is yes on 2026-01-02 by b for other because "x"\n'
        self.assertTrue(self.p(text).undecided)
        self.assertEqual(len(self.m.warnings), 1)

    def test_challenge(self):
        text = self.EVENT + 'answer j(a) is no on 2026-01-02 by b for a because "x"\n'
        self.p(text + 'challenge j(a) on 2026-01-03 by other because "y"\n')
        self.assertEqual(len(self.m.contested), 1)
        self.p(text + 'challenge j(a) on 2026-01-03 by stranger because "y"\n')
        self.assertEqual((len(self.m.contested), len(self.m.warnings)), (0, 1))

    def test_disputed_fact(self):
        cell = self.p(self.EVENT + "event f(a) = 5 on 2026-01-01 attested by judge\n")
        self.assertTrue(cell.undecided)
        self.assertIn("disputed", {i.kind for i in cell.issues})

    def test_incompetent_attestation(self):
        self.assertIsNone(self.p("event f(a) = 1 on 2026-01-01 attested by stranger\n"))
        self.assertIn("cannot attest", self.m.warnings[0])

    def test_priority_is_transitive_but_disapplying_reinstates(self):
        rules = """fact f(X) = V
    attested by X
fact g(X)
    attested by X
rule bottom
    p(X) = 1
    when
        f(X) = _
rule middle
    overrides bottom
    p(X) = 2
    when
        f(X) = _
rule top
    %s
    when
        g(X)
"""
        events = self.EVENT + "event g(a) on 2026-01-01 attested by a\n"
        replaced = self.model(rules % "overrides middle\n    p(X) = 3", events)
        self.assertEqual(replaced.cell("p", sym("a")).winner.value, 3)
        disapplied = self.model(rules % "disapplies middle for p(X)", events)
        self.assertEqual(disapplied.cell("p", sym("a")).winner.value, 1)

    def test_conflict_is_reported_not_resolved(self):
        m = self.model(self.BASE + "rule rival\n    p(X) = 9\n    when\n        f(X) = _\n",
                       self.EVENT + 'answer j(a) is no on 2026-01-02 by b for a because "x"\n')
        cell = m.cell("p", sym("a"))
        self.assertTrue(cell.undecided)
        self.assertEqual({i.kind for i in cell.issues}, {"conflict"})

    def test_division_by_zero_is_an_issue_not_a_crash(self):
        m = self.model("fact f(X) = V\n    attested by X\n"
                       "rule r\n    p(X) = 1 / V\n    when\n        f(X) = V\n",
                       "event f(a) = 0 on 2026-01-01 attested by a\n")
        self.assertEqual({i.kind for i in m.cell("p", sym("a")).issues}, {"error"})

    def test_tampered_proof_fails(self):
        cell = self.p(self.EVENT + 'answer j(a) is yes on 2026-01-02 by b for a because "x"\n')
        verify(self.m, cell.winner)
        cell.winner.value = Fraction(3)
        with self.assertRaises(BadProof):
            verify(self.m, cell.winner)

    def test_proof_with_a_missing_exception_fails(self):
        cell = self.p(self.EVENT + 'answer j(a) is yes on 2026-01-02 by b for a because "x"\n')
        loser = next(i for i in cell.instances if i is not cell.winner)
        loser.final = "in"
        with self.assertRaisesRegex(BadProof, "prevails"):
            verify(self.m, loser)

    def test_proof_with_invented_fact_fails(self):
        cell = self.p(self.EVENT + 'answer j(a) is no on 2026-01-02 by b for a because "x"\n')
        self.m.program.events.clear()
        with self.assertRaisesRegex(BadProof, "no such event"):
            verify(self.m, cell.winner)


class Refusals(Files):
    FACT = "fact f(X) = V\n    attested by X\n"

    def test_refusals(self):
        for rules, saying in (
            ("rule r\n    p(X)\n    when\n        g(X)\n", "nothing declares"),
            (self.FACT + "rule r\n    p(Y)\n    when\n        f(X) = _\n", "Y has no value"),
            (self.FACT + "rule r\n    f(X) = 1\n    when\n        f(X) = _\n", "attested"),
            (self.FACT + "rule r\n    overrides s\n    p(X)\n    when\n        f(X) = _\n", "no rule law/s"),
            (self.FACT + "rule r\n    p(X)\n    when\n        f(X) = _\n        not q(X)\n"
             "rule s\n    q(X)\n    when\n        f(X) = _\n        not p(X)\n", "circular"),
            (self.FACT + "rule r\n    overrides s\n    p(X)\n    when\n        f(X) = _\n"
             "rule s\n    overrides r\n    p(X)\n    when\n        f(X) = _\n", "in a circle"),
            (self.FACT + "rule r\n    owes(X, :b, :k, :d) = $1\n    when\n        f(X) = _\n", "due date"),
        ):
            with self.subTest(saying):
                self.refuses(rules, saying)

    def contract(self, rules):
        self.write("rules.brac", 'public law\nuse "%s/rules/settlement.brac"\n' % ROOT + self.FACT
                   + "rule firm\n    p(X, :a) = 1\n    when\n        f(X) = _\n"
                   + "rule soft\n    waivable\n    p(X, :b) = 1\n    when\n        f(X) = _\n")
        path = self.write("c.brac", 'contract deal between a, b\nuse "rules.brac"\n' + rules)
        return lang.load(path)

    def test_contract_cannot_bind_strangers(self):
        with self.assertRaisesRegex(lang.LangError, "only speak of them"):
            self.contract("rule r\n    owes(:c, :a, :rent, :x) = $5 due 2026-01-01\n")

    def test_contract_cannot_set_aside_mandatory_law(self):
        with self.assertRaisesRegex(lang.LangError, "cannot set aside"):
            self.contract("rule r\n    overrides law/firm\n    p(:a, :b) = 2\n")
        self.contract("rule r\n    overrides law/soft\n    p(:a, :b) = 2\n")

    def test_unsigned_contract_binds_nobody(self):
        self.contract("rule r\n    owes(:a, :b, :rent, :x) = $5 due 2026-01-01\n")
        for signers, count in ((("a",), 0), (("a", "b"), 1)):
            path = self.write("l.brac", 'ledger l\nuse "c.brac"\n' + "".join(
                f"event signed(deal, {s}) on 2026-01-01 attested by {s}\n" for s in signers))
            self.assertEqual(len(Model(lang.load(path)).obligations()), count)


class Values(unittest.TestCase):
    def test_units(self):
        self.assertEqual(arith("*", usd("30"), Fraction(46)), usd("1380"))
        yen = Unit("JPY", "Japanese yen", 0)
        for op, a, b in (("*", usd("1"), usd("1")), ("+", usd("1"), Fraction(1)),
                         ("+", usd("1"), Money(1, yen))):
            with self.assertRaises(ValueProblem):
                arith(op, a, b)


class Soundness(Files):
    """What the engine calls decided must come out the same however open questions are
    answered. Random programs, every combination of answers."""

    def random_program(self, rng):
        text = "".join(f'fact f{i}(X) = V\n    attested by X\n' for i in range(2))
        text += "".join(f'judgment j{i}(X) "j{i}?"\n    answered by X\n    open to X\n'
                        "    settled by :judge\n" for i in range(3))
        preds = []
        for n in range(4):
            labels = []
            for k in range(rng.randint(1, 4)):
                body = ["f%d(X) = _V" % rng.randint(0, 1)]
                for _ in range(rng.randint(0, 3)):
                    kind = rng.choice(["judged", "not", "where", "atom", "sum", "cmp"])
                    if kind == "judged":
                        body.append("judged %sj%d(X)" % (rng.choice(["", "not "]),
                                                        rng.randint(0, 2)))
                    elif preds and kind == "not":
                        body.append(f"not {rng.choice(preds)}(X) = {rng.choice(['_', '1', '2'])}")
                    elif preds and kind == "where":
                        body.append(f"not {rng.choice(preds)}(_Y) = W where W "
                                    f"{rng.choice(['<', '>', '='])} {rng.choice(['1', '_V'])}"
                                    + rng.choice(["", " and _Y != X", " and _Y = X"]))
                    elif preds and kind == "atom":
                        body.append(f"{rng.choice(preds)}(X) = _U{len(body)}")
                        if rng.random() < .5:
                            body.append(f"_U{len(body) - 1} > {rng.randint(0, 3)}")
                    elif preds and kind == "sum":
                        body.append(f"S{len(body)} = sum of {rng.choice(preds)}(_)")
                        body.append(f"S{len(body) - 1} < {rng.randint(0, 4)}")
                    elif kind == "cmp":
                        body.append(f"_V < {rng.randint(0, 3)}")
                values = ["1", "2", "_V"] + [b.split("= ")[1] for b in body if "= _U" in b] \
                    + [b.split(" =")[0] for b in body if "sum of" in b]
                label = f"r{n}{k}"
                targets = [l for l in labels if rng.random() < .5]
                text += f"rule {label}\n"
                if targets and rng.random() < .4:
                    text += "".join(f"    disapplies {t} for p{n}(X)\n" for t in targets)
                else:
                    text += "".join(f"    overrides {t}\n" for t in targets)
                    text += f"    p{n}(X) = {rng.choice(values)}\n"
                text += "    when\n        " + "\n        ".join(body) + "\n"
                labels.append(label)
            preds.append(f"p{n}")
        events = "".join(f"event f{i}({x}) = {rng.randint(0, 3)} on 2026-01-01 attested by {x}\n"
                         for i in range(2) for x in "ab" if rng.random() < .8)
        return text, events

    def test_decided_means_decided(self):
        rng = random.Random(20261201)
        decided = undecided = 0
        for _ in range(250):
            rules, events = self.random_program(rng)
            m = self.model(rules, events)
            keys = [(f"j{i}", sym(x)) for i in range(3) for x in "ab"]
            worlds = [Model(m.program, suppose=dict(zip(keys, answers)))
                      for answers in itertools.product((True, False), repeat=len(keys))]
            for pred in ("p0", "p1", "p2", "p3"):
                for x in "ab":
                    args = sym(x)
                    cell = m.cell(pred, args)
                    if cell and cell.undecided:
                        undecided += 1
                        self.assertTrue(cell.issues)
                        continue
                    decided += 1
                    here = cell.winner.value if cell and cell.winner else None
                    if cell and cell.winner:
                        verify(m, cell.winner)
                    for w in worlds:
                        c = w.cell(pred, args)
                        there = c.winner.value if c and c.winner else None
                        self.assertFalse(c and c.undecided and here is not None, rules + events)
                        self.assertEqual(here, there, rules + events)
        self.assertGreater(decided, 300)
        self.assertGreater(undecided, 300)

    def test_named_issues_are_enough(self):
        """Answering just the judgments named, either way, leaves no judgment named that was not."""
        rng = random.Random(7)
        for _ in range(150):
            rules, events = self.random_program(rng)
            m = self.model(rules, events)
            for pred in ("p2", "p3"):
                for args, cell in m.cells(pred).items():
                    named = [(i.pred, i.args) for i in cell.issues if i.kind == "judgment"]
                    for answers in itertools.product((True, False), repeat=len(named)):
                        c = Model(m.program, suppose=dict(zip(named, answers))).cell(pred, args)
                        left = {i.kind for i in c.issues} if c and c.undecided else set()
                        self.assertNotIn("judgment", left, rules + events)


if __name__ == "__main__":
    unittest.main()
