"""What the language says more shortly: tables that fail loudly, rows for any value, premises
that ask only whether there is a value, keys taken from the rule set aside, and file types."""

from datetime import date
from bracton import lang
from bracton.engine import Model
from bracton.proof import verify
from bracton.values import Symbol
from tests.test_bracton import Files, usd

S = Symbol


class Shorter(Files):
    def test_a_table_that_says_where_it_stops(self):
        rules = ('fact worked(X) = Year\n    attested by X\n'
                 'table rates "the rate for the year" otherwise unencoded\n'
                 '    rate(Year) = Rate\n    row 2026 $10\n'
                 'rule 1\n    pay(X) = R\n    when\n        worked(X) = Y\n        rate(Y) = R\n'
                 'rule 2\n    unlisted(X)\n    when\n        worked(X) = Y\n        not rate(Y)\n')
        m = self.model(rules, "event worked(a) = 2026 on 2026-01-01 attested by a\n"
                              "event worked(b) = 2027 on 2027-01-01 attested by b\n")
        self.assertEqual(str(self.value(m, "pay", S("a"))), "$10.00")
        self.assertEqual(self.value(m, "pay", S("b")), "undecided")
        issue = next(iter(m.cell("pay", (S("b"),)).issues))
        self.assertEqual(issue.text, "not encoded: the rate for the year: rate(2027)")
        # nor does silence make "no rate" true
        self.assertEqual(self.value(m, "unlisted", S("b")), "undecided")
        self.assertIsNone(self.value(m, "unlisted", S("a")))

    def test_rows_for_any_value(self):
        rules = ('fact size(X) = Size\n    attested by X\n'
                 'table multiples\n    multiple(Year, Size) = M\n'
                 '    row 2026 _     2.25\n    row 2027 small 2.25\n    row 2027 large 2.5\n'
                 '    row 2028 _     2.5\n    row 2028 large 3\n'
                 'rule 1\n    m(X, Year) = M\n    when\n        size(X) = S\n        multiple(Year, S) = M\n'
                 '        M > 0\n')
        m = self.model(rules, "event size(a) = large on 2026-01-01 attested by a\n")
        got = {k[1]: v.winner.value for k, v in m.cells("m").items()}
        self.assertEqual({str(y): str(v) for y, v in got.items()}, {"2026": "9/4", "2027": "5/2", "2028": "3"})

    def test_a_conclusion_for_any_value(self):
        rules = ('fact size(X) = Size\n    attested by X\nfact yr(X) = Y\n    attested by X\n'
                 'rule later "from 2028, whatever the size"\n    multiple(Y, _) = 2.5\n'
                 '    when\n        yr(_) = Y\n        Y >= 2028\n'
                 'rule 1\n    m(X) = M\n    when\n        size(X) = S\n        yr(X) = Y\n        multiple(Y, S) = M\n')
        m = self.model(rules, "event size(a) = small on 2026-01-01 attested by a\n"
                              "event yr(a) = 2030 on 2026-01-01 attested by a\n")
        self.assertEqual(str(self.value(m, "m", S("a"))), "5/2")

    def test_has_a_value(self):
        rules = ('fact pay(X) = A\n    attested by X\n'
                 'rule 1\n    paid(X)\n    when\n        pay(X)\n'
                 'rule 2\n    unpaid(X)\n    when\n        pay(_)\n        X = :b\n        not pay(X)\n')
        m = self.model(rules, "event pay(a) = $5 on 2026-01-01 attested by a\n")
        self.assertTrue(self.value(m, "paid", S("a")))
        self.assertTrue(self.value(m, "unpaid", S("b")))

    def test_yes_or_no_still_means_yes(self):
        rules = ('fact ok(X) = V: yes_or_no\n    attested by X\n'
                 'rule 1\n    fine(X)\n    when\n        ok(X)\n')
        m = self.model(rules, "event ok(a) = no on 2026-01-01 attested by a\n"
                              "event ok(b) = yes on 2026-01-01 attested by b\n")
        self.assertIsNone(self.value(m, "fine", S("a")))
        self.assertTrue(self.value(m, "fine", S("b")))

    def test_a_key_from_the_rule_set_aside(self):
        rules = ('fact hours(E, W, Week) = H\n    attested by E\nfact exempt(E, W)\n    attested by E\n'
                 'rule 1 "overtime"\n    premium(E, W, Week) = H - 40\n    when\n        hours(E, W, Week) = H\n        H > 40\n'
                 'rule 2 "not for the exempt"\n    disapplies 1 for premium(E, W, Week)\n    when\n        exempt(E, W)\n')
        m = self.model(rules, "event hours(a, b, 2026-03-02) = 45 on 2026-03-08 attested by a\n"
                              "event hours(a, c, 2026-03-02) = 45 on 2026-03-08 attested by a\n"
                              "event exempt(a, b) on 2026-01-01 attested by a\n")
        self.assertIsNone(self.value(m, "premium", S("a"), S("b"), lang.date(2026, 3, 2)))
        self.assertEqual(self.value(m, "premium", S("a"), S("c"), lang.date(2026, 3, 2)), 5)

    def test_a_types_line(self):
        program = self.model('types Employer: party, Week: date, H: number\n'
                             'fact hours(Employer, Worker, Week) = H\n    attested by Employer\n'
                             'fact rate(Employer, Worker) = R: USD\n    attested by Employer\n').program
        self.assertEqual([str(t) if t else None for t in program.facts["hours"].types],
                         ["party", None, "date"])
        self.assertEqual(str(program.facts["hours"].value_type), "number")
        self.refuses('types A: party, A: date\n', "given a type twice")

    def test_dates(self):
        rules = ('fact paid(X) = Day\n    attested by X\n'
                 'rule 1\n    due_on(X) = month_end(add_months(quarter_end(D), 1))\n    when\n        paid(X) = D\n')
        m = self.model(rules, "event paid(a) = 2026-08-14 on 2026-08-14 attested by a\n"
                              "event paid(b) = 2026-12-31 on 2026-12-31 attested by b\n")
        self.assertEqual(str(self.value(m, "due_on", S("a"))), "2026-10-31")
        self.assertEqual(str(self.value(m, "due_on", S("b"))), "2027-01-31")

    def test_when_is_on_a_line_of_its_own(self):
        rule = 'fact f(X)\n    attested by X\nrule 1\n    p(X)\n{}'
        self.model(rule.format('    when\n        f(X)\n     from 2026-01-01 at 2026-06-01\n'))
        self.refuses(rule.format('    when f(X)\n'), "a line of its own")
        self.refuses(rule.format('    when\n    f(X)\n'), "indented under")
        self.refuses(rule.format('    when\n'), "no conditions")

    def test_rounding_down(self):
        rules = ('fact got(X) = V\n    attested by X\n'
                 'rule 1\n    kept(X) = floor(V, $50)\n    when\n        got(X) = V\n'
                 'rule 2\n    tens(X) = floor(V / $1, 10)\n    when\n        got(X) = V\n')
        m = self.model(rules, "event got(a) = $1,249.99 on 2026-01-01 attested by a\n"
                              "event got(b) = $1,250 on 2026-01-01 attested by b\n"
                              "event got(c) = -$1 on 2026-01-01 attested by c\n"
                              "event got(d) = 40 on 2026-01-01 attested by d\n")
        self.assertEqual([str(self.value(m, "kept", S(x))) for x in "abc"], ["$1,200.00", "$1,250.00", "-$50.00"])
        self.assertEqual(self.value(m, "tens", S("a")), 1240)
        self.assertEqual({i.kind for i in m.cell("kept", (S("d"),)).issues}, {"error"})    # a number by dollars

    def test_a_quotation_mark_in_a_string(self):
        rules = ('fact said(X) = Words: text\n    "what ""X"" said"\n    attested by X\n'
                 'rule 1 "the term ""wages"" means"\n    cites "the term ""wages"" means"\n'
                 '    heard(X) = W\n    when\n        said(X) = W\n'
                 'rule 2\n    empty(X) = ""\n    when\n        said(X) = _\n')
        m = self.model(rules, 'event said(a) = "no, ""never"" # not a comment" on 2026-01-01 attested by a  # one\n')
        self.assertEqual(self.value(m, "heard", S("a")), 'no, "never" # not a comment')
        self.assertEqual(self.value(m, "empty", S("a")), "")
        rule = m.program.rules[0]
        self.assertEqual((rule.gloss, rule.cites[0].words), ('the term "wages" means',) * 2)
        self.assertEqual(m.program.facts["said"].gloss, 'what "X" said')
        self.refuses('fact f(X)\n    "an open ""quotation\n    attested by X\n', "cannot read")


