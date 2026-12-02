"""Write the worked examples of Seattle Director's Rules 5-980, 5-981 and 5-013 as case files.

    python3 -I tools/seattle_cases.py DIRECTORY [--large]

Each example's facts are given in the words of the rules, and what it concludes is the expectation.
Comments marked "ours" are figures an example leaves out. --large adds the examples with thousands
of employees, which are written only when asked for.
"""

import sys
from pathlib import Path

OUT = Path(sys.argv[1])
LARGE = "--large" in sys.argv
RULES = {"5-980": "seattle_payroll", "5-981": "seattle_housing", "5-013": "seattle_bo"}


def usd(x):
    return f"${x:,.2f}" if x != int(x) else f"${int(x):,}"


class Case:
    def __init__(self, rule, n, title, year, large=False):
        self.rule, self.n, self.title, self.year, self.large = rule, n, title, year, large
        self.lines, self.expects, self.on = [], [], f"{year}-12-31"

    def ev(self, text, by, value=None):
        v = "" if value is None else f" = {value}"
        self.lines.append(f"event {text}{v} on {self.on} attested by {by}")
        return self

    def pay(self, b, w, amount, kind="salary", q=4, item=None, year=None):
        return self.ev(f"payment({b}, {w}, {year or self.year}, {q}, {item or kind}, {kind})", b,
                       usd(amount))

    def office(self, b, name="office", city="seattle"):
        return self.ev(f"business_location({b}, {name})", b, city)

    def at(self, b, w, share, loc="office", year=None):
        return self.ev(f"duties_at({b}, {w}, {year or self.year}, {loc})", b, f"{share}%")

    def serves(self, b, w, **cities):
        for city, share in cities.items():
            self.ev(f"service_in({b}, {w}, {self.year}, {city})", b, f"{share}%")
        return self

    def hours(self, b, w, n, tax="payroll", total=None):
        self.ev(f"hours_in_seattle({b}, {w}, {self.year})", b, n)
        if total is None:
            self.ev(f"full_time({b}, {w}, {self.year})", b)
        else:
            self.ev(f"hours_everywhere({b}, {w}, {self.year})", b, total)
        return self

    def elects(self, b, tax):
        return self.ev(f"elects_hours({b}, {tax}, {self.year})", b)

    def prior(self, b, amount):
        return self.ev(f"reported_payroll({b}, {self.year - 1})", b, usd(amount))

    def crowd(self, b, tag, n, salary, hours=None, only=False, year=None):
        for i in range(n):
            w = f"{tag}{i}"
            self.pay(b, w, salary, year=year)
            if hours is not None:
                self.hours(b, w, hours)
            elif only:
                self.ev(f"only_in_seattle({b}, {w}, {self.year})", b)
            else:
                self.at(b, w, 100, year=year)
        return self

    def judge(self, text, yes, by, why):
        self.lines.append(f"answer {text} is {'yes' if yes else 'no'} on {self.on} by someone "
                          f'for {by} because "{why}"')
        return self

    def note(self, text):
        self.lines.append(f"# {text}")
        return self

    def want(self, *texts):
        self.expects += [f"expect {t}" for t in texts]
        return self

    def write(self):
        if self.large and not LARGE:
            return
        name = f"{self.rule}-{self.n:02}"
        text = [f'case rule_{self.rule.replace("-", "_")}_{self.n} '
                f'"Director\'s Rule {self.rule}, example {self.n}: {self.title}"', "",
                use(RULES[self.rule]), "", *self.lines, "", *self.expects]
        (OUT / f"{name}.brac").write_text("\n".join(text) + "\n")


# The rules by name, as files in this project use them; or by path, for cases written outside it.
RULE_PATH = next((a.split("=", 1)[1] for a in sys.argv if a.startswith("--rules=")), None)


def use(rules: str) -> str:
    if RULE_PATH is None:
        return f"use rules.{rules}"
    return f'use "{RULE_PATH}/{rules}.brac"'


cases = []


def case(*a, **k):
    c = Case(*a, **k)
    cases.append(c)
    return c


