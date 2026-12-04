"""Title 26, section 1: what it works out, against examples worked by hand and tables the IRS published.

The arithmetic of subsections (g) and (h) is tried on the tables printed for 1993, though for 1993
itself the tax of one with a capital gain or a child's unearned income is left an open issue (the
text then in force was not this edition's). The amount under section 63(c)(5)(A) is assumed to be
$600 for 1993, and is $1,100 for 2019 (Rev. Proc. 2018-57, section 3.02).
"""

from datetime import date
from fractions import Fraction

from bracton import lang
from bracton.engine import Model
from bracton.values import Period, Symbol
from tests.test_bracton import ROOT, Files, usd

SEC1 = ROOT / "rules" / "title26" / "sec1.brac"
STUBS = ("itemized_deductions", "exemptions_151", "deduction_199A",
         "deduction_170p", "deductions_allowed")       # law not encoded: assumed, not attested


def income(who, amount, year=1993):
    """What makes an individual's taxable income come to the amount, under section 63: an itemizer
    with no itemized deductions, whose adjusted gross income is that amount; in 2018, one who does
    not itemize, single, whose adjusted gross income is that amount and the standard deduction."""
    other = f"deduction_199A({who}, {year}) = $0" if 2018 <= year <= 2025 else f"exemptions_151({who}, {year}) = $0"
    if year == 2018:
        agi = f"{Fraction(amount.replace(',', '')) + 12000:,}"
        return [(who, f"income_item({who}, {year}, compensation, wages) = ${agi}"), (who, other)]
    return [(who, f"itemizes({who}, {year})"), (who, f"income_item({who}, {year}, compensation, wages) = ${amount}"),
            (who, f"itemized_deductions({who}, {year}) = $0"), (who, other)]
ASSUMED = '''public assumed
use "{}"
table limit "for these tests"
    dependent_limit(Year) = Amount
    row 1993 $600
    row 2019 $1,100
'''.format(SEC1)


class Section1(Files):
    def run_model(self, *events):
        self.write("assumed.brac", ASSUMED)
        text = 'ledger books\nuse "assumed.brac"\n' + "".join(
            f"assume {e}\n" if e.split("(", 1)[0] in STUBS else f"event {e} on 2020-04-15 attested by {who}\n"
            for who, e in events)
        return Model(lang.load(self.write("ledger.brac", text)))

    def of(self, m, pred, who, year=1993, *more):
        return self.value(m, pred, Symbol(who), year, *more)

    def single(self, who, income, year=1993):
        return [(who, f"individual({who})"), *globals()["income"](who, income, year)]

    def issues(self, m, who, year):
        return {i.kind for i in m.cell("tax_imposed", (Symbol(who), year)).issues}

    @staticmethod
    def index(name, year, value):
        """A price index steady at a value over the twelve months that end with August of a year."""
        if name == "consumer_price_index":
            return [("department_of_labor", f"{name}({year - 1 if month > 8 else year}-{month:02d}) = {value}")
                    for month in range(1, 13)]
        # the chained index as published the September after: the day 1(f)(6)(A) takes the values as of
        return [("bureau_of_labor_statistics",
                 f"{name}({year - 1 if month > 8 else year}-{month:02d}, {year}-09-14) = {value}")
                for month in range(1, 13)]


class CapitalGains(Section1):
    def test_fifteen_percent(self):
        m = self.run_model(*self.single("ana", "100,000"), ("ana", "net_capital_gain_1222(ana, 1993) = $40,000"))
        self.assertEqual(self.of(m, "figured_on", "ana", 1993, Symbol("at_ordinary_rates")), usd("60000"))
        self.assertEqual(self.of(m, "at_0_percent", "ana"), usd("0"))
        self.assertEqual(self.of(m, "at_15_percent", "ana"), usd("40000"))
        self.assertEqual(self.of(m, "tax_at_rates", "ana", 1993, Symbol("taxable_income")), usd("26522"))
        self.assertEqual(self.of(m, "tax_before_g", "ana"), usd("20122"))

    def test_dividends_under_the_lowest_bracket_at_nothing(self):
        m = self.run_model(*self.single("ana", "30,000"), ("ana", "qualified_dividend_income(ana, 1993) = $20,000"))
        self.assertEqual(self.of(m, "net_capital_gain", "ana"), usd("20000"))
        self.assertEqual(self.of(m, "at_0_percent", "ana"), usd("12100"))
        self.assertEqual(self.of(m, "at_15_percent", "ana"), usd("7900"))
        self.assertEqual(self.of(m, "tax_before_g", "ana"), usd("2685"))

    def test_every_rate(self):
        m = self.run_model(*self.single("ana", "400,000"),
                           ("ana", "net_capital_gain_1222(ana, 1993) = $200,000"),
                           ("ana", "gain_from_depreciation(ana, 1993) = $30,000"),
                           ("ana", "collectibles_gain(ana, 1993) = $20,000"))
        self.assertEqual(self.of(m, "rate_28_gain", "ana"), usd("20000"))
        self.assertEqual(self.of(m, "adjusted_net_capital_gain", "ana"), usd("150000"))
        got = [self.of(m, f"at_{r}_percent", "ana") for r in (0, 15, 20, 25, 28)]
        self.assertEqual(got, [usd("0"), usd("50000"), usd("100000"), usd("30000"), usd("20000")])
        self.assertEqual(self.of(m, "tax_before_g", "ana"), usd("102372"))

    def test_what_the_definitions_work_out(self):
        m = self.run_model(*self.single("ana", "400,000"),
                           ("ana", "gain_excludable_but_for_limit(ana, 1993) = $50,000"),
                           ("ana", "gain_excluded_1202(ana, 1993) = $25,000"),
                           ("ana", "collectibles_gain(ana, 1993) = $5,000"),
                           ("ana", "collectibles_loss(ana, 1993) = $12,000"),
                           ("ana", "net_short_term_capital_loss(ana, 1993) = $30,000"),
                           ("ana", "gain_from_depreciation(ana, 1993) = $40,000"))
        self.assertEqual(self.of(m, "section_1202_gain", "ana"), usd("25000"))
        self.assertEqual(self.of(m, "rate_28_gain", "ana"), usd("0"))           # 30,000 of gains, 42,000 of losses
        self.assertEqual(self.of(m, "unrecaptured_1250_gain", "ana"), usd("28000"))    # 40,000 less the 12,000 left

    def test_what_is_counted_as_investment_income_is_not_gain(self):
        m = self.run_model(*self.single("ana", "100,000"), ("ana", "net_capital_gain_1222(ana, 1993) = $40,000"),
                           ("ana", "gain_as_investment_income(ana, 1993) = $50,000"))
        self.assertEqual(self.of(m, "net_capital_gain", "ana"), usd("0"))
        self.assertEqual(self.of(m, "tax_before_g", "ana"), usd("26522"))
        self.assertEqual(self.of(m, "tax_imposed", "ana"), usd("26522"))