class Aggregates(Files):
    RULES = ('fact lot(X, Day) = N\n    attested by X\n'
             'rule least\n    least(X) = M\n    when\n        lot(X, _)\n        M = min of lot(X, _)\n'
             'rule most\n    most(X) = M\n    when\n        lot(X, _)\n        M = max of lot(X, _)\n'
             'rule how-many\n    lots(X) = N\n    when\n        lot(X, _)\n        N = count of lot(X, _)\n'
             'rule last\n    last(X) = V\n    when\n        lot(X, _)\n        V = latest of lot(X, D) by D\n'
             'rule early\n    early(X) = V\n    when\n        lot(X, _)\n        V = min of lot(X, D) where D < 2026-02-01\n')
    EVENTS = ("event lot(a, 2026-01-10) = 200 on 2026-01-10 attested by a\n"
              "event lot(a, 2026-03-01) = 150 on 2026-03-01 attested by a\n"
              "event lot(a, 2026-05-01) = 25 on 2026-05-01 attested by a\n")

    def test_kinds(self):
        m = self.model(self.RULES, self.EVENTS)
        got = {p: m.cell(p, (S("a"),)).winner.value for p in ("least", "most", "lots", "last", "early")}
        self.assertEqual({k: str(v) for k, v in got.items()},
                         {"least": "25", "most": "200", "lots": "3", "last": "25", "early": "200"})
        for p in got:
            verify(m, m.cell(p, (S("a"),)).winner)

    def test_nothing_to_take(self):
        m = self.model(self.RULES, "event lot(a, 2026-03-01) = 150 on 2026-03-01 attested by a\n")
        self.assertEqual(m.cell("early", (S("a"),)).holding, [])     # it failed: nothing to take

    def test_an_undecided_member(self):
        m = self.model(self.RULES, self.EVENTS + "event lot(a, 2026-05-01) = 30 on 2026-05-01 attested by a\n")
        self.assertTrue(m.cell("least", (S("a"),)).undecided)


