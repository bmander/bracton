"""What the language says more shortly: tables that fail loudly, rows for any value, premises
that ask only whether there is a value, keys taken from the rule set aside, and file types."""

from bracton import lang
from bracton.proof import verify
from bracton.values import Symbol
from tests.test_bracton import Files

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
        with self.assertRaisesRegex(lang.LangError, "P is a month or a quarter"):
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