def parks(year=1993):
    return [("the_parks", f"spouse_at_close(the_parks, {year})"), ("the_parks", f"joint_return(the_parks, {year})"),
            *income("the_parks", "100,000", year)]


PARKS = parks()


def child(who, age, unearned, income, parent="the_parks", year=1993):
    return [(who, f"individual({who})"), (who, f"born({who}) = {year - age}-06-15"),
            (who, f"parent_alive_at_close({who}, {year})"), (who, f"parent({who}, {parent})"),
            (who, f"income_not_from_earnings({who}, {year}) = ${unearned}"),
            *globals()["income"](who, income, year)]


class Children(Section1):
    def test_one_child(self):
        m = self.run_model(*PARKS, *child("kid", 12, "5,000", "4,400"))
        self.assertEqual(self.of(m, "net_unearned_income", "kid"), usd("3800"))
        self.assertEqual(self.of(m, "allocable_parental_tax", "the_parks"), usd("1178"))
        self.assertEqual(self.of(m, "tax_before_g", "kid"), usd("660"))
        self.assertEqual(self.of(m, "tax_after_g", "kid"), usd("1268"))
        self.assertEqual(self.of(m, "tax_as_figured", "kid"), usd("1268"))
        self.assertEqual(self.of(m, "tax_as_figured", "the_parks"), usd("23528.50"))

    def test_two_children_share_by_their_income(self):
        m = self.run_model(*PARKS, *child("kid", 12, "5,000", "4,400"), *child("sis", 16, "2,200", "1,600"))
        self.assertEqual(self.of(m, "allocable_parental_tax", "the_parks"), usd("1488"))
        self.assertEqual(self.of(m, "childs_share", "kid"), usd("1178"))
        self.assertEqual(self.of(m, "childs_share", "sis"), usd("310"))
        self.assertEqual(self.of(m, "tax_after_g", "sis"), usd("400"))

    def test_who_is_such_a_child(self):
        studied = lambda months: [("kid", f"full_time_student(kid, kid, 1993, {m})") for m in range(1, months + 1)]
        older = lambda earned, age=20, months=5: child("kid", age, "5,000", "4,400") + studied(months) + [
            ("kid", f"earned_income(kid, 1993) = ${earned}"), ("kid", "support(kid, 1993) = $10,000")]
        self.assertEqual(self.of(self.run_model(*PARKS, *older("5,000")), "tax_after_g", "kid"), usd("1268"))
        self.assertEqual(self.of(self.run_model(*PARKS, *older("5,001")), "tax_after_g", "kid"), usd("660"))
        # 152(c)(3): 18 at the close of the year, a student or not; over 18, a student (five months
        # of full-time study, 152(f)(2)) not yet 24
        self.assertEqual(self.of(self.run_model(*PARKS, *older("5,000", 18, 0)), "tax_after_g", "kid"), usd("1268"))
        self.assertEqual(self.of(self.run_model(*PARKS, *older("5,000", 20, 4)), "tax_after_g", "kid"), usd("660"))
        self.assertEqual(self.of(self.run_model(*PARKS, *older("5,000", 23)), "tax_after_g", "kid"), usd("1268"))
        self.assertEqual(self.of(self.run_model(*PARKS, *older("5,000", 24)), "tax_after_g", "kid"), usd("660"))
        orphan = [e for e in child("kid", 12, "5,000", "4,400") if "alive" not in e[1]]
        self.assertEqual(self.of(self.run_model(*PARKS, *orphan), "tax_after_g", "kid"), usd("660"))

    def test_which_parent(self):
        apart = [("ma", "spouse_at_close(ma, 1993)"), *income("ma", "60,000"),
                 ("pa", "spouse_at_close(pa, 1993)"), *income("pa", "40,000"),
                 ("kid", "parent(kid, pa)")]
        m = self.run_model(*apart, *child("kid", 12, "5,000", "4,400", "ma"))
        self.assertEqual(self.of(m, "parent_under_g", "kid"), Symbol("ma"))
        single = [("ma", "individual(ma)"), *income("ma", "60,000"),
                  ("kid", "custodial_parent(kid, 1993) = ma")]
        m = self.run_model(*single, *child("kid", 12, "5,000", "4,400", "ma"))
        self.assertEqual(self.of(m, "parent_under_g", "kid"), Symbol("ma"))
        # $60,000 is in the 31 percent bracket of table (c): 31 percent of $3,800, plus $90
        self.assertEqual(self.of(m, "tax_after_g", "kid"), usd("1268"))

    def test_the_parents_election(self):
        zed = [("zed", "born(zed) = 1983-06-15"), ("zed", "parent_alive_at_close(zed, 1993)"),
               ("zed", "parent(zed, the_parks)"), ("zed", "only_interest_and_dividends(zed, 1993)"),
               ("zed", "income_item(zed, 1993, interest, savings) = $2,000"), ("the_parks", "elects_for(the_parks, zed, 1993)")]
        m = self.run_model(*PARKS, *zed)
        self.assertEqual(self.of(m, "on_return_of", "zed"), Symbol("the_parks"))
        self.assertEqual(self.of(m, "tax_as_figured", "the_parks"), usd("23588.50"))
        m = self.run_model(*PARKS, *zed, ("zed", "paid_or_withheld_in_own_name(zed, 1993)"))
        self.assertEqual(self.of(m, "tax_as_figured", "the_parks"), usd("23528.50"))
        m = self.run_model(*PARKS, *[e for e in zed if "income_item" not in e[1]],
                           ("zed", "income_item(zed, 1993, interest, savings) = $6,000"))
        self.assertIsNone(self.of(m, "on_return_of", "zed"))

    def test_a_gain_with_a_childs_income_is_an_open_issue(self):
        m = self.run_model(*PARKS, *child("kid", 12, "5,000", "4,400"),
                           ("kid", "qualified_dividend_income(kid, 1993) = $1,000"))
        self.assertEqual(self.of(m, "tax_after_g", "kid"), "undecided")