# ================================================================ 5-980, the payroll expense tax
P = "5-980"
case(P, 1, "401(k) contributions count", 2021).pay("able", "x", 166250) \
    .pay("able", "x", 8750, "employee_deferral").want("compensation(able, x, 2021, 4) = $175,000")
case(P, 2, "stock counts when it vests", 2021).pay("able", "y", 160000) \
    .pay("able", "y", 20000, "stock_transferred").want("compensation(able, y, 2021, 4) = $180,000")
case(P, 3, "exercised options do not", 2021).pay("beta", "z", 160000) \
    .note("what the options were worth is ours").pay("beta", "z", 50000, "option_exercise") \
    .want("compensation(beta, z, 2021, 4) = $160,000")
case(P, 4, "supplemental benefits do not", 2021).note("the amount is ours") \
    .pay("firm", "w", 5000, "supplemental_benefit").want("compensation(firm, w, 2021, 4) = $0")


def zyx(n, title):
    c = case(P, n, title, 2021).office("zyx").prior("zyx", 7500000)
    c.note("how many, and how the partners share, is ours")
    c.crowd("zyx", "e", 50, 100000)
    for w in ("p1", "p2"):
        c.pay("zyx", w, 2500000, "draw").at("zyx", w, 100)
    return c.want("total_payroll(zyx, 2021) = $10,000,000")


zyx(5, "partners' net distributions count")
zyx(6, "but not a limited partner who does no work").pay("zyx", "lp", 2000000, "owner_payment") \
    .at("zyx", "lp", 100).judge("earned_for_services(zyx, lp, owner_payment)", False, "zyx",
                                "merely an investor")
case(P, 7, "hours method, exclusively in Seattle", 2021).elects("alpha", "payroll") \
    .crowd("alpha", "e", 1, 160000, only=True).want("in_seattle(alpha, e0, 2021, payroll) = 100%")
case(P, 8, "770 hours in Seattle", 2022).elects("beta", "payroll").pay("beta", "m", 160000) \
    .hours("beta", "m", 770).want("in_seattle(beta, m, 2022, payroll) = 40% within 0.5%")
case(P, 9, "320 hours, and 480 on leave", 2022).elects("gamma", "payroll") \
    .pay("gamma", "p", 160000).hours("gamma", "p", 320) \
    .ev("leave_hours(gamma, p, 2022)", "gamma", 480) \
    .want("in_seattle(gamma, p, 2022, payroll) = 22% within 0.5%")
c = case(P, 10, "all at the Seattle headquarters", 2021).office("a")
for w in "xyz":
    c.pay("a", w, 160000).at("a", w, 100).want(f"in_seattle(a, {w}, 2021, payroll) = 100%")
case(P, 11, "60 percent at a client in Kent", 2021).office("b").pay("b", "k", 160000) \
    .pay("b", "l", 160000).pay("b", "m", 160000).at("b", "k", 100).at("b", "l", 100) \
    .at("b", "m", 40).serves("b", "m", kent=60, seattle=40) \
    .want("in_seattle(b, k, 2021, payroll) = 100%", "in_seattle(b, l, 2021, payroll) = 100%",
          "in_seattle(b, m, 2021, payroll) = 0%")
case(P, 12, "telework in Kent and in Seattle", 2021).office("c").pay("c", "r", 160000) \
    .pay("c", "s", 160000).pay("c", "t", 160000).at("c", "r", 100) \
    .serves("c", "s", kent=100).serves("c", "t", seattle=100) \
    .want("in_seattle(c, r, 2021, payroll) = 100%", "in_seattle(c, s, 2021, payroll) = 0%",
          "in_seattle(c, t, 2021, payroll) = 100%")
case(P, 13, "a technician in no one city", 2021).office("d").pay("d", "p", 160000) \
    .serves("d", "p", seattle=15, redmond=20, bellevue=25, renton=30) \
    .note("the example says only that it is where P resides; Seattle is ours") \
    .ev("resides(p, 2021)", "p", "seattle").want("in_seattle(d, p, 2021, payroll) = 100%")
