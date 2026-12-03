"""The interview: the questions that stand between a goal and its answer, asked down the rules."""

from bracton import lang
from bracton.engine import Model
from bracton.interview import Interview, Question
from bracton.values import Symbol
from tests.test_bracton import Files

LAW = '''public law "a small tax"

fact income(Person: party) = Amount: USD "income for the year"
    attested by Person
fact exempt(Person: party) "exempt from the tax"
    attested by Person
fact relief(Person: party, Kind: symbol) = Amount: USD "relief of a kind"
    attested by Person
fact rate_set(Year: number) = Rate: number "the rate the authority set"
    attested by :authority

rule 1 "ten percent of income"
    tax(P) = Income * 10%
    when
        income(P) = Income
        not exempt(P)

rule 2 "less relief, where there is income over $1,000"
    overrides 1
    tax(P) = max($0, Income * 10% - Relief)
    when
        income(P) = Income
        Income > $1,000
        not exempt(P)
        relief(P, _) = Relief
'''


class Asking(Files):
    def questions(self, *events, denied=()):
        self.write("law.brac", LAW)
        text = 'ledger books\nuse "law.brac"\n' + "".join(f"event {e} on 2026-04-15 attested by ana\n" for e in events)
        model = Model(lang.load(self.write("books.brac", text)))
        return model, Interview(model, denied).questions("tax", (Symbol("ana"),))

    def test_the_first_premise_first(self):
        _, asked = self.questions()
        self.assertEqual(asked, [Question("income", (Symbol("ana"),))])

    def test_a_failed_test_ends_the_rule(self):
        _, asked = self.questions("income(ana) = $500")
        self.assertEqual(asked, [Question("exempt", (Symbol("ana"),))])       # rule 2 needs over $1,000

    def test_an_argument_the_rules_leave_open_is_left_to_the_answer(self):
        _, asked = self.questions("income(ana) = $5,000", denied=[("exempt", (Symbol("ana"),))])
        self.assertEqual(asked, [Question("relief", (Symbol("ana"), None))])

    def test_none_left_and_decided(self):
        model, asked = self.questions("income(ana) = $5,000", "relief(ana, housing) = $100",
                                      denied=[("exempt", (Symbol("ana"),))])
        self.assertEqual(asked, [])
        self.assertEqual(str(model.cell("tax", (Symbol("ana"),)).winner.value), "$400.00")

    def test_yes_ends_what_rests_on_no(self):
        _, asked = self.questions("income(ana) = $5,000", "exempt(ana)")
        self.assertEqual(asked, [])

    def test_what_an_authority_attests_is_not_asked(self):
        self.assertFalse(Interview(self.questions()[0]).asked_of_person("rate_set"))