class WhatIsSettled(Section1):
    def test_1993_only_plainly(self):
        m = self.run_model(*self.single("ana", "20,000"), *self.single("ana", "20,000", 2024),
                           *self.single("ben", "100,000"), ("ben", "net_capital_gain_1222(ben, 1993) = $40,000"),
                           *PARKS, *child("kid", 12, "5,000", "4,400"))
        self.assertEqual(self.of(m, "tax_imposed", "ana"), usd("3000"))
        self.assertEqual(self.of(m, "tax_imposed", "the_parks"), usd("23528.50"))
        # 2024 without the price indexes on record; a gain and a child's income under the text of 1993
        for who, year in (("ana", 2024), ("ben", 1993), ("kid", 1993)):
            self.assertEqual(self.of(m, "tax_imposed", who, year), "undecided", who)
            self.assertEqual(self.issues(m, who, year), {"gap"})

    def test_facts_that_cannot_both_be_so(self):
        m = self.run_model(*self.single("ana", "20,000"), ("ana", "spouse_at_close(ana, 1993)"),
                           ("ana", "joint_return(ana, 1993)"), ("ana", "estate(ana)"))
        self.assertEqual(self.of(m, "table_for", "ana"), "undecided")


class Tables2019(Section1):
    """The tables for 2019, against those the IRS published in Rev. Proc. 2018-57, sections 3.01 and
    3.03. The index numbers are made up to give an adjustment of 2.061 percent, in the narrow range
    that yields every one of the published amounts."""
    PUBLISHED = {
        "a": ([0, 19400, 78950, 168400, 321450, 408200, 612350], [0, 1940, 9086, 28765, 65497, 93257, "164709.50"]),
        "b": ([0, 13850, 52850, 84200, 160700, 204100, 510300], [0, 1385, 6065, 12962, 31322, 45210, 152380]),
        "c": ([0, 9700, 39475, 84200, 160725, 204100, 510300],
              [0, 970, 4543, "14382.50", "32748.50", "46628.50", "153798.50"]),
        "d": ([0, 9700, 39475, 84200, 160725, 204100, 306175],
              [0, 970, 4543, "14382.50", "32748.50", "46628.50", "82354.75"]),
        "e": ([0, 2600, 9300, 12750], [0, 260, 1868, "3075.50"])}
    MAXIMUM = {"zero": {"a": 78750, "b": 52750, "c": 39375, "d": 39375, "e": 2650},
               "fifteen": {"a": 488850, "b": 461700, "c": 434550, "d": 244425, "e": 12950}}

    def setUp(self):
        super().setUp()
        self.indexes = (self.index("chained_consumer_price_index", 2017, 100)
                        + self.index("chained_consumer_price_index", 2018, "102.061"))
        self.m = self.run_model(*self.indexes, *parks(2019), *child("kid", 12, "5,000", "3,900", year=2019),
                                *child("sis", 12, "5,000", "3,900", year=2019), ("sis", "elects_repeal_for(sis, 2019)"))

    def test_the_tables(self):
        self.assertEqual(self.value(self.m, "cost_of_living_adjustment", 2019, 2017), Fraction(2061, 100000))
        for table, (starts, bases) in self.PUBLISHED.items():
            got = lambda pred: [self.value(self.m, pred, 2019, Symbol(table), n) for n in range(1, len(starts) + 1)]
            self.assertEqual(got("bracket_min"), [usd(str(x)) for x in starts], table)
            self.assertEqual(got("bracket_base"), [usd(str(x)) for x in bases], table)
            self.assertIsNone(self.value(self.m, "bracket_min", 2019, Symbol(table), len(starts) + 1))

    def test_the_capital_gains_amounts(self):
        for kind, amounts in self.MAXIMUM.items():
            for table, amount in amounts.items():
                self.assertEqual(self.value(self.m, "maximum_amount", 2019, Symbol(kind), Symbol(table)),
                                 usd(str(amount)), (kind, table))

    def test_the_tax_is_decided(self):
        # $9,086, plus 22% of the excess over $78,950
        self.assertEqual(self.of(self.m, "tax_imposed", "the_parks", 2019), usd("13717"))

    def test_a_child_in_2019_only_where_the_repeal_is_elected(self):
        # 22 percent of $2,800 as the parents', and 10 percent of the $1,100 left
        self.assertEqual(self.of(self.m, "tax_as_figured", "kid", 2019), usd("726"))
        self.assertEqual(self.of(self.m, "tax_imposed", "sis", 2019), usd("726"))
        self.assertEqual(self.of(self.m, "tax_imposed", "kid", 2019), "undecided")
        self.assertEqual(self.issues(self.m, "kid", 2019), {"gap"})


