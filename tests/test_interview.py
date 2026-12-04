"""The interview: the questions that stand between a goal and its answer, asked down the rules."""

from bracton import lang
from bracton.engine import Model
from bracton.interview import Interview, Question, wording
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
        self.assertEqual(asked, [])       # rule 2 takes one relief, not every one: no more is asked for
        self.assertEqual(str(model.cell("tax", (Symbol("ana"),)).winner.value), "$400.00")

    def test_yes_ends_what_rests_on_no(self):
        _, asked = self.questions("income(ana) = $5,000", "exempt(ana)")
        self.assertEqual(asked, [])

    def test_what_an_authority_attests_is_not_asked(self):
        self.assertFalse(Interview(self.questions()[0]).asked_of_person("rate_set"))


SUMMED = '''public law "a tax on every payment"

types Payer: symbol "who paid it"
fact paid(Person: party, Payer) = Amount: USD "a payment"
    asks "Was {Person} paid by {Payer}?"
    attested by Person
fact withheld(Person: party, Payer) = Amount: USD "what the payer withheld"
    attested by Person

rule 1 "ten percent of every payment, less what was withheld from it"
    tax(P) = Due
    when
        paid(P, _) = _
        Due = sum of owed(P, _)

rule 2 "on each payment"
    owed(P, S) = Amount * 10% - Withheld
    when
        paid(P, S) = Amount
        withheld(P, S) = Withheld

fact home(Person: party, Home: symbol) "a home the person keeps"
    attested by Person
fact approved(Person: party, Payer) "the payment was approved"
    attested by Person

rule 3 "ten dollars for each kind of credit"
    credits(P) = $10 * N
    when
        paid(P, _) = _
        N = count of credit(P, _)

rule 4 "a credit for keeping a home: one is enough"
    credit(P, :home)
    when
        home(P, _)

rule 5 "every approved payment, where there is one"
    approved_total(P) = Total
    when
        approved_paid(P, _) = _
        Total = sum of approved_paid(P, _)

rule 6 "a payment, approved"
    approved_paid(P, S) = Amount
    when
        paid(P, S) = Amount
        approved(P, S)
'''


class AskingForMore(Files):
    def questions(self, *events, denied=(), goal="tax"):
        self.write("law.brac", SUMMED)
        text = 'ledger books\nuse "law.brac"\n' + "".join(f"event {e} on 2026-04-15 attested by ana\n" for e in events)
        model = Model(lang.load(self.write("books.brac", text)))
        return model, Interview(model, denied).questions(goal, (Symbol("ana"),))

    def test_what_a_sum_is_taken_of_is_asked_until_there_is_no_more(self):
        _, asked = self.questions()
        self.assertEqual(asked, [Question("paid", (Symbol("ana"), None))])
        # one payer is not all of them: are there more? and, meanwhile, what turns on the one
        _, asked = self.questions("paid(ana, acme) = $1,000")
        self.assertEqual(asked, [Question("paid", (Symbol("ana"), None), more=True),
                                 Question("withheld", (Symbol("ana"), Symbol("acme")))])
        model, asked = self.questions("paid(ana, acme) = $1,000", "paid(ana, bolt) = $500",
                                      "withheld(ana, acme) = $40", "withheld(ana, bolt) = $10",
                                      denied=[("paid", (Symbol("ana"), None))])
        self.assertEqual(asked, [])
        self.assertEqual(str(model.cell("tax", (Symbol("ana"),)).winner.value), "$100.00")

    def test_only_what_is_counted(self):
        # the credits are counted, but a home is not what is counted: one is enough, and no more is asked
        _, asked = self.questions("paid(ana, acme) = $1,000", goal="credits")
        self.assertEqual(asked, [Question("home", (Symbol("ana"), None))])
        _, asked = self.questions("paid(ana, acme) = $1,000", "home(ana, flat)", goal="credits")
        self.assertEqual(asked, [])

    def test_what_a_sum_rests_on_is_asked_for_though_none_holds_yet(self):
        # acme's payment was not approved, so nothing is summed yet; there may still be another payer
        _, asked = self.questions("paid(ana, acme) = $1,000", denied=[("approved", (Symbol("ana"), Symbol("acme")))],
                                  goal="approved_total")
        self.assertEqual(asked, [Question("paid", (Symbol("ana"), None), more=True)])

    def test_the_question_in_words(self):
        model, _ = self.questions()
        self.assertEqual(wording(model.program, "paid", (Symbol("ana"), None)), "Was ana paid by who paid it?")
        self.assertEqual(wording(model.program, "paid", (Symbol("ana"), Symbol("acme_corp"))), "Was ana paid by acme corp?")
        self.assertEqual(wording(model.program, "withheld", (Symbol("ana"), None)), "what the payer withheld")