class Amounts(Files):
    RULES = ('fact board(E, W) = Cost\n    attested by E\n'
             'judgment fair_value(E, W) = Value: USD "What is the fair value of the board {E} gives {W}?"\n'
             '    answered by E\n    open to W\n    settled by :court\n'
             'rule credit\n    credit(E, W) = min(Cost, V)\n    when\n        board(E, W) = Cost\n'
             '        judged fair_value(E, W) = V\n')

    def test_unanswered_then_answered(self):
        events = "event board(a, b) = $90 on 2026-01-01 attested by a\n"
        m = self.model(self.RULES, events)
        cell = m.cell("credit", (S("a"), S("b")))
        self.assertTrue(cell.undecided)
        self.assertEqual({i.kind for i in cell.issues}, {"judgment"})
        m = self.model(self.RULES, events + 'answer fair_value(a, b) is $75 on 2026-02-01 by x for a because "rent nearby"\n')
        winner = m.cell("credit", (S("a"), S("b"))).winner
        self.assertEqual(str(winner.value), "$75.00")
        verify(m, winner)

    def test_refused(self):
        with self.assertRaisesRegex(lang.LangError, "answered with a value, not yes or no"):
            self.model(self.RULES, 'answer fair_value(a, b) is yes on 2026-02-01 by x for a because "y"\n')
        with self.assertRaisesRegex(lang.LangError, "Value is an amount in USD, not 75"):
            self.model(self.RULES, 'answer fair_value(a, b) is 75 on 2026-02-01 by x for a because "y"\n')
        self.refuses(self.RULES.replace("judged fair_value(E, W) = V", "judged fair_value(E, W)"),
                     "answered with a value: write judged")


class OverTime(Files):
    """Something that rests on itself at earlier times: a balance carried from year to year."""
    RULES = ('fact earned(X, Year: number) = N\n    attested by X\nfact used(X, Year: number) = N\n    attested by X\n'
             'term balance(X, Year) = N over Year "what is left at the end of the year"\n'
             'rule first\n    balance(X, Y) = E - U\n    when\n        earned(X, Y) = E\n        U = sum of used(X, Y)\n'
             'rule carried "up to 40 carries over"\n    overrides first\n'
             '    balance(X, Y) = min(Last, 40) + E - U\n    when\n        earned(X, Y) = E\n'
             '        U = sum of used(X, Y)\n        balance(X, Y - 1) = Last\n')
    EVENTS = ("event earned(a, 2025) = 50 on 2025-12-31 attested by a\n"
              "event used(a, 2025) = 5 on 2025-12-31 attested by a\n"
              "event earned(a, 2026) = 40 on 2026-12-31 attested by a\n"
              "event earned(a, 2027) = 10 on 2027-12-31 attested by a\n"
              "event used(a, 2027) = 30 on 2027-12-31 attested by a\n")

    def test_year_on_year(self):
        m = self.model(self.RULES, self.EVENTS)
        got = {int(k[1]): c.winner.value for k, c in m.cells("balance").items()}
        self.assertEqual({y: int(v) for y, v in got.items()}, {2025: 45, 2026: 80, 2027: 20})
        for c in m.cells("balance").values():
            verify(m, c.winner)

    def test_only_what_is_earlier(self):
        rules = self.RULES.replace("balance(X, Y - 1) = Last", "balance(X, Y) = Last")
        m = self.model(rules, self.EVENTS)
        self.assertTrue(any("only earlier values may be read" in w for w in m.warnings))

    def test_the_time_first(self):
        rules = self.RULES.replace("    when\n        earned(X, Y) = E\n        U = sum of used(X, Y)\n        balance(X, Y - 1) = Last\n",
                                   "    when\n        balance(X, Z) = Last\n        Y = Z + 1\n        earned(X, Y) = E\n        U = sum of used(X, Y)\n")
        self.refuses(rules, "reads balance before it knows Y")

    def test_not_without_over(self):
        self.refuses(self.RULES.replace(' over Year', ''), "circular definition")
        self.refuses(self.RULES.replace('over Year', 'over When'), "no argument When")


class Periods(Files):
    def test_quarters_and_months(self):
        rules = ('fact paid(X) = Day\n    attested by X\n'
                 'rule 1\n    owes(X, :esd, :premiums, quarter_of(D)) = $10  due month_end(add_months(end(quarter_of(D)), 1))\n'
                 '    when\n        paid(X) = D\n'
                 'rule 2\n    next(X) = quarter_of(D) + 1\n    when\n        paid(X) = D\n')
        m = self.model(rules, "event paid(a) = 2026-11-14 on 2026-11-14 attested by a\n")
        (key, cell), = m.obligations()
        self.assertEqual((str(key[3]), str(cell.winner.due)), ("2026-Q4", "2027-01-31"))
        self.assertEqual(str(m.cell("next", (S("a"),)).winner.value), "2027-Q1")

    def test_written_and_typed(self):
        rules = 'fact q(X, P: period)\n    attested by X\n'
        self.model(rules, "event q(a, 2026-Q3) on 2026-07-01 attested by a\n"
                          "event q(a, 2026-11) on 2026-11-01 attested by a\n")
        with self.assertRaisesRegex(lang.LangError, "P is a month, a quarter or a span of days"):
            self.model(rules, "event q(a, 2026-07-01) on 2026-07-01 attested by a\n")
        self.refuses("rule 1\n    p(2026-13)\n", "not a month")