class Section63(Section1):
    """The standard deduction, against the amounts the IRS published for 2018 (Rev. Proc. 2018-18),
    2019 (Rev. Proc. 2018-57) and 2021 (Rev. Proc. 2020-45). The index numbers are made up to give
    them: the C-CPI-U at 98, 100, 102.061 and 104.7 for 2016, 2017, 2018 and 2020; the CPI at 113,
    161 and 240 for 1987, 1997 and 2016."""
    PUBLISHED = {2018: {"c2b": 18000, "c2c": 12000, "c5a": 1050, "c5b": 350, "f1": 1300, "f3": 1600},
                 2019: {"c2b": 18350, "c2c": 12200, "c5a": 1100, "c5b": 350, "f1": 1300, "f3": 1650},
                 2021: {"c2b": 18800, "c2c": 12550, "c5a": 1100, "c5b": 350, "f1": 1350, "f3": 1700}}
    INDEXES = [*Section1.index("chained_consumer_price_index", 2016, 98),
               *Section1.index("chained_consumer_price_index", 2017, 100),
               *Section1.index("chained_consumer_price_index", 2018, "102.061"),
               *Section1.index("chained_consumer_price_index", 2020, "104.7"),
               *Section1.index("consumer_price_index", 1987, 113), *Section1.index("consumer_price_index", 1997, 161),
               *Section1.index("consumer_price_index", 2016, 240)]

    def person(self, who, agi, year=2019, *more):
        return [(who, f"individual({who})"), (who, f"income_item({who}, {year}, compensation, wages) = ${agi}"),
                (who, f"deduction_199A({who}, {year}) = $0"), *[(who, e) for e in more]]

    def standard(self, *events, who, year=2019):
        return self.of(self.run_model(*self.INDEXES, *events), "standard_deduction", who, year)

    def test_the_amounts(self):
        m = self.run_model(*self.INDEXES)
        for year, amounts in self.PUBLISHED.items():
            for which, amount in amounts.items():
                self.assertEqual(self.value(m, "amount_63", year, Symbol(which)), usd(str(amount)), (year, which))
        self.assertEqual(self.value(m, "dependent_limit", 2018), usd("1050"))      # what section 1(g) uses

    def test_the_basic_standard_deduction(self):
        m = self.run_model(*self.INDEXES, *self.person("ana", "50,000"), *self.person("ana", "50,000", 2021),
                           ("the_parks", "spouse_at_close(the_parks, 2019)"), ("the_parks", "joint_return(the_parks, 2019)"),
                           ("the_parks", "income_item(the_parks, 2019, compensation, wages) = $100,000"),
                           ("the_parks", "deduction_199A(the_parks, 2019) = $0"), *AfterSection1.HOME,
                           ("ana", "income_item(ana, 2018, compensation, wages) = $50,000"), ("ana", "deduction_199A(ana, 2018) = $0"))
        self.assertEqual(self.of(m, "standard_deduction", "ana", 2019), usd("12200"))
        self.assertEqual(self.of(m, "taxable_income", "ana", 2019), usd("37800"))
        self.assertEqual(self.of(m, "standard_deduction", "the_parks", 2019), usd("24400"))
        self.assertEqual(self.of(m, "standard_deduction", "ana", 2018), usd("18000"))    # the head of a household

    def test_the_aged_and_the_blind(self):
        # 65 on the last day of the year, and so 65 before its close; and, as the Service reckons it,
        # 65 the day before a birthday on the day after; not 65 the day after that
        self.assertEqual(self.standard(*self.person("ana", "50,000", 2019, "born(ana) = 1954-12-31"), who="ana"), usd("13850"))
        self.assertEqual(self.standard(*self.person("ana", "50,000", 2019, "born(ana) = 1955-01-01"), who="ana"), usd("13850"))
        self.assertEqual(self.standard(*self.person("ana", "50,000", 2019, "born(ana) = 1955-01-02"), who="ana"), usd("12200"))
        # blind by acuity of 20/200, or by a field of 20 degrees; not by 20/190 and 21 degrees
        for facts, amount in ((["visual_acuity(ana, ana, 2019) = 200"], "13850"), (["visual_field(ana, ana, 2019) = 20"], "13850"),
                              (["visual_acuity(ana, ana, 2019) = 190", "visual_field(ana, ana, 2019) = 21"], "12200"),
                              (["born(ana) = 1950-03-01", "visual_field(ana, ana, 2019) = 10"], "15500")):
            self.assertEqual(self.standard(*self.person("ana", "50,000", 2019, *facts), who="ana"), usd(amount), facts)
        # a joint return: each spouse for himself, at the married amount: three of $1,300
        couple = [("the_olds", "spouse_at_close(the_olds, 2019)"), ("the_olds", "joint_return(the_olds, 2019)"),
                  ("the_olds", "spouse_on_return(the_olds, gramps, 2019)"), ("the_olds", "spouse_on_return(the_olds, gran, 2019)"),
                  ("gramps", "born(gramps) = 1940-01-01"), ("gran", "born(gran) = 1945-01-01"),
                  ("the_olds", "visual_acuity(the_olds, gran, 2019) = 400"),
                  ("the_olds", "income_item(the_olds, 2019, compensation, wages) = $50,000"), ("the_olds", "deduction_199A(the_olds, 2019) = $0")]
        self.assertEqual(self.standard(*couple, who="the_olds"), usd("28300"))
        # filing apart: the spouse counts only where section 151(b) allows an exemption for the spouse
        apart = [("mo", "spouse_at_close(mo, 2019)"), ("mo", "income_item(mo, 2019, compensation, wages) = $50,000"),
                 ("mo", "deduction_199A(mo, 2019) = $0"), ("pat", "born(pat) = 1950-01-01")]
        self.assertEqual(self.standard(*apart, who="mo"), usd("12200"))
        self.assertEqual(self.standard(*apart, ("mo", "spouse_exemption_151b(mo, pat, 2019)"), who="mo"), usd("13500"))

    def test_a_dependent(self):
        dependent = lambda earned: self.person("kid", "20,000", 2019, *([f"earned_income(kid, 2019) = ${earned}"] if earned else [])) + [
            ("kid", "born(kid) = 2003-06-15"), ("par", "relationship_152(par, kid) = :son_or_daughter"),
            ("par", "nights_with(par, kid, 2019) = 365")]      # a child of 16, living with a parent
        self.assertEqual(self.standard(*dependent(None), who="kid"), usd("1100"))
        self.assertEqual(self.standard(*dependent("3,000"), who="kid"), usd("3350"))
        self.assertEqual(self.standard(*dependent("20,000"), who="kid"), usd("12200"))     # not more than the basic

    def test_170p_in_2021_only_for_one_who_does_not_itemize(self):
        m = self.run_model(*self.INDEXES, *self.person("ana", "50,000", 2021, "deduction_170p(ana, 2021) = $300"),
                           *self.person("ben", "50,000", 2021, "itemizes(ben, 2021)", "itemized_deductions(ben, 2021) = $20,000"))
        self.assertEqual(self.of(m, "taxable_income", "ana", 2021), usd("37150"))
        self.assertEqual(self.of(m, "taxable_income", "ben", 2021), usd("30000"))

    def test_not_settled_without_the_indexes(self):
        m = self.run_model(*self.person("ana", "50,000"))
        self.assertEqual(self.of(m, "standard_deduction", "ana", 2019), "undecided")
        self.assertEqual(self.of(m, "taxable_income", "ana", 2019), "undecided")