case(P, 14, "four days a week from home in Seattle", 2021).office("e", "renton_office", "renton") \
    .pay("e", "o", 160000).at("e", "o", 20, "renton_office").serves("e", "o", seattle=80, renton=20) \
    .want("in_seattle(e, o, 2021, payroll) = 100%")
case(P, 15, "51 percent in Seattle, 49 at the Bedford office", 2022) \
    .office("f", "bedford_office", "bedford").pay("f", "n", 160000) \
    .at("f", "n", 49, "bedford_office").serves("f", "n", seattle=51, bedford=49) \
    .want("in_seattle(f, n, 2022, payroll) = 100%")
case(P, 16, "51 percent in Hohman, 49 at the Seattle office", 2022).office("g") \
    .pay("g", "m", 160000).at("g", "m", 49).serves("g", "m", hohman=51, seattle=49) \
    .want("in_seattle(g, m, 2022, payroll) = 0%")
case(P, 17, "$10 million of payroll", 2021).office("a").prior("a", 9000000) \
    .crowd("a", "e", 55, 100000).crowd("a", "f", 10, 200000).crowd("a", "g", 5, 500000) \
    .want("owes(a, seattle, payroll_expense_tax, 2021) = $56,500")
case(P, 18, "$1.2 billion of payroll", 2021, large=True).office("b").prior("b", 1100000000) \
    .crowd("b", "e", 10500, 100000).crowd("b", "f", 500, 200000).crowd("b", "g", 100, 500000) \
    .want("owes(b, seattle, payroll_expense_tax, 2021) = $2,600,000")
case(P, 19, "$750 million of payroll", 2021, large=True).office("b").prior("b", 1100000000) \
    .crowd("b", "e", 6600, 100000).crowd("b", "f", 300, 200000).crowd("b", "g", 60, 500000) \
    .want("owes(b, seattle, payroll_expense_tax, 2021) = $990,000")
case(P, 20, "by the hours method", 2021).elects("alpha", "payroll").prior("alpha", 9000000) \
    .crowd("alpha", "f", 30, 200000, hours=960).crowd("alpha", "g", 5, 500000, hours=1536) \
    .note("35 at $100,000 is ours; the example gives their total") \
    .crowd("alpha", "e", 35, 100000, only=True) \
    .want("total_payroll(alpha, 2021) = $8,500,000",
          "owes(alpha, seattle, payroll_expense_tax, 2021) = $55,000")
case(P, 21, "by the hours method, $685 million", 2021, large=True).elects("beta", "payroll") \
    .prior("beta", 1100000000).crowd("beta", "f", 2500, 200000, hours=576) \
    .crowd("beta", "g", 1000, 400000, hours=1152).crowd("beta", "h", 100, 500000, hours=1728) \
    .note("2,500 at $100,000 is ours; the example gives their total") \
    .crowd("beta", "e", 2500, 100000, only=True) \
    .want("total_payroll(beta, 2021) = $685,000,000",
          "owes(beta, seattle, payroll_expense_tax, 2021) = $6,465,000")
case(P, 22, "over the threshold last year, under it this year", 2021).office("a") \
    .prior("a", 9000000).crowd("a", "e", 25, 100000).crowd("a", "f", 5, 200000) \
    .crowd("a", "g", 3, 500000).note("the same people in 2022 are ours") \
    .crowd("a", "e", 25, 100000, year=2022).crowd("a", "f", 5, 200000, year=2022) \
    .want("owes(a, seattle, payroll_expense_tax, 2021) = $32,500",
          "no owes(a, seattle, payroll_expense_tax, 2022)")
for n, title, share in ((23, "a supermarket", 75), (24, "a food wholesaler", 100),
                        (25, "a food manufacturer", 100)):
    case(P, n, title, 2021).office("abc").prior("abc", 9000000).crowd("abc", "f", 2, 200000) \
        .ev("grocery_share(abc, 2021)", "abc", f"{share}%") \
        .want("no owes(abc, seattle, payroll_expense_tax, 2021)")
case(P, 26, "a contractor is the hirer's employee", 2021).office("r") \
    .pay("r", "z", 175000, "contract_payment").at("r", "z", 100).ev("contractor(r, z, 2021)", "r") \
    .ev("included_by(z, z, 2021, draw, r)", "r").note("Z's own business, with the same money") \
    .office("z").pay("z", "z", 175000, "draw").at("z", "z", 100) \
    .want("payroll_expense(r, z, 2021) = $175,000", "payroll_expense(z, z, 2021) = $0")
