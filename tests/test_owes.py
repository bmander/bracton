import itertools
import random
import tempfile
import unittest
from datetime import date
from fractions import Fraction
from pathlib import Path

from owes import cli, lang
from owes.engine import Model
from owes.proof import BadProof, compare_models, verify
from owes.values import Money, Symbol, ValueProblem, arith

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

    def model(self, rules, events="", as_of=None):
        self.write("rules.owes", "public law\n" + rules)
        return Model(lang.load(self.write(
            "ledger.owes", 'ledger books\nuse "rules.owes"\n' + events)), as_of)

    def refuses(self, rules, saying):
        with self.assertRaisesRegex(lang.LangError, saying):
            self.model(rules)


class Example(unittest.TestCase):
    def test_document_example(self):
        m = Model(lang.load(ANA / "ledger.owes"))
        w = m.cell("owes", wages()).winner
        self.assertEqual(w.value, usd("1470"))
        self.assertEqual(w.due, date(2026, 11, 13))
        verify(m, w)

    def test_stops_and_asks(self):
        m = Model(lang.load(ANA / "unanswered.owes"))
        self.assertTrue(m.cell("owes", wages()).undecided)
        self.assertEqual([i.pred for i in m.open_issues()], ["exempt_capacity"])

    def test_each_answer(self):
        p = lang.load(ANA / "unanswered.owes")
        key = ("exempt_capacity", sym("acme", "ana"))
        for answer, total in ((True, "1380"), (False, "1470")):
            m = Model(p, suppose={key: answer})
            self.assertEqual(m.cell("owes", wages()).winner.value, usd(total))

    def test_does_not_ask_what_does_not_matter(self):
        m = Model(lang.load(ANA / "unanswered-541.owes"))
        self.assertEqual(m.cell("owes", wages()).winner.value, usd("1470"))
        self.assertEqual(m.open_issues(), [])

    def test_reconcile_names_the_step(self):
        a, b = (Model(lang.load(ANA / f)) for f in ("acme.owes", "ana.owes"))
        first = compare_models(a, b, "owes", wages())
        self.assertEqual({(d.kind, d.what.split("(")[0]) for d in first},
                         {("fact", "hours"), ("judgment", "exempt_capacity")})
        second = compare_models(a, b, "owes", wages(date(2026, 11, 9)))
        self.assertEqual([d.kind for d in second], ["judgment"])

    def test_month(self):
        m = Model(lang.load(ANA / "november.owes"))
        left = {k[3]: c.winner.value for k, c in m.cells("outstanding").items()}
        self.assertEqual(left[WEEK], usd("0"))
        # The release does not work: the power is taken away for overtime weeks.
        self.assertEqual(left[date(2026, 11, 16)], usd("22.99"))
        tax = m.cell("owes", (*sym("acme", "irs", "employment_tax"), date(2026, 12, 15)))
        self.assertEqual(tax.winner.value, usd("836.35"))

    def test_as_of(self):
        m = Model(lang.load(ANA / "november.owes"), date(2026, 11, 10))
        self.assertEqual(m.cell("outstanding", wages()).winner.value, usd("1246.26"))
        self.assertIsNone(m.cell("owes", wages(date(2026, 11, 9))))

    def test_every_proof_checks(self):
        for f in sorted(ANA.glob("*.owes")):
            m = Model(lang.load(f))
            for table in m.tables.values():
                for cell in table.values():
                    if cell.winner:
                        verify(m, cell.winner)


class Cases(unittest.TestCase):
    def test_settled_cases(self):
        paths = [p for p in (ROOT / "cases").glob("*.owes")
                 if p.read_text().startswith("case ")]
        self.assertEqual(len(paths), 8)
        for p in paths:
            self.assertEqual(cli.run_case(p), [], p.name)