class Section62(Section1):
    """The educator's limit of section 62(a)(2)(D), as (d)(3) increases it after 2017 by the
    cost-of-living adjustment from 2014, the increase rounded to the nearest $50. The indexes are
    chosen to give the amounts the IRS published: $250 for 2018 to 2021, $300 for 2022 and 2023."""

    INDEXES = [*Section1.index("consumer_price_index", 2014, 200), *Section1.index("consumer_price_index", 2016, 240),
               *Section1.index("chained_consumer_price_index", 2016, 240),
               *Section1.index("chained_consumer_price_index", 2017, 205),
               *Section1.index("chained_consumer_price_index", 2020, 212),
               *Section1.index("chained_consumer_price_index", 2021, 222),
               *Section1.index("chained_consumer_price_index", 2022, 220)]

    def run_model(self, *events):
        stubs = STUBS + ("educator_expenses", "educator_exclusions")
        text = f'ledger books\nuse "{SEC1.parent / "sec62.brac"}"\n' + "".join(
            f"assume {e}\n" if e.split("(", 1)[0] in stubs else f"event {e} on 2024-04-15 attested by {who}\n"
            for who, e in events)
        return Model(lang.load(self.write("ledger.brac", text)))

    def teacher(self, who, year, spent, person=None):
        person = person or who
        return [(who, f"educator_hours({who}, {person}, {year}) = 1000"),
                (who, f"educator_expenses({who}, {person}, {year}, development) = ${spent}")]

    def test_the_limit(self):
        m = self.run_model(*self.INDEXES)
        # 2.5 and 6 percent come to less than $25, and so to nothing; 11 percent to $27.50, and so $50
        for year, limit in ((2018, "250"), (2021, "250"), (2022, "300")):
            self.assertEqual(self.value(m, "educator_limit", Fraction(year)), usd(limit), year)
        # 10 percent is $25 exactly, a half, rounded up
        self.assertEqual(self.value(m, "educator_limit", Fraction(2023)), usd("300"))
        # without the indexes for the year before, not settled; and before 2016, $250 as printed
        self.assertEqual(self.value(m, "educator_limit", Fraction(2025)), "undecided")
        self.assertEqual(self.value(m, "educator_limit", Fraction(2015)), usd("250"))

    def test_each_teacher_on_a_joint_return(self):
        m = self.run_model(*self.INDEXES, ("the_cos", "spouse_at_close(the_cos, 2022)"), ("the_cos", "joint_return(the_cos, 2022)"),
                           ("the_cos", "spouse_on_return(the_cos, al, 2022)"), ("the_cos", "spouse_on_return(the_cos, bea, 2022)"),
                           ("the_cos", "income_item(the_cos, 2022, compensation, wages) = $90,000"),
                           *self.teacher("the_cos", 2022, "500", "al"), *self.teacher("the_cos", 2022, "320", "bea"),
                           ("the_cos", "educator_exclusions(the_cos, bea, 2022) = $100"))
        # $300 for one, and $320 less the $100 excluded for the other
        self.assertEqual(self.of(m, "deduction_62", "the_cos", 2022, Symbol("a2D")), usd("520"))
        self.assertEqual(self.of(m, "adjusted_gross_income", "the_cos", 2022), usd("89480"))

    def test_without_the_indexes_undecided(self):
        m = self.run_model(("ana", "individual(ana)"), ("ana", "income_item(ana, 2022, compensation, wages) = $40,000"), *self.teacher("ana", 2022, "100"))
        self.assertEqual(self.of(m, "adjusted_gross_income", "ana", 2022), "undecided")
        # one who is no teacher has adjusted gross income all the same
        m = self.run_model(("bo", "individual(bo)"), ("bo", "income_item(bo, 2022, compensation, wages) = $40,000"))
        self.assertEqual(self.of(m, "adjusted_gross_income", "bo", 2022), usd("40000"))