class Projects(Files):
    """`use` by name: one file, under the directory that holds bracton.toml."""

    TOML = 'name = "shop"\ndescription = "A corner shop"\nbracton = "0.1"\n'
    LAW = 'public law "the law"\nfact worked(X)\n    attested by X\nrule 1\n    paid(X)\n    when\n        worked(X)\n'
    LEDGER = 'ledger l\nuse rules.law\nevent worked(a) on 2026-01-01 attested by a\n'

    def project(self, toml=TOML, ledger=LEDGER):
        if toml is not None:
            self.write("bracton.toml", toml)
        (self.dir / "rules").mkdir(exist_ok=True)
        (self.dir / "books" / "2026").mkdir(parents=True, exist_ok=True)
        self.write("rules/law.brac", self.LAW)
        return self.write("books/2026/ledger.brac", ledger)

    def refused(self, saying, **given):
        with self.assertRaisesRegex(lang.LangError, saying):
            lang.load(self.project(**given))

    def test_a_name_is_a_file_under_the_root(self):
        program = lang.load(self.project())
        self.assertEqual([s.name for s in program.sources], ["law", "l"])
        self.assertEqual([p.name for p in program.projects.values()], ["shop"])

    def test_nothing_is_searched_for(self):
        # law.brac is beside nothing that uses it by a shorter name: `use law` is the root's law.brac
        self.refused("no such file: law.brac, in the project shop", ledger=self.LEDGER.replace("rules.law", "law"))

    def test_a_name_needs_a_project(self):
        self.refused("needs a project, and there is no bracton.toml", toml=None)

    def test_a_path_in_quotes_needs_none(self):
        program = lang.load(self.project(toml=None, ledger=self.LEDGER.replace("rules.law", '"../../rules/law.brac"')))
        self.assertEqual(program.projects, {})

    def test_what_bracton_toml_must_say(self):
        for toml, saying in (
                ("", "name is required"),
                ('name = "shop"\nbracton = "0.1"\n', "description is required"),
                ('name = "shop"\ndescription = "A shop"\n', "bracton is required"),
                (self.TOML + 'colour = "red"\n', "colour is not known here"),
                (self.TOML.replace('"shop"', '"corner shop"'), "name is a name"),
                (self.TOML.replace('"0.1"', '"new"'), "the version of the language"),
                (self.TOML.replace('"0.1"', '"99.0"'), "written in Bracton 99.0"),
                ("name = ", "bracton.toml: ")):
            with self.subTest(toml=toml), self.assertRaisesRegex(lang.LangError, saying):
                lang.load(self.project(toml=toml))

    def test_what_use_takes(self):
        self.refused("use takes a name", ledger=self.LEDGER.replace("rules.law", "rules/law"))
        self.refused("use takes a name", ledger=self.LEDGER.replace("rules.law", "rules..law"))


class Together(Files):
    """Terms over a year that rest on each other: a balance and what is used of it, each year."""
    RULES = ('fact earned(X, Year: number) = N\n    attested by X\nfact wanted(X, Year: number) = N\n    attested by X\n'
             'term balance(X, Year) = N over Year "what is left at the end of the year"\n'
             'term used(X, Year) = N over Year "what is used in the year: what is wanted, up to what there is"\n'
             'rule use\n    used(X, Y) = min(W, E + Last)\n    when\n        earned(X, Y) = E\n'
             '        wanted(X, Y) = W\n        Last = sum of balance(X, Y - 1)\n'
             'rule left\n    balance(X, Y) = Last + E - U\n    when\n        earned(X, Y) = E\n'
             '        used(X, Y) = U\n        Last = sum of balance(X, Y - 1)\n')
    EVENTS = ("event earned(a, 2025) = 50 on 2025-12-31 attested by a\nevent wanted(a, 2025) = 20 on 2025-12-31 attested by a\n"
              "event earned(a, 2026) = 10 on 2026-12-31 attested by a\nevent wanted(a, 2026) = 70 on 2026-12-31 attested by a\n")

    def test_each_year_in_turn(self):
        m = self.model(self.RULES, self.EVENTS)
        self.assertEqual({int(k[1]): int(c.winner.value) for k, c in m.cells("balance").items()}, {2025: 30, 2026: 0})
        self.assertEqual({int(k[1]): int(c.winner.value) for k, c in m.cells("used").items()}, {2025: 20, 2026: 40})
        for pred in ("balance", "used"):
            for c in m.cells(pred).values():
                verify(m, c.winner)

    def test_not_round_at_the_same_time(self):
        rules = self.RULES.replace("        wanted(X, Y) = W\n        Last = sum of balance(X, Y - 1)\n",
                                   "        wanted(X, Y) = W\n        Last = sum of balance(X, Y)\n")
        m = self.model(rules, self.EVENTS)
        self.assertEqual(self.value(m, "used", S("a"), 2025), "undecided")
        self.assertIn("only earlier values may be read",
                      " ".join(i.text for i in m.cell("used", (S("a"), 2025)).issues))

    def test_only_terms_over_a_time(self):
        self.refuses(self.RULES.replace(' = N over Year "what is used', ' = N "what is used'), "circular definition")

    def test_the_time_first(self):
        rules = self.RULES.replace("    when\n        earned(X, Y) = E\n        used(X, Y) = U\n",
                                   "    when\n        used(X, Y) = U\n        earned(X, Y) = E\n")
        self.refuses(rules, "reads used before it knows Y")