c = case(P, 27, "and of each of two hirers", 2021)
for b in "rs":
    c.office(b).pay(b, "z", 175000, "contract_payment").at(b, "z", 100) \
        .ev(f"contractor({b}, z, 2021)", b)\
        .want(f"payroll_expense({b}, z, 2021) = $175,000")
case(P, 28, "but not a company", 2021).office("r").office("small_tech") \
    .pay("r", "small_tech", 175000, "contract_payment").at("r", "small_tech", 100) \
    .ev("entity(small_tech)", "small_tech").note("what E is paid is ours") \
    .pay("small_tech", "e", 150000).at("small_tech", "e", 100) \
    .want("no payroll_expense(r, small_tech, 2021)", "payroll_expense(small_tech, e, 2021) = $150,000")
case(P, 29, "90 percent from alcohol", 2021).office("l").note("one employee at $200,000 is ours") \
    .pay("l", "w", 200000).at("l", "w", 100).ev("supports(l, w, 2021)", "l", "both") \
    .ev("preempted_income(l, 2021)", "l", "90%").want("payroll_expense(l, w, 2021) = $20,000")
case(P, 30, "three days in Seattle", 2022).elects("gamma", "payroll") \
    .note("3 days of 8 hours, and the pay, are ours").pay("gamma", "k", 200000) \
    .hours("gamma", "k", 24).want("no payroll_expense(gamma, k, 2022)")
case(P, 31, "a temporary worker hired through an agency", 2021).office("a").note("the pay is ours") \
    .pay("a", "t", 90000).at("a", "t", 100).want("payroll_expense(a, t, 2021) = $90,000")
c = case(P, 32, "temporary workers employed by the agency", 2021).office("b").office("agency")
c.note("the pay is ours").pay("b", "agency", 300000, "contract_payment").at("b", "agency", 100)
c.ev("entity(agency)", "agency").want("no payroll_expense(b, agency, 2021)")
for w in "xy":
    c.pay("agency", w, 120000).at("agency", w, 100)
    c.want(f"payroll_expense(agency, {w}, 2021) = $120,000")
case(P, 33, "a nonprofit healthcare entity", 2021).office("m").prior("m", 9000000) \
    .crowd("m", "e", 55, 100000).crowd("m", "f", 10, 200000).crowd("m", "g", 5, 500000) \
    .ev("healthcare_claimed(m, 2021)", "m").judge("nonprofit_healthcare(m, 2021)", True, "m", "it is") \
    .want("owes(m, seattle, payroll_expense_tax, 2021) = $42,500")
c = case(P, 34, "two years, the second estimated by the first", 2021).office("a").prior("a", 9000000)
c.note("5 at $300,000 and 4 at $500,000 are ours; the example gives the totals")
c.crowd("a", "e", 55, 100000).crowd("a", "f", 5, 300000).crowd("a", "g", 4, 500000)
c.crowd("a", "e", 55, 100000, year=2022).crowd("a", "f", 10, 200000, year=2022)
c.crowd("a", "g", 5, 500000, year=2022)
c.want("owes(a, seattle, payroll_expense_tax, 2021) = $44,500",
       "owes(a, seattle, payroll_expense_tax, 2022) = $56,500")
c = case(P, 35, "the second year less than the first", 2022).office("a").prior("a", 9000000)
c.crowd("a", "e", 30, 100000).crowd("a", "f", 5, 200000).crowd("a", "g", 2, 500000)
c.want("owes(a, seattle, payroll_expense_tax, 2022) = $24,000")

# ================================================================ 5-981, the social housing tax
H = "5-981"
DUE = "2026-01-31"


def sht(b, amount, due=DUE):
    return f"owes({b}, seattle, social_housing_tax, {due}) = {usd(amount)}"


case(H, 1, "401(k) contributions count", 2025).pay("able", "x", 875000) \
    .pay("able", "x", 875000, "employee_deferral").want("compensation(able, x, 2025, 4) = $1,750,000")
