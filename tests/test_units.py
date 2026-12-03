"""Units: currencies, scrip, points and hours, and what may pay what."""

import unittest
from fractions import Fraction

from bracton import lang
from bracton.engine import Model
from bracton.values import Money, Symbol, Unit, ValueProblem, arith, call
from tests.test_bracton import ROOT, Files

CURRENCIES = f'use "{ROOT}/rules/currencies.brac"\n'


class Display(unittest.TestCase):
    def test_amounts(self):
        yen, euro, hour = Unit("JPY", "", 0), Unit("EUR", "", 2, "€"), Unit("hour")
        self.assertEqual(str(Money(800, yen)), "800 JPY")
        self.assertEqual(str(Money(Fraction(147050, 100), euro)), "€1,470.50")
        self.assertEqual(str(Money(-5)), "-$5.00")
        self.assertEqual(str(arith("/", Money(30), Money(1, hour))), "$30.00/hour")
        self.assertEqual(str(Money(Fraction(75, 8))), "$9.375")

    def test_rounding_to_the_least_part(self):
        yen, dinar = Unit("JPY", "", 0), Unit("KWD", "", 3)
        self.assertEqual(call("minor", [Money(Fraction(1005, 10), yen)]), Money(101, yen))
        self.assertEqual(call("minor", [Money(Fraction(12345, 10000), dinar)]),
                         Money(Fraction(1235, 1000), dinar))
        with self.assertRaisesRegex(ValueProblem, "no least part"):
            call("minor", [Money(1, Unit("XAU"))])

    def test_units_cancel(self):
        hour = Unit("hour")
        rate = arith("/", Money(30), Money(1, hour))
        self.assertEqual(arith("*", rate, Money(46, hour)), Money(1380))
        self.assertEqual(arith("/", Money(5), Money(2)), Fraction(5, 2))
        self.assertEqual(call("unit_of", [rate]), Symbol("USD/hour"))


class Declared(Files):
    def owed(self, rules, events=""):
        m = self.model(rules, events)
        return {" ".join(map(str, k)): c for k, c in m.obligations()}

    def test_currencies(self):
        owed = self.owed(CURRENCIES + "fact sold(S, B) = P\n    attested by S\n"
                         "rule 1\n    owes(B, S, :sale, :one) = P  due 2026-01-01\n"
                         "    when\n        sold(S, B) = P\n",
                         "event sold(a, b) = €1,470.50 on 2026-01-01 attested by a\n"
                         "event sold(c, d) = 800 JPY on 2026-01-01 attested by c\n")
        self.assertEqual(sorted(str(c.winner.value) for c in owed.values()),
                         ["800 JPY", "€1,470.50"])

    def test_a_sign_or_a_code_nobody_declared(self):
        self.refuses("rule 1\n    p(1) = €5\n", "no unit is written €")
        self.refuses("rule 1\n    p(1) = 5 EUR\n", "did not expect 'EUR'")

    def test_declarations_refused(self):
        for text, saying in (('unit points "x"\nunit points "y"\n', "already a unit points"),
                             ('unit CAD "Canadian dollar" minor 2 written $\n', r"\$ already writes USD"),
                             ('unit pts "points" written p\n', "one currency sign"),
                             ('unit for "x"\n', "cannot be the name")):
            with self.subTest(saying):
                self.refuses(text, saying)

    def test_rates_and_hours(self):
        owed = self.owed('unit hour "an hour of work"\n'
                         "fact worked(E, W) = H\n    attested by E\n"
                         "rule 1\n    owes(E, W, :wages, :one) = $30 / 1 hour * H  due 2026-01-01\n"
                         "    when\n        worked(E, W) = H\n",
                         "event worked(a, b) = 46 hour on 2026-01-01 attested by a\n")
        self.assertEqual(owed["a b wages one"].winner.value, Money(1380))

    def test_an_obligation_must_be_an_amount(self):
        owed = self.owed("fact f(X) = N\n    attested by X\n"
                         "rule 1\n    owes(X, :b, :k, :one) = N * 5  due 2026-01-01\n    when\n        f(X) = N\n",
                         "event f(a) = 2 on 2026-01-01 attested by a\n")
        self.assertIn("an obligation is an amount in one unit", next(iter(owed["a b k one"].issues)).text)

    def test_mixing_units_is_an_issue(self):
        m = self.model(CURRENCIES + "fact f(X) = V\n    attested by X\nfact g(X) = V\n    attested by X\n"
                       "rule 1\n    p(X) = A + B\n    when\n        f(X) = A\n        g(X) = B\n",
                       "event f(a) = $5 on 2026-01-01 attested by a\n"
                       "event g(a) = 5 JPY on 2026-01-01 attested by a\n")
        cell = m.cell("p", (Symbol("a"),))
        self.assertTrue(cell.undecided)
        self.assertIn("USD and JPY are different units", next(iter(cell.issues)).text)

    def test_a_table_of_rates(self):
        m = self.model(CURRENCIES + "table fx\n    rate(From, To) = R\n"
                       "    row EUR USD (1.08 USD / 1 EUR)\n")
        self.assertEqual(str(m.cell("rate", (Symbol("EUR"), Symbol("USD"))).winner.value),
                         "$1.08/EUR")


class Payment(Files):
    """A payment discharges what is owed only in the unit owed, unless the creditor accepts
    another; and under the FLSA, scrip does not pay wages."""

    def ledger(self, kind_accepted, payment):
        self.write("scrip.brac", f'contract scrip "Company scrip" between acme, ana\n'
                   f'use "{ROOT}/examples/ana/contract.brac"\n'
                   'unit acme_scrip "Acme store scrip" minor 2\n'
                   f"rule 1\n    accepts(:ana, :acme, :{kind_accepted}, :acme_scrip) = $1 / 1 acme_scrip\n")
        path = self.write("l.brac", f'ledger l\nuse "{ROOT}/examples/ana/ledger.brac"\n'
                          'use "scrip.brac"\n'
                          "event signed(scrip, acme) on 2026-01-05 attested by acme\n"
                          "event signed(scrip, ana) on 2026-01-05 attested by ana\n"
                          f"event paid(acme, ana, wages, 2026-11-02, s1) = {payment} "
                          "on 2026-11-13 attested by acme, ana\n")
        m = Model(lang.load(path))
        return m.cell("outstanding", (Symbol("acme"), Symbol("ana"), Symbol("wages"),
                                      lang.date(2026, 11, 2))).winner.value

    def test_dollars_pay(self):
        self.assertEqual(self.ledger("wages", "$1,470"), Money(0))

    def test_scrip_does_not_pay_wages(self):
        self.assertEqual(self.ledger("wages", "1470 acme_scrip"), Money(1470))

    def test_an_unaccepted_unit_does_not_pay(self):
        self.assertEqual(self.ledger("purchase", "1470 acme_scrip"), Money(1470))


class Points(unittest.TestCase):
    def test_rewards(self):
        m = Model(lang.load(ROOT / "examples" / "points" / "ledger.brac"))
        self.assertEqual(m.warnings, [])
        points = Unit("cafe_points")
        balance = {str(k[2]): c.winner.value for k, c in m.cells("balance").items()}
        self.assertEqual(balance["2026-07-01"], Money(30, points))
        self.assertTrue(all(not c.undecided for p in ("taken", "lapsed", "balance")
                            for c in m.cells(p).values()))


if __name__ == "__main__":
    unittest.main()