class Newer(Files):
    def test_a_term_worked_out_for_what_it_is_given(self):
        """A rule whose premises leave its conclusion's arguments open is a function of them: worked
        out for the arguments it is read with. It may be read as a premise or in an expression."""
        rules = ('fact index(Year: number) = N\n    attested by :bureau\n'
                 'fact paid(X, Year: number) = A\n    attested by X\n'
                 'term factor(Base: number, Year: number) = F "the index for the year before, over the base year\'s"\n'
                 'rule factor\n    factor(B, Y) = index(Y - 1) / index(B)\n'
                 'rule 1\n    adjusted(X, Y) = A * factor(2020, Y)\n    when\n        paid(X, Y) = A\n'
                 'rule 2\n    big(X, Y)\n    when\n        paid(X, Y) = A\n        factor(2020, Y) = F\n        A * F > $105\n')
        m = self.model(rules, "event index(2020) = 100 on 2021-01-01 attested by bureau\n"
                              "event index(2023) = 110 on 2024-01-01 attested by bureau\n"
                              "event paid(a, 2024) = $100 on 2024-12-31 attested by a\n"
                              "event paid(a, 2030) = $100 on 2030-12-31 attested by a\n")
        self.assertEqual(str(self.value(m, "adjusted", S("a"), 2024)), "$110.00")
        self.assertTrue(self.value(m, "big", S("a"), 2024))
        for pred in ("adjusted", "big"):
            verify(m, m.cell(pred, (S("a"), 2024)).winner)
        self.assertEqual(str(self.value(m, "factor", 2020, 2024)), "11/10")
        # no index for 2029: no factor, so nothing adjusted
        self.assertIsNone(self.value(m, "adjusted", S("a"), 2030))
        self.refuses(rules.replace("factor(2020, Y) = F", "factor(_, Y) = F"), "read with all of them")
        self.refuses(rules.replace("A * factor(2020, Y)", "A * factor(_, Y)"), "with all its arguments")
        # a rule that leaves its conclusion open, which nothing reads, is a mistake, as ever
        self.refuses(rules + 'rule 3\n    loose(X)\n    when\n        paid(_, _) = _\n', "X has no value in the conclusion")

    def test_a_term_worked_out_for_many_is_found_for_each(self):
        """Read for one party after another, a term worked out for its arguments finds each, though
        its table had been indexed by party before the later ones were worked out."""
        rules = ('fact born(P: party) = D: date\n    attested by P\n'
                 'fact year_of(P: party, Year: number)\n    attested by P\n'
                 'term year_end(P: party, Year: number) = D: date "the last day of the year"\n'
                 'fact closes_early(P: party, Year: number)\n    attested by P\n'
                 'rule year_end\n    year_end(P, Y) = day(Y, 12, 31)\n    when\n        not closes_early(P, Y)\n'
                 'rule old\n    old(P, Y)\n    when\n        year_of(P, Y)\n        born(P) = B\n        year_end(P, Y) = E\n'
                 '        add_months(B, 780) <= E\n')
        people = [f"p{i}" for i in range(12)]
        m = self.model(rules, "".join(f"event born({p}) = 1950-01-01 on 2025-01-01 attested by {p}\n"
                                      f"event year_of({p}, 2024) on 2025-01-01 attested by {p}\n" for p in people))
        self.assertEqual([p for p in people if self.value(m, "old", S(p), 2024)], people)

    def test_conditions(self):
        rules = ('fact a(X) = N: number\n    attested by X\nfact b(X) = N: number\n    attested by X\n'
                 'fact spent(X, Y: number) = A\n    attested by X\n'
                 'rule 1\n    either(X)\n    when\n        a(X) = A\n        b(X) = B\n        A > 5 and B > 5 or (A < 0 or B < 0) and A != B\n'
                 'rule 2\n    n(X) = count of spent(X, Y) = S where S > $0 and (Y < 2000 or Y > 2020)\n    when\n        a(X) = _\n'
                 'rule 3\n    none(X)\n    when\n        a(X) = _\n        not spent(X, Y) = S where S > $100 or Y = 1999\n')
        m = self.model(rules, "event a(p) = 6 on 2026-01-01 attested by p\nevent b(p) = 7 on 2026-01-01 attested by p\n"
                              "event a(q) = -1 on 2026-01-01 attested by q\nevent b(q) = 3 on 2026-01-01 attested by q\n"
                              "event a(r) = 6 on 2026-01-01 attested by r\nevent b(r) = 3 on 2026-01-01 attested by r\n"
                              "event spent(p, 1999) = $5 on 2026-01-01 attested by p\nevent spent(p, 2010) = $5 on 2026-01-01 attested by p\n"
                              "event spent(p, 2021) = $5 on 2026-01-01 attested by p\nevent spent(q, 2010) = $5 on 2026-01-01 attested by q\n")
        self.assertEqual([bool(self.value(m, "either", S(x))) for x in "pqr"], [True, True, False])
        self.assertEqual(self.value(m, "n", S("p")), 2)
        self.assertEqual([bool(self.value(m, "none", S(x))) for x in "pq"], [False, True])
        for x in "pq":
            verify(m, m.cell("either", (S(x),)).winner)

    def test_expect_undecided(self):
        self.write("rules.brac", 'public law\nfact paid(X) = A\n    attested by X\n'
                   'rule 1 "the rate for 2020 is not encoded"\n    tax(X) = unencoded\n    when\n        paid(X) = _\n')
        case = self.write("case.brac", 'case c "c"\nuse "rules.brac"\n'
                          'event paid(a) = $5 on 2026-01-01 attested by a\n'
                          'expect undecided tax(a) because "rate for 2020"\n')
        from bracton.proof import unmet
        self.assertEqual(list(unmet(Model(lang.load(case)))), [])
        case.write_text(case.read_text().replace('"rate for 2020"', '"rate for 2021"'))
        self.assertIn("not on", list(unmet(Model(lang.load(case))))[0][1])

    def test_an_aggregate_that_tests_its_value(self):
        rules = ('fact spent(X, Year: number) = A\n    attested by X\n'
                 'rule 1\n    years(X) = N\n    when\n        spent(X, _) = _\n'
                 '        N = count of spent(X, Y) = A where A > $0 and Y > 2020\n')
        m = self.model(rules, "event spent(a, 2020) = $5 on 2026-01-01 attested by a\n"
                              "event spent(a, 2021) = $0 on 2026-01-01 attested by a\n"
                              "event spent(a, 2022) = $7 on 2026-01-01 attested by a\n")
        self.assertEqual(self.value(m, "years", S("a")), 1)
        verify(m, m.cell("years", (S("a"),)).winner)

    def test_a_fraction_in_a_table_and_cites_among_rows(self):
        rules = ('table parts\n    part(N) = F\n    cites 1(a) "a sixth"\n    row 1 1/6\n    row 2 1/6\n'
                 '    cites 1(b) "a third"\n    row 3 1/3\n')
        self.write("rules.brac", "public law\n" + rules)
        program = lang.load(self.dir / "rules.brac")
        got = {r.head.args[0].value: (r.head.value.value, [c.place for c in r.cites]) for r in program.rules}
        self.assertEqual({int(k): (str(v), c) for k, (v, c) in got.items()},
                         {1: ("1/6", ["1(a)"]), 2: ("1/6", ["1(a)"]), 3: ("1/3", ["1(b)"])})

    def test_no_arguments(self):
        rules = ('fact year_found() = Year: number\n    attested by :secretary\n'
                 'fact built(X) = Year: number\n    attested by X\n'
                 'rule 1\n    late(X)\n    when\n        built(X) = B\n        year_found() = F\n        B > F\n')
        m = self.model(rules, "event year_found() = 2033 on 2034-01-01 attested by secretary\n"
                              "event built(a) = 2035 on 2035-01-01 attested by a\n")
        self.assertTrue(self.value(m, "late", S("a")))

    def test_or(self):
        rules = ('fact first(X) = Year: number\n    attested by X\nfact years(X) = N: number\n    attested by X\n'
                 'rule 1\n    startup(X)\n    when\n        first(X) = F\n        years(X) = N\n        F > 1983 or N < 3\n')
        m = self.model(rules, "event first(a) = 1980 on 2026-01-01 attested by a\nevent years(a) = 2 on 2026-01-01 attested by a\n"
                              "event first(b) = 1980 on 2026-01-01 attested by b\nevent years(b) = 4 on 2026-01-01 attested by b\n")
        self.assertTrue(self.value(m, "startup", S("a")))
        self.assertIsNone(self.value(m, "startup", S("b")))
        verify(m, m.cell("startup", (S("a"),)).winner)
        self.refuses(rules.replace("F > 1983 or N < 3", "F > 1983 or Z < 3"), "Z has no value")

    def test_words_of_the_language_as_symbols_where_nothing_is_a_variable(self):
        rules = 'fact kind(X) = K\n    attested by X\nrule 1\n    units(X)\n    when\n        kind(X) = :unit\n'
        m = self.model(rules, "event kind(unit) = unit on 2026-01-01 attested by unit\n")
        self.assertTrue(self.value(m, "units", S("unit")))

    def test_spans(self):
        rules = ('fact fiscal(X) = P: period\n    attested by X\n'
                 'rule 1\n    after(X) = overlap(P, span(2018-01-01, end(P)))\n    when\n        fiscal(X) = P\n'
                 'rule 2\n    length(X) = days(P)\n    when\n        fiscal(X) = P\n'
                 'rule 3\n    in_2018(X) = overlap(P, calendar_year(2018))\n    when\n        fiscal(X) = P\n')
        m = self.model(rules, "event fiscal(a) = 2017-07-01..2018-06-30 on 2018-07-01 attested by a\n")
        self.assertEqual((self.value(m, "after", S("a")), self.value(m, "length", S("a")),
                          self.value(m, "in_2018", S("a"))), (181, 365, 181))
        self.refuses(rules + "rule 4\n    bad(X)\n    when\n        fiscal(X) = P\n        P = 2018-07-01..2018-06-30\n",
                     "cannot end")