case(H, 2, "stock counts when it vests", 2025).pay("able", "y", 1600000) \
    .pay("able", "y", 1200000, "stock_transferred").want("compensation(able, y, 2025, 4) = $2,800,000")
case(H, 3, "exercised options do not", 2025).pay("beta", "z", 1600000) \
    .note("what the options were worth is ours").pay("beta", "z", 500000, "option_exercise") \
    .want("compensation(beta, z, 2025, 4) = $1,600,000")
case(H, 4, "supplemental benefits do not", 2025).note("the amount is ours") \
    .pay("firm", "w", 5000, "supplemental_benefit").want("compensation(firm, w, 2025, 4) = $0")


def zyx2(n, title):
    c = case(H, n, title, 2025).office("zyx").note("fifty employees are ours")
    c.crowd("zyx", "e", 50, 100000)
    return c.pay("zyx", "p1", 3000000, "draw").at("zyx", "p1", 100) \
        .pay("zyx", "p2", 2000000, "draw").at("zyx", "p2", 100).want(sht("zyx", 150000))


zyx2(5, "partners' net distributions count")
zyx2(6, "but not a limited partner who does no work").pay("zyx", "lp", 2000000, "owner_payment") \
    .at("zyx", "lp", 100).judge("earned_for_services(zyx, lp, owner_payment)", False, "zyx",
                                "merely an investor")
case(H, 7, "hours method, exclusively in Seattle", 2025).elects("alpha", "housing") \
    .crowd("alpha", "e", 1, 1600000, only=True).want("in_seattle(alpha, e0, 2025, housing) = 100%")
case(H, 8, "770 hours in Seattle", 2025).elects("beta", "housing").pay("beta", "m", 1600000) \
    .hours("beta", "m", 770).want("in_seattle(beta, m, 2025, housing) = 40% within 0.5%")
case(H, 9, "320 hours, and 480 on leave", 2025).elects("gamma", "housing") \
    .pay("gamma", "p", 1600000).hours("gamma", "p", 320) \
    .ev("leave_hours(gamma, p, 2025)", "gamma", 480) \
    .want("in_seattle(gamma, p, 2025, housing) = 22% within 0.5%")
case(H, 10, "$4.3 million, 770 hours in Seattle", 2025).elects("beta", "housing") \
    .pay("beta", "m", 4300000).hours("beta", "m", 770).want(sht("beta", 66000))
c = case(H, 11, "all at the Seattle headquarters", 2025).office("a")
for w in "xyz":
    c.pay("a", w, 1600000).at("a", w, 100).want(f"in_seattle(a, {w}, 2025, housing) = 100%")
case(H, 12, "60 percent at a client in Kent", 2025).office("b").pay("b", "k", 1500000) \
    .pay("b", "l", 800000).pay("b", "m", 1300000).at("b", "k", 100).at("b", "l", 100) \
    .at("b", "m", 40).serves("b", "m", kent=60, seattle=40) \
    .want("seattle_excess(b, k, 2025, 4) = $500,000", sht("b", 25000))
case(H, 13, "telework in Kent and in Seattle", 2025).office("c").pay("c", "r", 850000) \
    .pay("c", "s", 1200000).pay("c", "t", 1400000).at("c", "r", 100).serves("c", "s", kent=100) \
    .serves("c", "t", seattle=100).want("seattle_excess(c, t, 2025, 4) = $400,000", sht("c", 20000))
c = case(H, 14, "offices around the world", 2025).office("u")
for o, city in (("la", "los_angeles"), ("bo", "boston"), ("mi", "milwaukee"), ("si", "singapore")):
    c.office("u", o, city)