class ChainedValuesAsOf(Section1):
    """1(f)(6)(A): the chained index's values for a year's adjustment are the latest published as of
    the day the initial value for the August before is."""

    def setUp(self):
        super().setUp()
        bls = "bureau_of_labor_statistics"
        months = [f"2016-{m:02d}" for m in (10, 11, 12)] + [f"2017-{m:02d}" for m in range(1, 9)]
        first = [(bls, f"chained_consumer_price_index({m}, 2017-09-14) = 100") for m in months]
        revised = [(bls, "chained_consumer_price_index(2016-09, 2016-10-12) = 100"),
                   (bls, "chained_consumer_price_index(2016-09, 2017-02-01) = 112"),      # revised before: taken
                   (bls, "chained_consumer_price_index(2017-04, 2018-01-10) = 200")]      # revised after: not
        self.m = self.run_model(*first, *revised)

    def test_as_of(self):
        self.assertEqual(self.value(self.m, "chained_as_of", 2018), date(2017, 9, 14))

    def test_latest_by_then(self):
        self.assertEqual(self.value(self.m, "chained_value", 2018, Period("month", 2016, 9)), 112)
        self.assertEqual(self.value(self.m, "chained_value", 2018, Period("month", 2017, 4)), 100)
        self.assertEqual(self.value(self.m, "c_cpi_u", 2018, 2017), 101)


class TablesAfter2025(Section1):
    """Made-up index numbers, to try the arithmetic of (f) and (i) on the tables of (a) to (e), which
    this edition has return in 2026."""

    def setUp(self):
        super().setUp()
        cpi = [e for year, value in ((1992, 140), (1993, 144), (2002, 180), (2012, 228), (2016, 240))
               for e in self.index("consumer_price_index", year, value)]
        chained = self.index("chained_consumer_price_index", 2016, 138) + self.index("chained_consumer_price_index", 2025, 150)
        estate = [("fox", "estate(fox)"), ("fox", "income_item(fox, 2026, interest, savings) = $12,000"),
                  ("fox", "deductions_allowed(fox, 2026) = $2,000")]
        self.m = self.run_model(*cpi, *chained, *self.single("ana", "100,000", 2026), *self.single("ana", "100,000", 2025),
                                *estate)

    def test_the_adjustment(self):
        self.assertEqual(self.value(self.m, "cpi", 1992), 140)
        self.assertEqual(self.value(self.m, "c_cpi_u", 2026, 2025), 150)
        self.assertEqual(self.value(self.m, "c_cpi_u", 2026, 2016), 138)
        self.assertEqual(self.value(self.m, "cost_of_living_adjustment", 2026, 1992), Fraction(139, 161))
        self.assertEqual(self.value(self.m, "cost_of_living_adjustment", 2026, 1993), Fraction(150 * 240, 144 * 138) - 1)
        self.assertIsNone(self.value(self.m, "cost_of_living_adjustment", 2025, 1992))

    def test_the_brackets(self):
        start = lambda table, n: self.value(self.m, "bracket_min", 2026, Symbol(table), n)
        self.assertEqual([start("c", n) for n in range(1, 8)],
                         [usd(x) for x in ("0", "10125", "41150", "99650", "208300", "452850", "457650")])
        self.assertEqual([self.value(self.m, "bracket_rate", 2026, Symbol("c"), n) for n in range(1, 8)],
                         [Fraction(x, 1000) for x in (100, 150, 250, 280, 330, 350, 396)])
        self.assertEqual(self.value(self.m, "adjusted", 2026, Symbol("a"), 2), usd("68750"))
        self.assertEqual(start("a", 3), usd("82300"))           # the 15-percent bracket ends at twice table (c)'s
        self.assertEqual(self.value(self.m, "adjusted", 2026, Symbol("d"), 2), usd("34375"))    # rounded to $25
        self.assertEqual(start("d", 3), usd("41150"))           # and at half of table (a)'s
        self.assertEqual((start("a", 2), start("d", 2)), (usd("20250"), usd("10125")))      # the initial bracket amount
        self.assertEqual((start("a", 7), start("d", 7)), (usd("514850"), usd("257425")))    # the applicable threshold
        self.assertEqual([start("e", n) for n in range(1, 7)],
                         [usd("0"), usd("2750"), usd("6500"), usd("9950"), usd("13550"), None])
        base = lambda n: self.value(self.m, "bracket_base", 2026, Symbol("c"), n)
        self.assertEqual([base(n) for n in range(1, 8)], [usd(x) for x in (
            "0", "1012.50", "5666.25", "20291.25", "50713.25", "131414.75", "133094.75")])

    def test_the_tax_and_that_it_is_not_settled(self):
        # an estate's taxable income, $10,000, on table (e): 15% of $2,750, 25% of $3,750, 28% of
        # $3,450 and 33% of $50
        self.assertEqual(self.of(self.m, "taxable_income", "fox", 2026), usd("10000"))
        self.assertEqual(self.of(self.m, "tax_as_figured", "fox", 2026), usd("2332.50"))
        self.assertEqual(self.of(self.m, "tax_imposed", "fox", 2026), "undecided")
        # an individual's taxable income after 2024 is not settled by this edition (section 63)
        for year in (2025, 2026):
            self.assertEqual(self.of(self.m, "taxable_income", "ana", year), "undecided")
            self.assertEqual(self.of(self.m, "tax_imposed", "ana", year), "undecided")
        self.assertEqual(self.of(self.m, "tax_as_figured", "ana", 2026), "undecided")
        self.assertIsNone(self.of(self.m, "tax_as_figured", "ana", 2025))      # no index for 2017 on record