class Stubs(Files):
    RULES = ('stub taxable_income(X, Year: number) = A "taxable income (section 63), not encoded"\n'
             'rule 1\n    tax(X, Y) = I * 10%\n    when\n        taxable_income(X, Y) = I\n')

    def test_assumed(self):
        m = self.model(self.RULES, 'assume taxable_income(a, 2018) = $50,000 because "the return says so"\n')
        self.assertEqual(str(self.value(m, "tax", S("a"), 2018)), "$5,000.00")
        verify(m, m.cell("tax", (S("a"), 2018)).winner)
        from bracton.proof import render
        lines = [line for line, _ in render(m, m.cell("tax", (S("a"), 2018)).winner, with_rules=True)]
        self.assertTrue(any("assumed: its law is not encoded, because the return says so" in l for l in lines))
        # nothing assumed: there is none
        self.assertIsNone(self.value(self.model(self.RULES), "tax", S("a"), 2018))

    def test_refused(self):
        self.refuses(self.RULES + 'rule 2\n    taxable_income(X, Y) = $1\n    when\n        tax(X, Y) = _\n',
                     "is a stub")
        with self.assertRaisesRegex(lang.LangError, "only a stub may be assumed"):
            self.model('fact income(X) = A\n    attested by X\n', "assume income(a) = $5\n")
        with self.assertRaisesRegex(lang.LangError, "cannot hold a assume"):
            self.model(self.RULES + "assume taxable_income(a, 2018) = $5\n")