class Exemption(Files):
    """207 < 213(a)(1) < 541.600(a) < 541.600(e): an exception to an exception to an exception."""

    def week(self, extra, week="2026-11-02", answer="yes"):
        path = self.write("l.owes", f'''case c
use "{ROOT}/cases/terms.owes"
use "{ROOT}/rules/cfr541.owes"
event employs(acme, ana) on 2010-01-01 attested by acme
event hours(acme, ana, {week}) = 50 on {week} attested by acme
answer exempt_capacity(acme, ana) is {answer} on 2010-01-01 by p for acme because "x"
{extra}
''')
        m = Model(lang.load(path))
        cell = m.cell("premium", (*sym("acme", "ana"), date.fromisoformat(week)))
        return cell.winner

    def salaried(self, amount):
        return (f"event salary(acme, ana) = {amount} on 2010-01-01 attested by acme\n"
                f"event weekly_salary(acme, ana) = {amount} on 2010-01-01 attested by acme\n"
                "event salary_for(acme, ana) = 40 on 2010-01-01 attested by acme\n")

    def test_exempt(self):
        self.assertIsNone(self.week(self.salaried("$900")))

    def test_judged_not_exempt(self):
        self.assertEqual(self.week(self.salaried("$900"), answer="no").value, usd("112.50"))

    def test_salary_too_low(self):
        self.assertIsNotNone(self.week(self.salaried("$600")))

    def test_at_the_level(self):
        self.assertIsNone(self.week(self.salaried("$684")))

    def test_level_in_force_then(self):
        self.assertIsNone(self.week(self.salaried("$600"), week="2019-11-04"))

    def test_doctor(self):
        doctor = "event licensed(ana, medicine) on 2009-01-01 attested by licensing_board\n"
        self.assertIsNone(self.week(self.salaried("$600") + doctor))

    def test_self_attested_licence_does_not_count(self):
        doctor = "event licensed(ana, medicine) on 2009-01-01 attested by ana\n"
        self.assertIsNotNone(self.week(self.salaried("$600") + doctor))