if __name__ == "__main__":
    import unittest
    unittest.main()


class AfterSection1(Section1):
    """Sections 2 and 3, where they change what section 1 alone would say."""
    TABLE = [("secretary", "ceiling_determined(2018, c) = $100,000"),
             ("secretary", "table_tax(2018, c, $50,000, $50,050) = $6,945")]
    HOME = [("ana", "household_cost(ana, home, 2018) = $20,000"), ("ana", "cost_furnished(ana, home, 2018) = $20,000"),
            ("ana", "own_home(ana, home, 2018)"), ("ana", "abode_for_year(ana, home, kid, 2018)"),
            ("ana", "relationship_152(ana, kid) = :son_or_daughter"), ("kid", "born(kid) = 2010-06-15")]

    def test_a_nonresident_alien_is_taxed_elsewhere(self):
        m = self.run_model(*self.single("ana", "50,000", 2018), *self.TABLE, ("ana", "alien(ana, 2018)"))
        self.assertEqual(self.of(m, "tax_imposed", "ana", 2018), "undecided")
        self.assertEqual(self.issues(m, "ana", 2018), {"gap"})

    def test_the_tables_in_lieu_of_section_1(self):
        m = self.run_model(*self.single("ana", "50,000", 2018), *self.TABLE)
        self.assertEqual(self.of(m, "tax_imposed", "ana", 2018), usd("6945"))

    def test_the_tables_say_nothing_of_a_capital_gain(self):
        m = self.run_model(*self.single("ana", "50,000", 2018), *self.TABLE,
                           ("ana", "net_capital_gain_1222(ana, 2018) = $5,000"))
        self.assertEqual(self.of(m, "tax_imposed", "ana", 2018), "undecided")
        self.assertEqual(self.issues(m, "ana", 2018), {"gap"})

    def test_a_ceiling_under_20000_is_no_ceiling(self):
        m = self.run_model(*self.single("ana", "10,000", 2018), ("secretary", "ceiling_determined(2018, c) = $15,000"),
                           ("secretary", "table_tax(2018, c, $10,000, $10,050) = $1,003"))
        self.assertEqual(self.of(m, "tax_imposed", "ana", 2018), usd("1009.50"))     # section 1's own

    def test_the_head_of_a_household(self):
        m = self.run_model(*self.single("ana", "60,000", 2018), *self.HOME)
        self.assertEqual(self.of(m, "table_for", "ana", 2018), Symbol("b"))
        # married at the close of the year; then one whose spouse died during it; then a nonresident alien
        for more in ("spouse_at_close(ana, 2018)", "spouse_died_during(ana, 2018)", "alien(ana, 2018)"):
            m = self.run_model(*self.single("ana", "60,000", 2018), *self.HOME, ("ana", more))
            self.assertEqual(self.of(m, "head_of_household", "ana", 2018), None, more)
        # a child married at the close of the year, who files a joint return with his spouse only to
        # claim a refund: still a qualifying child ((c)(1)(E)), but not a dependent by reason of
        # section 152(b)(2)
        m = self.run_model(*self.single("ana", "60,000", 2018), *self.HOME, ("ana", "child_married(ana, kid, 2018)"),
                           ("kids", "spouse_on_return(kids, kid, 2018)"), ("kids", "joint_return(kids, 2018)"),
                           ("kids", "refund_only_return(kids, 2018)"))
        for pred in ("qualifying_child", "not_dependent_152b"):
            self.assertTrue(m.cell(pred, (Symbol("ana"), Symbol("kid"), 2018)).holding, pred)
        self.assertEqual(self.of(m, "table_for", "ana", 2018), Symbol("c"))

    def test_a_surviving_spouse_for_two_years(self):
        widowed = [("ana", "spouse_died_during(ana, 2016)"), ("ana", "joint_return_possible(ana, 2016)")]
        m = self.run_model(*self.single("ana", "60,000", 2018), *self.HOME, *widowed)
        self.assertEqual(self.of(m, "table_for", "ana", 2018), Symbol("a"))
        self.assertEqual(self.of(m, "head_of_household", "ana", 2018), None)
        self.assertEqual(self.of(m, "surviving_spouse", "ana", 2019), None)
        m = self.run_model(*self.single("ana", "60,000", 2018), *self.HOME, *widowed[:1], *widowed[2:])
        self.assertEqual(self.of(m, "table_for", "ana", 2018), Symbol("b"))     # no joint return could have been made


SEC32 = ROOT / "rules" / "title26" / "sec32.brac"