class Contradictions(Files):
    """Premises the law says cannot all be so: each is undecided, and so is all that rests on it."""
    KINDS = ('types T: party, Y: number, A: USD\n'
             'fact individual(T) "an individual"\n    attested by T\n'
             'fact trust_deed(T) "a deed of trust"\n    attested by T\n'
             'fact estate(T) "an estate"\n    attested by T\n'
             'fact member(T) "a member of a business"\n    attested by T\n'
             'fact income(T, Y) = A "income"\n    attested by T\n'
             'judgment conserving(T) "Does {T} hold property to conserve it?"\n'
             '    answered by T\n    open to :secretary\n    settled by :court\n'
             'rule trust "a trust: a deed, to conserve property"\n    trust(T)\n    when\n'
             '        trust_deed(T)\n        judged conserving(T)\n'
             'exclusive kinds "an individual, a trust or an estate, and not two of them"\n'
             '    individual(T)\n    trust(T)\n    estate(T)\n'
             'rule tax "a tax on an individual"\n    tax(T, Y) = A * 10%\n    when\n'
             '        individual(T)\n        income(T, Y) = A\n'
             'rule other "a tax on the rest"\n    other_tax(T, Y) = A * 20%\n    when\n'
             '        income(T, Y) = A\n        not individual(T)\n')

    @staticmethod
    def events(who, *facts):
        return "".join(f"event {f}({who}) on 2026-01-01 attested by {who}\n" for f in facts) + \
            f"event income({who}, 2025) = $100 on 2026-01-01 attested by {who}\n"

    YES = 'answer conserving(ana) is yes on 2026-01-02 by ana for ana because "x"\n'
    NO = 'answer conserving(ana) is no on 2026-01-02 by ana for ana because "x"\n'

    def issues(self, m, pred, *args):
        return " ".join(sorted(i.text for i in m.cell(pred, args).issues))

    def test_both_so(self):
        m = self.model(self.KINDS, self.events("ana", "individual", "trust_deed") + self.YES
                       + self.events("bo", "individual"))
        for pred, args in (("individual", (S("ana"),)), ("trust", (S("ana"),)),
                           ("tax", (S("ana"), 2025)), ("other_tax", (S("ana"), 2025))):
            self.assertEqual(self.value(m, pred, *args), "undecided", pred)
            self.assertIn("individual(ana) and trust(ana) cannot both be so (law/kinds",
                          self.issues(m, pred, *args))
        self.assertEqual([i.kind for i in m.cell("tax", (S("ana"), 2025)).issues], ["inconsistent"])
        # one who is only an individual is not touched
        self.assertEqual(str(self.value(m, "tax", S("bo"), 2025)), "$10.00")
        self.assertIsNone(self.value(m, "other_tax", S("bo"), 2025))
        verify(m, m.cell("tax", (S("bo"), 2025)).winner)
        [v] = m.violations
        self.assertTrue(v.certain)
        from bracton.proof import render
        lines = render(m, v)
        self.assertEqual(lines[0], "contradiction law/kinds")
        self.assertIn("  individual(ana)    [attested by ana, 2026-01-01]", lines)
        self.assertTrue(any("conserving(ana)?  yes: judged by ana" in l for l in lines))

    def test_as_what_is_open_goes(self):
        """Whatever is called decided comes out the same however the open questions go."""
        events = self.events("ana", "individual", "trust_deed")
        m = self.model(self.KINDS, events)
        self.assertEqual(self.value(m, "tax", S("ana"), 2025), "undecided")
        said = self.issues(m, "tax", S("ana"), 2025)
        self.assertIn("Does ana hold property to conserve it?", said)
        self.assertIn("individual(ana) and trust(ana) may both be so, which cannot be", said)
        self.assertFalse(m.violations[0].certain)
        self.assertEqual(str(self.value(self.model(self.KINDS, events + self.NO), "tax", S("ana"), 2025)), "$10.00")
        self.assertEqual(self.value(self.model(self.KINDS, events + self.YES), "tax", S("ana"), 2025), "undecided")

    def test_round_after_round(self):
        """What a contradiction leaves undecided may bring another within reach."""
        rules = self.KINDS + ('rule nonperson "a trust that is not an individual"\n    nonperson(T)\n    when\n'
                              '        trust(T)\n        not individual(T)\n'
                              'contradiction no-members "what is not a person has no members"\n    when\n'
                              '        nonperson(T)\n        member(T)\n')
        m = self.model(rules, self.events("ana", "individual", "trust_deed", "member") + self.YES)
        self.assertEqual(self.value(m, "member", S("ana")), "undecided")
        self.assertIn("nonperson(ana) and member(ana) may both be so", self.issues(m, "member", S("ana")))
        self.assertEqual(len(m.violations), 2)

    def test_conditions(self):
        rules = ('fact spouse(T: party, P: party) "a spouse"\n    attested by T\n'
                 'fact age(T: party) = N: number "age in years"\n    attested by T\n'
                 'contradiction spouses "no more than one spouse at once"\n    when\n'
                 '        spouse(T, _)\n        N = count of spouse(T, _)\n        N > 1\n'
                 'contradiction age "an age is not less than nothing"\n    when\n'
                 '        age(_) = N\n        N < 0\n')
        m = self.model(rules, "".join(f"event spouse(ana, {p}) on 2026-01-01 attested by ana\n" for p in ("bo", "cy"))
                       + "event spouse(dee, bo) on 2026-01-01 attested by dee\n"
                       + "event age(ana) = -1 on 2026-01-01 attested by ana\n"
                       + "event age(dee) = 30 on 2026-01-01 attested by dee\n")
        self.assertEqual(self.value(m, "spouse", S("ana"), S("bo")), "undecided")
        self.assertEqual(self.value(m, "spouse", S("ana"), S("cy")), "undecided")
        self.assertIs(self.value(m, "spouse", S("dee"), S("bo")), True)
        self.assertIn("age(ana) = -1 cannot be so (law/age", self.issues(m, "age", S("ana")))
        self.assertEqual(str(self.value(m, "age", S("dee"))), "30")

    def test_not_asked(self):
        """An individual is not asked whether it is also an estate."""
        from bracton.interview import Interview
        rules = self.KINDS + 'rule estate-tax "a tax on an estate"\n    estate_tax(T)\n    when\n        estate(T)\n'
        asked = lambda events: [q.pred for q in Interview(self.model(rules, events)).questions("estate_tax", (S("ana"),))]
        self.assertEqual(asked(""), ["estate"])
        self.assertEqual(asked(self.events("ana", "individual")), [])
        # where the other premise is still open, the question stands
        self.assertEqual(asked(self.events("ana", "trust_deed")), ["estate"])

    def test_refused(self):
        self.refuses(self.KINDS + 'contradiction c\n    when\n        individual(T)\n        not estate(T)\n',
                     "contradiction c rests on what is not so")
        self.refuses(self.KINDS + 'exclusive e\n    individual(T)\n', "fewer than two")
        self.refuses(self.KINDS + 'exclusive e\n    individual(T)\n    corporation(T)\n',
                     "nothing declares or concludes corporation")
        self.refuses(self.KINDS + 'exclusive e\n    individual(T)\n    income(T)\n', "income takes 2 argument")
        self.refuses(self.KINDS + 'exclusive e\n    individual(T)\n    income(P, _) = _\n', "written only once")
        self.refuses(self.KINDS + 'contradiction c\n    individual(T)\n', "`when` goes on a line of its own")
        self.refuses(self.KINDS + 'contradiction c\n    when\n        1 > 0\n', "reads nothing")
        with self.assertRaisesRegex(lang.LangError, "cannot hold a contradiction"):
            self.model(self.KINDS, 'contradiction c\n    when\n        individual(ana)\n')