class Engine(Files):
    BASE = '''
fact f(X) = V
    attested by X or judge
judgment j(X) "is it?"
    answered by X
    open to other
    settled by judge
rule default
    p(X) = V
    when f(X) = V
rule exception
    overrides default
    p(X) = V + 1
    when f(X) = V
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
    when f(X) = _
rule middle
    overrides bottom
    p(X) = 2
    when f(X) = _
rule top
    %s
    when g(X)
"""
        events = self.EVENT + "event g(a) on 2026-01-01 attested by a\n"
        replaced = self.model(rules % "overrides middle\n    p(X) = 3", events)
        self.assertEqual(replaced.cell("p", sym("a")).winner.value, 3)
        disapplied = self.model(rules % "disapplies middle for p(X)", events)
        self.assertEqual(disapplied.cell("p", sym("a")).winner.value, 1)

    def test_conflict_is_reported_not_resolved(self):
        m = self.model(self.BASE + "rule rival\n    p(X) = 9\n    when f(X) = _\n",
                       self.EVENT + 'answer j(a) is no on 2026-01-02 by b for a because "x"\n')
        cell = m.cell("p", sym("a"))
        self.assertTrue(cell.undecided)
        self.assertEqual({i.kind for i in cell.issues}, {"conflict"})

    def test_division_by_zero_is_an_issue_not_a_crash(self):
        m = self.model("fact f(X) = V\n    attested by X\n"
                       "rule r\n    p(X) = 1 / V\n    when f(X) = V\n",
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
            ("rule r\n    p(X)\n    when g(X)\n", "nothing declares"),
            (self.FACT + "rule r\n    p(Y)\n    when f(X) = _\n", "Y has no value"),
            (self.FACT + "rule r\n    f(X) = 1\n    when f(X) = _\n", "attested"),
            (self.FACT + "rule r\n    overrides s\n    p(X)\n    when f(X) = _\n", "no rule law/s"),
            (self.FACT + "rule r\n    p(X)\n    when f(X) = _\n         not q(X)\n"
             "rule s\n    q(X)\n    when f(X) = _\n         not p(X)\n", "circular"),
            (self.FACT + "rule r\n    overrides s\n    p(X)\n    when f(X) = _\n"
             "rule s\n    overrides r\n    p(X)\n    when f(X) = _\n", "in a circle"),
            (self.FACT + "rule r\n    owes(X, b, k, d) = $1\n    when f(X) = _\n", "due date"),
        ):
            with self.subTest(saying):
                self.refuses(rules, saying)

    def contract(self, rules):
        self.write("rules.owes", 'public law\nuse "%s/rules/settlement.owes"\n' % ROOT + self.FACT
                   + "rule firm\n    p(X, a) = 1\n    when f(X) = _\n"
                   + "rule soft\n    waivable\n    p(X, b) = 1\n    when f(X) = _\n")
        path = self.write("c.owes", 'contract deal between a, b\nuse "rules.owes"\n' + rules)
        return lang.load(path)

    def test_contract_cannot_bind_strangers(self):
        with self.assertRaisesRegex(lang.LangError, "only speak of them"):
            self.contract("rule r\n    owes(c, a, rent, x) = $5 due 2026-01-01\n")

    def test_contract_cannot_set_aside_mandatory_law(self):
        with self.assertRaisesRegex(lang.LangError, "cannot set aside"):
            self.contract("rule r\n    overrides law/firm\n    p(a, b) = 2\n")
        self.contract("rule r\n    overrides law/soft\n    p(a, b) = 2\n")

    def test_unsigned_contract_binds_nobody(self):
        self.contract("rule r\n    owes(a, b, rent, x) = $5 due 2026-01-01\n")
        for signers, count in ((("a",), 0), (("a", "b"), 1)):
            path = self.write("l.owes", 'ledger l\nuse "c.owes"\n' + "".join(
                f"event signed(deal, {s}) on 2026-01-01 attested by {s}\n" for s in signers))
            self.assertEqual(len(Model(lang.load(path)).obligations()), count)


class Values(unittest.TestCase):
    def test_units(self):
        self.assertEqual(arith("*", usd("30"), Fraction(46)), usd("1380"))
        for op, a, b in (("*", usd("1"), usd("1")), ("+", usd("1"), Fraction(1)),
                         ("/", Fraction(1), usd("1"))):
            with self.assertRaises(ValueProblem):
                arith(op, a, b)


class Soundness(Files):
    """What the engine calls decided must come out the same however open questions are
    answered. Random programs, every combination of answers."""

    def random_program(self, rng):
        text = "".join(f'fact f{i}(X) = V\n    attested by X\n' for i in range(2))
        text += "".join(f'judgment j{i}(X) "j{i}?"\n    answered by X\n    open to X\n'
                        "    settled by judge\n" for i in range(3))
        preds = []
        for n in range(4):
            labels = []
            for k in range(rng.randint(1, 4)):
                body = ["f%d(X) = V" % rng.randint(0, 1)]
                for _ in range(rng.randint(0, 3)):
                    kind = rng.choice(["judged", "not", "where", "atom", "sum", "cmp"])
                    if kind == "judged":
                        body.append("judged %sj%d(X)" % (rng.choice(["", "not "]),
                                                        rng.randint(0, 2)))
                    elif preds and kind == "not":
                        body.append(f"not {rng.choice(preds)}(X) = {rng.choice(['_', '1', '2'])}")
                    elif preds and kind == "where":
                        body.append(f"not {rng.choice(preds)}(Y) = W where W "
                                    f"{rng.choice(['<', '>', '='])} {rng.choice(['1', 'V'])}"
                                    + rng.choice(["", " and Y != X", " and Y = X"]))
                    elif preds and kind == "atom":
                        body.append(f"{rng.choice(preds)}(X) = U{len(body)}")
                        if rng.random() < .5:
                            body.append(f"U{len(body) - 1} > {rng.randint(0, 3)}")
                    elif preds and kind == "sum":
                        body.append(f"S{len(body)} = sum of {rng.choice(preds)}(_)")
                        body.append(f"S{len(body) - 1} < {rng.randint(0, 4)}")
                    elif kind == "cmp":
                        body.append(f"V < {rng.randint(0, 3)}")
                values = ["1", "2", "V"] + [b.split("= ")[1] for b in body if "= U" in b] \
                    + [b.split(" =")[0] for b in body if "sum of" in b]
                label = f"r{n}{k}"
                targets = [l for l in labels if rng.random() < .5]
                text += f"rule {label}\n"
                if targets and rng.random() < .4:
                    text += "".join(f"    disapplies {t} for p{n}(X)\n" for t in targets)
                else:
                    text += "".join(f"    overrides {t}\n" for t in targets)
                    text += f"    p{n}(X) = {rng.choice(values)}\n"
                text += "    when " + "\n         ".join(body) + "\n"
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