c.pay("u", "a", 1500000).pay("u", "b", 4700000).pay("u", "c", 2300000).at("u", "a", 100)
c.at("u", "b", 65).at("u", "b", 35, "la").at("u", "c", 40).at("u", "c", 20, "la")
c.at("u", "c", 15, "bo").at("u", "c", 15, "mi").at("u", "c", 10, "si")
c.serves("u", "c", seattle=40, los_angeles=20, boston=15, milwaukee=15, singapore=10)
c.ev("resides(c, 2025)", "c", "seattle").want(sht("u", 275000))
case(H, 15, "four days a week from home in Seattle", 2025).office("e", "renton_office", "renton") \
    .pay("e", "o", 1600000).at("e", "o", 20, "renton_office").serves("e", "o", seattle=80, renton=20) \
    .want("in_seattle(e, o, 2025, housing) = 100%")
case(H, 16, "51 percent in Seattle, 49 at the Bedford office", 2025) \
    .office("f", "bedford_office", "bedford").pay("f", "n", 1600000) \
    .at("f", "n", 49, "bedford_office").serves("f", "n", seattle=51, bedford=49) \
    .want("in_seattle(f, n, 2025, housing) = 100%")
case(H, 17, "51 percent in Hohman, 49 at the Seattle office", 2025).office("g") \
    .pay("g", "m", 1600000).at("g", "m", 49).serves("g", "m", hohman=51, seattle=49) \
    .want("in_seattle(g, m, 2025, housing) = 0%")
c = case(H, 18, "guaranteed payments and distributions by the quarter", 2026).office("vv")
c.at("vv", "a", 100)
for q in (1, 2, 3, 4):
    c.pay("vv", "a", 125000, "guaranteed_payment", q).pay("vv", "a", 250000, "draw", q)
c.want("no owes(vv, seattle, social_housing_tax, 2026-04-30)",
       "no owes(vv, seattle, social_housing_tax, 2026-07-31)",
       sht("vv", 6250, "2026-10-31"), sht("vv", 18750, "2027-01-31"))
case(H, 19, "a contractor is the hirer's employee", 2025).office("r") \
    .pay("r", "z", 1200000, "contract_payment").at("r", "z", 100).ev("contractor(r, z, 2025)", "r") \
    .ev("included_by(z, z, 2025, draw, r)", "r").note("Z's own business, with the same money") \
    .office("z").pay("z", "z", 1200000, "draw").at("z", "z", 100) \
    .want("seattle_excess(r, z, 2025, 4) = $200,000", "no seattle_excess(z, z, 2025, 4)")
c = case(H, 20, "and of each of two hirers", 2025)
for b in "rs":
    c.office(b).pay(b, "z", 1250000, "contract_payment").at(b, "z", 100) \
        .ev(f"contractor({b}, z, 2025)", b)\
        .want(f"seattle_excess({b}, z, 2025, 4) = $250,000")
case(H, 21, "but not a company", 2025).office("cyberdyne").office("justlaunchit") \
    .pay("cyberdyne", "justlaunchit", 2500000, "contract_payment").at("cyberdyne", "justlaunchit", 100) \
    .ev("entity(justlaunchit)", "justlaunchit").pay("justlaunchit", "e", 1800000) \
    .at("justlaunchit", "e", 100) \
    .want(f"no owes(cyberdyne, seattle, social_housing_tax, {DUE})", sht("justlaunchit", 40000))
case(H, 22, "part of the income from alcohol", 2025).office("l") \
    .note("90 percent, and one employee at $2,000,000, are ours").pay("l", "w", 2000000) \
    .at("l", "w", 100).ev("supports(l, w, 2025)", "l", "both") \
    .ev("preempted_income(l, 2025)", "l", "90%").want("seattle_excess(l, w, 2025, 4) = $100,000")
case(H, 23, "a temporary worker hired through an agency", 2025).office("a").note("the pay is ours") \
    .pay("a", "t", 1100000).at("a", "t", 100).want("seattle_excess(a, t, 2025, 4) = $100,000")
c = case(H, 24, "temporary workers employed by the agency", 2025).office("b").office("agency")
c.note("the pay is ours").pay("b", "agency", 2500000, "contract_payment").at("b", "agency", 100)
c.ev("entity(agency)", "agency").want("no seattle_excess(b, agency, 2025, 4)")
for w in "xy":
    c.pay("agency", w, 1100000).at("agency", w, 100)
    c.want(f"seattle_excess(agency, {w}, 2025, 4) = $100,000")
