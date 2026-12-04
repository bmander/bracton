"""Types on declarations, and what they refuse."""

from bracton import lang
from bracton.types import parse_type
from bracton.values import Symbol
from tests.test_bracton import ROOT, Files

HOURS = "fact hours(Employer: party, Worker: party, Week: date) = H: number\n    attested by Employer\n"


class Types(Files):
    def test_an_event_that_does_not_fit(self):
        self.refuses(HOURS, "")         # declaring is fine
        with self.assertRaisesRegex(lang.LangError, r"hours: H is a number, not \$46.00"):
            self.model(HOURS, "event hours(acme, ana, 2026-11-02) = $46 on 2026-11-08 attested by acme\n")
        with self.assertRaisesRegex(lang.LangError, "Week is a date, not monday"):
            self.model(HOURS, "event hours(acme, ana, monday) = 46 on 2026-11-08 attested by acme\n")

    def refuses(self, rules, saying):
        if saying:
            super().refuses(rules, saying)
        else:
            self.model(rules)

    def test_one_of(self):
        rules = ("fact w4(E: party, W: party) = Status: one of (:single, :joint, :head)\n"
                 "    attested by W\n")
        self.model(rules, "event w4(acme, ana) = joint on 2026-01-01 attested by ana\n")
        with self.assertRaisesRegex(lang.LangError, "Status is one of single, joint, head, not married"):
            self.model(rules, "event w4(acme, ana) = married on 2026-01-01 attested by ana\n")
        # a rule that tests for a choice that cannot be made could never apply
        self.refuses(rules + "rule 1\n    p(E)\n    when\n        w4(E, _) = :maried\n", "not maried")

    def test_values_written_in_rules(self):
        self.refuses(HOURS + "rule 1\n    p(E)\n    when\n        hours(E, _, :monday) = _\n", "Week is a date")
        self.refuses("term rate(A: party, B: party) = Price: USD\nrule 1\n    rate(:a, :b) = 5\n",
                     r"Price is an amount in USD, not 5")

    def test_a_value_a_rule_computes(self):
        m = self.model("fact n(A) = N\n    attested by A\nterm rate(A: party) = Price: USD\n"
                       "rule 1\n    rate(A) = N\n    when\n        n(A) = N\n",
                       "event n(a) = 5 on 2026-01-01 attested by a\n")
        cell = m.cell("rate", (Symbol("a"),))
        self.assertTrue(cell.undecided)
        self.assertIn("Price is an amount in USD, not 5", next(iter(cell.issues)).text)

    def test_who_attests_is_a_party(self):
        program = self.model("fact f(X, Y: date)\n    attested by X\n").program
        self.assertEqual([str(t) if t else None for t in program.facts["f"].types], ["party", "date"])

    def test_answers_fit_the_judgment(self):
        rules = ('judgment j(A: party, Day: date) "ok?"\n    answered by A\n    open to :b\n'
                 "    settled by :court\n")
        with self.assertRaisesRegex(lang.LangError, "Day is a date, not soon"):
            self.model(rules, 'answer j(a, soon) is yes on 2026-01-01 by a for a because "x"\n')

    def test_writing_types(self):
        program = self.model('unit hour "an hour"\n'
                             "fact f(A:party, B: USD/hour,\n    C: amount) = D: yes_or_no\n"
                             "    \"wrapped, with its gloss below\"\n    attested by A\n").program
        decl = program.facts["f"]
        self.assertEqual([str(t) for t in (*decl.types, decl.value_type)],
                         ["party", "USD/hour", "amount", "yes_or_no"])
        self.assertEqual(decl.gloss, "wrapped, with its gloss below")
        self.refuses("fact f(A: thing)\n    attested by A\n", "thing is not a type")
        self.refuses("fact f(A, A)\n    attested by A\n", "names an argument twice")

    def test_words_for_choices_and_arguments(self):
        # what a choice means, and what an argument is, said for whoever is asked; neither changes
        # what the type admits
        program = self.model('types Payer: symbol "who paid it, such as acme"\n'
                             'fact paid(P: party, Payer, Year: number "the year it was paid in") = Kind: one of (\n'
                             '        :wages "wages or salary", :tips)\n'
                             '    "a payment of a kind"\n    attested by P\n',
                             "event paid(ana, acme, 2026) = wages on 2026-01-01 attested by ana\n").program
        decl = program.facts["paid"]
        self.assertEqual([t.note for t in decl.types], ["", "who paid it, such as acme", "the year it was paid in"])
        kind = decl.value_type
        self.assertEqual((kind.label(Symbol("wages")), kind.label(Symbol("tips"))), ("wages or salary", "tips"))
        self.assertEqual(kind, parse_type(lang.Tokens("one of (:wages, :tips)", "t"), {}))   # the words aside, the same type
        self.assertEqual(decl.gloss, "a payment of a kind")         # words after the value's type are its gloss
        self.refuses("fact f(A: party) = K: one of (:a, :b, :a)\n    attested by A\n", "a choice is named twice")

    def test_how_a_fact_is_asked(self):
        program = self.model('fact paid(P: party, Year: number) = Amount: USD "paid in the year"\n'
                             '    asks "What did {P} pay in {Year}?"\n    attested by P\n'
                             'stub part(P: party) = Amount: USD "a part"\n    asks "How much of it is {P}\'s?"\n').program
        self.assertEqual(program.facts["paid"].asks, "What did {P} pay in {Year}?")
        self.assertEqual(program.terms["part"].asks, "How much of it is {P}'s?")
        self.refuses('fact f(A: party)\n    asks "Did {B}?"\n    attested by A\n', "f has no argument B to ask with")
        # and what answering none means, where it means something
        program = self.model('fact ends(P: party, Year: number) = Day: date "the last day, if not December 31"\n'
                             '    asks "When did {P\'s} {Year} end?" or "December 31, {Year}"\n    attested by P\n').program
        self.assertEqual(program.facts["ends"].asks_none, "December 31, {Year}")
        self.refuses('fact f(A: party)\n    asks "Did {A}?" or "No, {B\'s}"\n    attested by A\n', "f has no argument B to ask with")

    def test_the_rules_are_typed(self):
        program = lang.load(ROOT / "examples" / "ana" / "november.brac")
        untyped = [f"{p}.{a.name}" for p, d in program.facts.items()
                   for a, t in zip(d.atom.args, d.types) if t is None]
        self.assertEqual(untyped, ["paid.Period", "released.Period"])