class EventsFromCsv(Files):
    """`events NAME from "file.csv"`: an event for each row, the columns named as the fact's
    declaration names its arguments and value, each cell read as the declaration types it."""
    RULES = ('types Shop: party, Day: date, Paid: USD\n'
             'fact paid(Shop, Day) = Paid "what the shop paid that day"\n    attested by Shop or :bank\n'
             'fact opened(Shop, Day) "the shop opened that day"\n    attested by Shop\n'
             'fact note(Shop) = Words: text "what the shop says of itself"\n    attested by Shop\n'
             'rule total "all it paid"\n    total(Shop) = T\n    when\n'
             '        paid(Shop, _) = _\n        T = sum of paid(Shop, _)\n')

    def run_with(self, block, csv):
        self.write("rows.csv", csv)
        return self.model(self.RULES, block)

    def test_rows_are_events(self):
        m = self.run_with('events paid from "rows.csv"\n    attested by bank via "statement"\n',
                          "Shop,Day,Paid,on\nana,2026-01-02,12.50,2026-01-03\nana,2026-01-05,$7.50,2026-01-06\n")
        self.assertEqual(self.value(m, "total", S("ana")), usd("20"))
        e = m.program.events[0]
        self.assertEqual((e.on, e.where), (date(2026, 1, 3), "rows.csv:2"))
        self.assertEqual(e.attested, ((S("bank"), "statement"),))

    def test_columns_in_any_order_with_one_day(self):
        m = self.run_with('events paid from "rows.csv" on 2026-02-01\n    attested by bank\n',
                          "Paid,Day,Shop\n3,2026-01-02,ana\n\n4,2026-01-03,ana\n")
        self.assertEqual(self.value(m, "total", S("ana")), usd("7"))
        self.assertEqual({e.on for e in m.program.events}, {date(2026, 2, 1)})

    def test_day_from_a_column(self):
        m = self.run_with('events paid from "rows.csv" on Day\n    attested by bank\n',
                          "Shop,Day,Paid\nana,2026-01-02,3\n")
        self.assertEqual(m.program.events[0].on, date(2026, 1, 2))

    def test_no_value_and_text(self):
        self.write("notes.csv", 'Shop,Words\nana,"open late, mostly"\n')
        m = self.run_with('events opened from "rows.csv" on 2026-02-01\n    attested by ana\n'
                          'events note from "notes.csv" on 2026-02-01\n    attested by ana\n',
                          "Shop,Day\nana,2026-01-02\n")
        self.assertTrue(self.value(m, "opened", S("ana"), date(2026, 1, 2)))
        self.assertEqual(self.value(m, "note", S("ana")), "open late, mostly")

    def test_refused(self):
        one_day = 'events paid from "rows.csv" on 2026-02-01\n    attested by bank\n'
        for block, csv, saying in [
            ('events paid from "rows.csv"\n    attested by bank\n', "Shop,Day,Paid\nana,2026-01-02,3\n",
             r"rows.csv:1: the columns for paid are Shop, Day, Paid, on; missing on"),
            ('events paid from "rows.csv"\n    attested by bank\n', "Shop,Day,Paid,on,Till\n",
             r"not one of them: Till"),
            (one_day, "Shop,Day,Paid\nana,2026-01-02\n", r"rows.csv:2: 2 cells, and 3 columns"),
            (one_day, "Shop,Day,Paid\nana,,3\n", r"rows.csv:2: an empty cell"),
            (one_day, "Shop,Day,Paid\nana,2026-01-02,3 hours\n", r"rows.csv:2"),
            (one_day, "Shop,Day,Paid\nana,soon,3\n", r"rows.csv:2: paid: Day is a date"),
            ('events paid from "rows.csv" on Till\n    attested by bank\n', "Shop,Day,Paid\n",
             r"Till is not a column for paid"),
            ('events owed from "rows.csv"\n    attested by bank\n', "Shop\n",
             r"owed is not a fact declared in a file this one uses"),
            ('events paid from "missing.csv"\n    attested by bank\n', "", r"no such file"),
        ]:
            with self.subTest(saying=saying), self.assertRaisesRegex(lang.LangError, saying):
                self.run_with(block, csv)

    def test_not_in_law(self):
        self.refuses('events paid from "rows.csv"\n    attested by bank\n', "cannot hold a events")