class EarnedIncomeCredit(Section1):
    """Section 32. 2022's amounts against Rev. Proc. 2021-45, section 3.06, from made-up price indexes
    in the narrow range that yields every one of them: an adjustment of 0.733935 from 1995, of
    0.226392 from 2008 for a joint return's $5,000, and of 0.0321 from 2020 for (i)(1)."""

    def run_model(self, *events):
        text = f'ledger books\nuse "{SEC32}"\n' + "".join(
            f"assume {e}\n" if e.split("(", 1)[0] in STUBS else f"event {e} on 2023-04-15 attested by {who}\n"
            for who, e in events)
        return Model(lang.load(self.write("ledger.brac", text)))

    INDEXES = [*Section1.index("consumer_price_index", 1995, 100), *Section1.index("consumer_price_index", 2008, "141.385"),
               *Section1.index("consumer_price_index", 2016, 200), *Section1.index("chained_consumer_price_index", 2016, 200),
               *Section1.index("chained_consumer_price_index", 2020, 168), *Section1.index("chained_consumer_price_index", 2021, "173.3935")]

    def worker(self, who, year, earned, agi=None, age=40):
        return [(who, f"individual({who})"), (who, f"born({who}) = {year - age}-06-15"),
                (who, f"abode_in_us_over_half({who}, {year})"), (who, f"tins_on_return_32({who}, {year})"),
                (who, f"wages_includible({who}, {year}) = ${earned}"),
                (who, f"income_item({who}, {year}, compensation, wages) = ${agi or earned}")]

    def children(self, who, year, *kids):
        return [e for kid in kids for e in ((who, f"qualifying_child_32({who}, {kid}, {year})"),
                                            (who, f"listed_on_return_32({who}, {kid}, {year})"))]

    def test_the_2022_amounts(self):
        # (earned income amount, phaseout amount, joint phaseout amount) as published
        published = {0: ("7320", "9160", "15290"), 1: ("10980", "20130", "26260"),
                     2: ("15410", "20130", "26260"), 3: ("15410", "20130", "26260")}
        for n, (earned, single, joint) in published.items():
            kids = [f"kid{i}" for i in range(n)]
            m = self.run_model(*self.INDEXES, *self.worker("ana", 2022, "1"), *self.children("ana", 2022, *kids),
                               *self.worker("the_bos", 2022, "1"), *self.children("the_bos", 2022, *kids),
                               ("the_bos", "spouse_at_close(the_bos, 2022)"), ("the_bos", "joint_return(the_bos, 2022)"))
            self.assertEqual(self.of(m, "earned_income_amount", "ana", 2022), usd(earned), n)
            self.assertEqual(self.of(m, "phaseout_amount", "ana", 2022), usd(single), n)
            self.assertEqual(self.of(m, "phaseout_amount", "the_bos", 2022), usd(joint), n)
        m = self.run_model(*self.INDEXES, *self.worker("ana", 2022, "1"))
        self.assertEqual(self.value(m, "disqualified_limit", 2022), usd("10300"))

    def test_the_2022_credit(self):
        m = self.run_model(*self.INDEXES, *self.worker("ana", 2022, "10,980"), *self.children("ana", 2022, "kid"),
                           *self.worker("the_bos", 2022, "30,000"), *self.children("the_bos", 2022, "kid", "sis"),
                           ("the_bos", "spouse_at_close(the_bos, 2022)"), ("the_bos", "joint_return(the_bos, 2022)"))
        # the most for one child, 34% of $10,980, which the Rev. Proc. gives as $3,733
        self.assertEqual(self.of(m, "credit", "ana", 2022, Symbol("sec32")), usd("3733.20"))
        # two children, joint: 40% of $15,410, less 21.06% of the $3,740 over $26,260
        self.assertEqual(self.of(m, "credit", "the_bos", 2022, Symbol("sec32")), usd("5376.356"))

    def test_without_the_indexes_undecided(self):
        m = self.run_model(*self.worker("ana", 2022, "10,980"), *self.children("ana", 2022, "kid"))
        self.assertEqual(self.of(m, "credit", "ana", 2022, Symbol("sec32")), "undecided")

    def test_what_bars_it(self):
        none = lambda m, who: self.of(m, "credit", who, 2021, Symbol("sec32"))
        # a specified student must be 24 in 2021; a married person who files apart; disqualified income over $10,000
        m = self.run_model(*self.worker("stu", 2021, "9,000", age=22), ("stu", "specified_student(stu, 2021)"),
                           *self.worker("mo", 2021, "9,000"), ("mo", "spouse_at_close(mo, 2021)"),
                           *self.worker("rich", 2021, "9,000"), ("rich", "disqualified_item(rich, 2021, interest_dividends) = $10,001"),
                           *self.worker("ok", 2021, "9,000"))
        self.assertEqual([none(m, w) for w in ("stu", "mo", "rich")], [None, None, None])
        self.assertEqual(none(m, "ok"), usd("1377"))
        # but one apart from the spouse, with a qualifying child, is not treated as married
        m = self.run_model(*self.worker("mo", 2021, "9,000"), ("mo", "spouse_at_close(mo, 2021)"),
                           ("mo", "with_qualifying_child_over_half(mo, 2021)"), ("mo", "apart_last_six_months(mo, 2021)"))
        self.assertEqual(none(m, "mo"), usd("1377"))

    def test_before_2021_open(self):
        m = self.run_model(*self.worker("ana", 2020, "9,000"))
        self.assertEqual(self.of(m, "credit", "ana", 2020, Symbol("sec32")), "undecided")