case(H, 25, "over a million in the second quarter", 2026).office("a") \
    .note("how the $1,200,000 falls in the two quarters is ours").at("a", "w", 100) \
    .pay("a", "w", 600000, q=1).pay("a", "w", 600000, q=2) \
    .want("no owes(a, seattle, social_housing_tax, 2026-04-30)", sht("a", 10000, "2026-07-31"))
c = case(H, 26, "a bonus in December", 2026).office("qrs").at("qrs", "a", 100)
for q in (1, 2, 3, 4):
    c.pay("qrs", "a", 200000, q=q)
c.pay("qrs", "a", 300000, "bonus").want(
    *(f"no owes(qrs, seattle, social_housing_tax, 2026-{d})" for d in ("04-30", "07-31", "10-31")),
    sht("qrs", 5000, "2027-01-31"))
case(H, 27, "leaves after the first quarter", 2026).office("tt").at("tt", "a", 100) \
    .note("$1,200,000 is ours").pay("tt", "a", 1200000, q=1).want(
    sht("tt", 10000, "2026-04-30"),
    *(f"no owes(tt, seattle, social_housing_tax, {d})" for d in ("2026-07-31", "2026-10-31", "2027-01-31")))
c = case(H, 28, "the hours method by the quarter", 2026).elects("globex", "housing")
c.hours("globex", "a", 900)
for q, h in ((1, 200), (2, 180), (3, 300)):
    c.ev(f"quarter_hours_in_seattle(globex, a, 2026, {q})", "globex", h)
    c.ev(f"quarter_hours_everywhere(globex, a, 2026, {q})", "globex", 480)
for q in (1, 2, 3, 4):
    c.pay("globex", "a", 600000, q=q)
c.pay("globex", "a", 480000, "bonus")
c.want("sht_to_date(globex, 2026, 4) = $44,062.50", sht("globex", 3750, "2026-07-31"),
       sht("globex", 18750, "2026-10-31"), sht("globex", 21562.50, "2027-01-31"))
for n, title, a, b, total in ((29, "estimated by the year before, and more", 1550000, 1150000, 35000),
                              (30, "estimated by the year before, and less", 1450000, 1050000, 25000)):
    case(H, n, title, 2026).office("ee").at("ee", "a", 100).at("ee", "b", 100) \
        .pay("ee", "a", a).pay("ee", "b", b) \
        .want(f"sht_to_date(ee, 2026, 4) = {usd(total)}")
# 31 gives totals by quarter that fall in the fourth, and no payments they could come from.

# ================================================================ 5-013, the B&O threshold
B = "5-013"


def gross(c, b, q, cls, amount, less=0):
    c.ev(f"gross_income({b}, {c.year}, {q}, {cls})", b, usd(amount))
    if less:
        c.ev(f"deductions({b}, {c.year}, {q}, {cls})", b, usd(less))
    return c


c = case(B, 1, "retail, by the quarter", 2026).ev("files_quarterly(x, 2026)", "x")
gross(c, "x", 1, "retailing", 5100000, 3600000)
gross(c, "x", 2, "retailing", 6000000, 4000000)
c.want("standard_deduction(x, 2026, 1, 0.342%) = $1,500,000",
       "standard_deduction(x, 2026, 2, 0.342%) = $500,000", "bo_line(x, 2026, 1, 0.342%) = $0",
       "bo_line(x, 2026, 2, 0.342%) = $5,130")
c = case(B, 2, "under the threshold", 2026)
gross(c, "y", 4, "service", 1200000)
gross(c, "y", 4, "retailing", 800000, 80000)
c.want("taxable_revenue(y, 2026) = $1,920,000", "no owes(y, seattle, business_license_tax, 2026)")
c = gross(case(B, 3, "freight", 2026), "aa", 4, "transporting_freight", 5000000, 2900000)
c.want("owes(aa, seattle, business_license_tax, 2026) = $658")
c = gross(case(B, 4, "apportioned service income", 2026), "y", 4, "service", 3000000)
c.want("standard_deduction(y, 2026, 1, 0.658%) = $2,000,000")

OUT.mkdir(parents=True, exist_ok=True)
for c in cases:
    c.write()
