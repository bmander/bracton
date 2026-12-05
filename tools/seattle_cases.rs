//! Write the worked examples of Seattle Director's Rules 5-980, 5-981 and 5-013 as case files.
//!
//! ```text
//! cargo run --release -p tools --bin seattle_cases -- DIRECTORY [--large]
//! ```
//!
//! Each example's facts are given in the words of the rules, and what it concludes is the expectation.
//! Comments marked "ours" are figures an example leaves out. --large adds the examples with thousands
//! of employees, which are written only when asked for.

use bracton::text::grouped;
use std::fmt::Display;
use std::path::{Path, PathBuf};

const RULES: [(&str, &str); 3] =
    [("5-980", "seattle_payroll"), ("5-981", "seattle_housing"), ("5-013", "seattle_bo")];

/// Where the cases go, whether the large ones are wanted, and where the rules are.
struct Config {
    out: PathBuf,
    large: bool,
    /// The rules by name, as files in this project use them; or by path, for cases written outside it.
    rule_path: Option<String>,
}

impl Config {
    fn use_line(&self, rules: &str) -> String {
        match &self.rule_path {
            None => format!("use rules.{rules}"),
            Some(path) => format!("use \"{path}/{rules}.brac\""),
        }
    }
}

fn usd(x: f64) -> String {
    if x != x.trunc() {
        let s = format!("{x:.2}");
        let (whole, cents) = s.split_once('.').unwrap();
        format!("${}.{cents}", grouped(whole))
    } else {
        format!("${}", grouped(&(x as i64).to_string()))
    }
}

/// Where each of a crowd of employees works.
#[derive(Clone, Copy)]
enum Where {
    /// All at the office, in the given year or the case's.
    Office(Option<u32>),
    /// So many hours in Seattle, full time.
    Hours(u32),
    /// Only in Seattle.
    Only,
}

struct Case {
    rule: &'static str,
    n: u32,
    title: &'static str,
    year: u32,
    large: bool,
    lines: Vec<String>,
    expects: Vec<String>,
    on: String,
}

impl Case {
    fn ev(&mut self, text: &str, by: &str) -> &mut Self {
        self.lines.push(format!("event {text} on {} attested by {by}", self.on));
        self
    }

    fn ev_is(&mut self, text: &str, by: &str, value: impl Display) -> &mut Self {
        self.lines.push(format!("event {text} = {value} on {} attested by {by}", self.on));
        self
    }

    fn payment(&mut self, b: &str, w: &str, amount: f64, kind: &str, q: u32, year: Option<u32>)
               -> &mut Self {
        let year = year.unwrap_or(self.year);
        self.ev_is(&format!("payment({b}, {w}, {year}, {q}, {kind}, {kind})"), b, usd(amount))
    }

    fn pay(&mut self, b: &str, w: &str, amount: f64) -> &mut Self {
        self.payment(b, w, amount, "salary", 4, None)
    }

    fn pay_as(&mut self, b: &str, w: &str, amount: f64, kind: &str) -> &mut Self {
        self.payment(b, w, amount, kind, 4, None)
    }

    fn office(&mut self, b: &str) -> &mut Self {
        self.office_in(b, "office", "seattle")
    }

    fn office_in(&mut self, b: &str, name: &str, city: &str) -> &mut Self {
        self.ev_is(&format!("business_location({b}, {name})"), b, city)
    }

    fn at(&mut self, b: &str, w: &str, share: u32) -> &mut Self {
        self.at_loc(b, w, share, "office", None)
    }

    fn at_loc(&mut self, b: &str, w: &str, share: u32, loc: &str, year: Option<u32>) -> &mut Self {
        let year = year.unwrap_or(self.year);
        self.ev_is(&format!("duties_at({b}, {w}, {year}, {loc})"), b, format!("{share}%"))
    }

    fn serves(&mut self, b: &str, w: &str, cities: &[(&str, u32)]) -> &mut Self {
        for (city, share) in cities {
            self.ev_is(&format!("service_in({b}, {w}, {}, {city})", self.year), b,
                       format!("{share}%"));
        }
        self
    }

    fn hours(&mut self, b: &str, w: &str, n: u32) -> &mut Self {
        let year = self.year;
        self.ev_is(&format!("hours_in_seattle({b}, {w}, {year})"), b, n);
        self.ev(&format!("full_time({b}, {w}, {year})"), b)
    }

    fn elects(&mut self, b: &str, tax: &str) -> &mut Self {
        self.ev(&format!("elects_hours({b}, {tax}, {})", self.year), b)
    }

    fn prior(&mut self, b: &str, amount: f64) -> &mut Self {
        self.ev_is(&format!("reported_payroll({b}, {})", self.year - 1), b, usd(amount))
    }

    fn crowd_where(&mut self, b: &str, tag: &str, n: u32, salary: f64, place: Where) -> &mut Self {
        for i in 0..n {
            let w = format!("{tag}{i}");
            match place {
                Where::Office(year) => {
                    self.payment(b, &w, salary, "salary", 4, year);
                    self.at_loc(b, &w, 100, "office", year);
                }
                Where::Hours(hours) => {
                    self.pay(b, &w, salary).hours(b, &w, hours);
                }
                Where::Only => {
                    self.pay(b, &w, salary);
                    self.ev(&format!("only_in_seattle({b}, {w}, {})", self.year), b);
                }
            }
        }
        self
    }

    fn crowd(&mut self, b: &str, tag: &str, n: u32, salary: f64) -> &mut Self {
        self.crowd_where(b, tag, n, salary, Where::Office(None))
    }

    fn judge(&mut self, text: &str, yes: bool, by: &str, why: &str) -> &mut Self {
        let yes = if yes { "yes" } else { "no" };
        self.lines.push(format!("answer {text} is {yes} on {} by someone for {by} because \"{why}\"",
                                self.on));
        self
    }

    fn note(&mut self, text: &str) -> &mut Self {
        self.lines.push(format!("# {text}"));
        self
    }

    fn want(&mut self, texts: &[&str]) -> &mut Self {
        self.expects.extend(texts.iter().map(|t| format!("expect {t}")));
        self
    }

    fn write(&self, config: &Config) -> std::io::Result<()> {
        if self.large && !config.large {
            return Ok(());
        }
        let name = format!("{}-{:02}", self.rule, self.n);
        let rules = RULES.iter().find(|(r, _)| *r == self.rule).unwrap().1;
        let mut text = vec![
            format!("case rule_{}_{} \"Director's Rule {}, example {}: {}\"",
                    self.rule.replace('-', "_"), self.n, self.rule, self.n, self.title),
            String::new(),
            config.use_line(rules),
            String::new(),
        ];
        text.extend(self.lines.iter().cloned());
        text.push(String::new());
        text.extend(self.expects.iter().cloned());
        std::fs::write(config.out.join(format!("{name}.brac")), text.join("\n") + "\n")
    }
}

#[derive(Default)]
struct Cases(Vec<Case>);

impl Cases {
    fn case(&mut self, rule: &'static str, n: u32, title: &'static str, year: u32) -> &mut Case {
        self.make(rule, n, title, year, false)
    }

    fn large(&mut self, rule: &'static str, n: u32, title: &'static str, year: u32) -> &mut Case {
        self.make(rule, n, title, year, true)
    }

    fn make(&mut self, rule: &'static str, n: u32, title: &'static str, year: u32, large: bool)
            -> &mut Case {
        self.0.push(Case { rule, n, title, year, large, lines: vec![], expects: vec![],
                           on: format!("{year}-12-31") });
        self.0.last_mut().unwrap()
    }
}

// ================================================================ 5-980, the payroll expense tax
const P: &str = "5-980";

fn zyx<'a>(cs: &'a mut Cases, n: u32, title: &'static str) -> &'a mut Case {
    let c = cs.case(P, n, title, 2021).office("zyx").prior("zyx", 7500000.0);
    c.note("how many, and how the partners share, is ours");
    c.crowd("zyx", "e", 50, 100000.0);
    for w in ["p1", "p2"] {
        c.pay_as("zyx", w, 2500000.0, "draw").at("zyx", w, 100);
    }
    c.want(&["total_payroll(zyx, 2021) = $10,000,000"])
}

fn payroll(cs: &mut Cases) {
    cs.case(P, 1, "401(k) contributions count", 2021).pay("able", "x", 166250.0)
        .pay_as("able", "x", 8750.0, "employee_deferral")
        .want(&["compensation(able, x, 2021, 4) = $175,000"]);
    cs.case(P, 2, "stock counts when it vests", 2021).pay("able", "y", 160000.0)
        .pay_as("able", "y", 20000.0, "stock_transferred")
        .want(&["compensation(able, y, 2021, 4) = $180,000"]);
    cs.case(P, 3, "exercised options do not", 2021).pay("beta", "z", 160000.0)
        .note("what the options were worth is ours").pay_as("beta", "z", 50000.0, "option_exercise")
        .want(&["compensation(beta, z, 2021, 4) = $160,000"]);
    cs.case(P, 4, "supplemental benefits do not", 2021).note("the amount is ours")
        .pay_as("firm", "w", 5000.0, "supplemental_benefit")
        .want(&["compensation(firm, w, 2021, 4) = $0"]);

    zyx(cs, 5, "partners' net distributions count");
    zyx(cs, 6, "but not a limited partner who does no work")
        .pay_as("zyx", "lp", 2000000.0, "owner_payment").at("zyx", "lp", 100)
        .judge("earned_for_services(zyx, lp, owner_payment)", false, "zyx", "merely an investor");
    cs.case(P, 7, "hours method, exclusively in Seattle", 2021).elects("alpha", "payroll")
        .crowd_where("alpha", "e", 1, 160000.0, Where::Only)
        .want(&["in_seattle(alpha, e0, 2021, payroll) = 100%"]);
    cs.case(P, 8, "770 hours in Seattle", 2022).elects("beta", "payroll").pay("beta", "m", 160000.0)
        .hours("beta", "m", 770).want(&["in_seattle(beta, m, 2022, payroll) = 40% within 0.5%"]);
    cs.case(P, 9, "320 hours, and 480 on leave", 2022).elects("gamma", "payroll")
        .pay("gamma", "p", 160000.0).hours("gamma", "p", 320)
        .ev_is("leave_hours(gamma, p, 2022)", "gamma", 480)
        .want(&["in_seattle(gamma, p, 2022, payroll) = 22% within 0.5%"]);
    let c = cs.case(P, 10, "all at the Seattle headquarters", 2021).office("a");
    for w in ["x", "y", "z"] {
        c.pay("a", w, 160000.0).at("a", w, 100)
            .want(&[&format!("in_seattle(a, {w}, 2021, payroll) = 100%")]);
    }
    cs.case(P, 11, "60 percent at a client in Kent", 2021).office("b").pay("b", "k", 160000.0)
        .pay("b", "l", 160000.0).pay("b", "m", 160000.0).at("b", "k", 100).at("b", "l", 100)
        .at("b", "m", 40).serves("b", "m", &[("kent", 60), ("seattle", 40)])
        .want(&["in_seattle(b, k, 2021, payroll) = 100%", "in_seattle(b, l, 2021, payroll) = 100%",
                "in_seattle(b, m, 2021, payroll) = 0%"]);
    cs.case(P, 12, "telework in Kent and in Seattle", 2021).office("c").pay("c", "r", 160000.0)
        .pay("c", "s", 160000.0).pay("c", "t", 160000.0).at("c", "r", 100)
        .serves("c", "s", &[("kent", 100)]).serves("c", "t", &[("seattle", 100)])
        .want(&["in_seattle(c, r, 2021, payroll) = 100%", "in_seattle(c, s, 2021, payroll) = 0%",
                "in_seattle(c, t, 2021, payroll) = 100%"]);
    cs.case(P, 13, "a technician in no one city", 2021).office("d").pay("d", "p", 160000.0)
        .serves("d", "p", &[("seattle", 15), ("redmond", 20), ("bellevue", 25), ("renton", 30)])
        .note("the example says only that it is where P resides; Seattle is ours")
        .ev_is("resides(p, 2021)", "p", "seattle")
        .want(&["in_seattle(d, p, 2021, payroll) = 100%"]);
    cs.case(P, 14, "four days a week from home in Seattle", 2021)
        .office_in("e", "renton_office", "renton").pay("e", "o", 160000.0)
        .at_loc("e", "o", 20, "renton_office", None)
        .serves("e", "o", &[("seattle", 80), ("renton", 20)])
        .want(&["in_seattle(e, o, 2021, payroll) = 100%"]);
    cs.case(P, 15, "51 percent in Seattle, 49 at the Bedford office", 2022)
        .office_in("f", "bedford_office", "bedford").pay("f", "n", 160000.0)
        .at_loc("f", "n", 49, "bedford_office", None)
        .serves("f", "n", &[("seattle", 51), ("bedford", 49)])
        .want(&["in_seattle(f, n, 2022, payroll) = 100%"]);
    cs.case(P, 16, "51 percent in Hohman, 49 at the Seattle office", 2022).office("g")
        .pay("g", "m", 160000.0).at("g", "m", 49)
        .serves("g", "m", &[("hohman", 51), ("seattle", 49)])
        .want(&["in_seattle(g, m, 2022, payroll) = 0%"]);
    cs.case(P, 17, "$10 million of payroll", 2021).office("a").prior("a", 9000000.0)
        .crowd("a", "e", 55, 100000.0).crowd("a", "f", 10, 200000.0).crowd("a", "g", 5, 500000.0)
        .want(&["owes(a, seattle, payroll_expense_tax, 2021) = $56,500"]);
    cs.large(P, 18, "$1.2 billion of payroll", 2021).office("b").prior("b", 1100000000.0)
        .crowd("b", "e", 10500, 100000.0).crowd("b", "f", 500, 200000.0)
        .crowd("b", "g", 100, 500000.0)
        .want(&["owes(b, seattle, payroll_expense_tax, 2021) = $2,600,000"]);
    cs.large(P, 19, "$750 million of payroll", 2021).office("b").prior("b", 1100000000.0)
        .crowd("b", "e", 6600, 100000.0).crowd("b", "f", 300, 200000.0)
        .crowd("b", "g", 60, 500000.0)
        .want(&["owes(b, seattle, payroll_expense_tax, 2021) = $990,000"]);
    cs.case(P, 20, "by the hours method", 2021).elects("alpha", "payroll").prior("alpha", 9000000.0)
        .crowd_where("alpha", "f", 30, 200000.0, Where::Hours(960))
        .crowd_where("alpha", "g", 5, 500000.0, Where::Hours(1536))
        .note("35 at $100,000 is ours; the example gives their total")
        .crowd_where("alpha", "e", 35, 100000.0, Where::Only)
        .want(&["total_payroll(alpha, 2021) = $8,500,000",
                "owes(alpha, seattle, payroll_expense_tax, 2021) = $55,000"]);
    cs.large(P, 21, "by the hours method, $685 million", 2021).elects("beta", "payroll")
        .prior("beta", 1100000000.0).crowd_where("beta", "f", 2500, 200000.0, Where::Hours(576))
        .crowd_where("beta", "g", 1000, 400000.0, Where::Hours(1152))
        .crowd_where("beta", "h", 100, 500000.0, Where::Hours(1728))
        .note("2,500 at $100,000 is ours; the example gives their total")
        .crowd_where("beta", "e", 2500, 100000.0, Where::Only)
        .want(&["total_payroll(beta, 2021) = $685,000,000",
                "owes(beta, seattle, payroll_expense_tax, 2021) = $6,465,000"]);
    cs.case(P, 22, "over the threshold last year, under it this year", 2021).office("a")
        .prior("a", 9000000.0).crowd("a", "e", 25, 100000.0).crowd("a", "f", 5, 200000.0)
        .crowd("a", "g", 3, 500000.0).note("the same people in 2022 are ours")
        .crowd_where("a", "e", 25, 100000.0, Where::Office(Some(2022)))
        .crowd_where("a", "f", 5, 200000.0, Where::Office(Some(2022)))
        .want(&["owes(a, seattle, payroll_expense_tax, 2021) = $32,500",
                "no owes(a, seattle, payroll_expense_tax, 2022)"]);
    for (n, title, share) in [(23, "a supermarket", 75), (24, "a food wholesaler", 100),
                              (25, "a food manufacturer", 100)] {
        cs.case(P, n, title, 2021).office("abc").prior("abc", 9000000.0)
            .crowd("abc", "f", 2, 200000.0)
            .ev_is("grocery_share(abc, 2021)", "abc", format!("{share}%"))
            .want(&["no owes(abc, seattle, payroll_expense_tax, 2021)"]);
    }
    cs.case(P, 26, "a contractor is the hirer's employee", 2021).office("r")
        .pay_as("r", "z", 175000.0, "contract_payment").at("r", "z", 100)
        .ev("contractor(r, z, 2021)", "r").ev("included_by(z, z, 2021, draw, r)", "r")
        .note("Z's own business, with the same money")
        .office("z").pay_as("z", "z", 175000.0, "draw").at("z", "z", 100)
        .want(&["payroll_expense(r, z, 2021) = $175,000", "payroll_expense(z, z, 2021) = $0"]);
    let c = cs.case(P, 27, "and of each of two hirers", 2021);
    for b in ["r", "s"] {
        c.office(b).pay_as(b, "z", 175000.0, "contract_payment").at(b, "z", 100)
            .ev(&format!("contractor({b}, z, 2021)"), b)
            .want(&[&format!("payroll_expense({b}, z, 2021) = $175,000")]);
    }
    cs.case(P, 28, "but not a company", 2021).office("r").office("small_tech")
        .pay_as("r", "small_tech", 175000.0, "contract_payment").at("r", "small_tech", 100)
        .ev("entity(small_tech)", "small_tech").note("what E is paid is ours")
        .pay("small_tech", "e", 150000.0).at("small_tech", "e", 100)
        .want(&["no payroll_expense(r, small_tech, 2021)",
                "payroll_expense(small_tech, e, 2021) = $150,000"]);
    cs.case(P, 29, "90 percent from alcohol", 2021).office("l")
        .note("one employee at $200,000 is ours")
        .pay("l", "w", 200000.0).at("l", "w", 100).ev_is("supports(l, w, 2021)", "l", "both")
        .ev_is("preempted_income(l, 2021)", "l", "90%")
        .want(&["payroll_expense(l, w, 2021) = $20,000"]);
    cs.case(P, 30, "three days in Seattle", 2022).elects("gamma", "payroll")
        .note("3 days of 8 hours, and the pay, are ours").pay("gamma", "k", 200000.0)
        .hours("gamma", "k", 24).want(&["no payroll_expense(gamma, k, 2022)"]);
    cs.case(P, 31, "a temporary worker hired through an agency", 2021).office("a")
        .note("the pay is ours").pay("a", "t", 90000.0).at("a", "t", 100)
        .want(&["payroll_expense(a, t, 2021) = $90,000"]);
    let c = cs.case(P, 32, "temporary workers employed by the agency", 2021).office("b")
        .office("agency");
    c.note("the pay is ours").pay_as("b", "agency", 300000.0, "contract_payment")
        .at("b", "agency", 100);
    c.ev("entity(agency)", "agency").want(&["no payroll_expense(b, agency, 2021)"]);
    for w in ["x", "y"] {
        c.pay("agency", w, 120000.0).at("agency", w, 100);
        c.want(&[&format!("payroll_expense(agency, {w}, 2021) = $120,000")]);
    }
    cs.case(P, 33, "a nonprofit healthcare entity", 2021).office("m").prior("m", 9000000.0)
        .crowd("m", "e", 55, 100000.0).crowd("m", "f", 10, 200000.0).crowd("m", "g", 5, 500000.0)
        .ev("healthcare_claimed(m, 2021)", "m")
        .judge("nonprofit_healthcare(m, 2021)", true, "m", "it is")
        .want(&["owes(m, seattle, payroll_expense_tax, 2021) = $42,500"]);
    let c = cs.case(P, 34, "two years, the second estimated by the first", 2021).office("a")
        .prior("a", 9000000.0);
    c.note("5 at $300,000 and 4 at $500,000 are ours; the example gives the totals");
    c.crowd("a", "e", 55, 100000.0).crowd("a", "f", 5, 300000.0).crowd("a", "g", 4, 500000.0);
    c.crowd_where("a", "e", 55, 100000.0, Where::Office(Some(2022)))
        .crowd_where("a", "f", 10, 200000.0, Where::Office(Some(2022)));
    c.crowd_where("a", "g", 5, 500000.0, Where::Office(Some(2022)));
    c.want(&["owes(a, seattle, payroll_expense_tax, 2021) = $44,500",
             "owes(a, seattle, payroll_expense_tax, 2022) = $56,500"]);
    let c = cs.case(P, 35, "the second year less than the first", 2022).office("a")
        .prior("a", 9000000.0);
    c.crowd("a", "e", 30, 100000.0).crowd("a", "f", 5, 200000.0).crowd("a", "g", 2, 500000.0);
    c.want(&["owes(a, seattle, payroll_expense_tax, 2022) = $24,000"]);
}

// ================================================================ 5-981, the social housing tax
const H: &str = "5-981";
const DUE: &str = "2026-01-31";

fn sht(b: &str, amount: f64) -> String {
    sht_due(b, amount, DUE)
}

fn sht_due(b: &str, amount: f64, due: &str) -> String {
    format!("owes({b}, seattle, social_housing_tax, {due}) = {}", usd(amount))
}

fn zyx2<'a>(cs: &'a mut Cases, n: u32, title: &'static str) -> &'a mut Case {
    let c = cs.case(H, n, title, 2025).office("zyx").note("fifty employees are ours");
    c.crowd("zyx", "e", 50, 100000.0);
    c.pay_as("zyx", "p1", 3000000.0, "draw").at("zyx", "p1", 100)
        .pay_as("zyx", "p2", 2000000.0, "draw").at("zyx", "p2", 100)
        .want(&[&sht("zyx", 150000.0)])
}

fn housing(cs: &mut Cases) {
    cs.case(H, 1, "401(k) contributions count", 2025).pay("able", "x", 875000.0)
        .pay_as("able", "x", 875000.0, "employee_deferral")
        .want(&["compensation(able, x, 2025, 4) = $1,750,000"]);
    cs.case(H, 2, "stock counts when it vests", 2025).pay("able", "y", 1600000.0)
        .pay_as("able", "y", 1200000.0, "stock_transferred")
        .want(&["compensation(able, y, 2025, 4) = $2,800,000"]);
    cs.case(H, 3, "exercised options do not", 2025).pay("beta", "z", 1600000.0)
        .note("what the options were worth is ours").pay_as("beta", "z", 500000.0, "option_exercise")
        .want(&["compensation(beta, z, 2025, 4) = $1,600,000"]);
    cs.case(H, 4, "supplemental benefits do not", 2025).note("the amount is ours")
        .pay_as("firm", "w", 5000.0, "supplemental_benefit")
        .want(&["compensation(firm, w, 2025, 4) = $0"]);

    zyx2(cs, 5, "partners' net distributions count");
    zyx2(cs, 6, "but not a limited partner who does no work")
        .pay_as("zyx", "lp", 2000000.0, "owner_payment").at("zyx", "lp", 100)
        .judge("earned_for_services(zyx, lp, owner_payment)", false, "zyx", "merely an investor");
    cs.case(H, 7, "hours method, exclusively in Seattle", 2025).elects("alpha", "housing")
        .crowd_where("alpha", "e", 1, 1600000.0, Where::Only)
        .want(&["in_seattle(alpha, e0, 2025, housing) = 100%"]);
    cs.case(H, 8, "770 hours in Seattle", 2025).elects("beta", "housing")
        .pay("beta", "m", 1600000.0).hours("beta", "m", 770)
        .want(&["in_seattle(beta, m, 2025, housing) = 40% within 0.5%"]);
    cs.case(H, 9, "320 hours, and 480 on leave", 2025).elects("gamma", "housing")
        .pay("gamma", "p", 1600000.0).hours("gamma", "p", 320)
        .ev_is("leave_hours(gamma, p, 2025)", "gamma", 480)
        .want(&["in_seattle(gamma, p, 2025, housing) = 22% within 0.5%"]);
    cs.case(H, 10, "$4.3 million, 770 hours in Seattle", 2025).elects("beta", "housing")
        .pay("beta", "m", 4300000.0).hours("beta", "m", 770).want(&[&sht("beta", 66000.0)]);
    let c = cs.case(H, 11, "all at the Seattle headquarters", 2025).office("a");
    for w in ["x", "y", "z"] {
        c.pay("a", w, 1600000.0).at("a", w, 100)
            .want(&[&format!("in_seattle(a, {w}, 2025, housing) = 100%")]);
    }
    cs.case(H, 12, "60 percent at a client in Kent", 2025).office("b").pay("b", "k", 1500000.0)
        .pay("b", "l", 800000.0).pay("b", "m", 1300000.0).at("b", "k", 100).at("b", "l", 100)
        .at("b", "m", 40).serves("b", "m", &[("kent", 60), ("seattle", 40)])
        .want(&["seattle_excess(b, k, 2025, 4) = $500,000", &sht("b", 25000.0)]);
    cs.case(H, 13, "telework in Kent and in Seattle", 2025).office("c").pay("c", "r", 850000.0)
        .pay("c", "s", 1200000.0).pay("c", "t", 1400000.0).at("c", "r", 100)
        .serves("c", "s", &[("kent", 100)]).serves("c", "t", &[("seattle", 100)])
        .want(&["seattle_excess(c, t, 2025, 4) = $400,000", &sht("c", 20000.0)]);
    let c = cs.case(H, 14, "offices around the world", 2025).office("u");
    for (o, city) in [("la", "los_angeles"), ("bo", "boston"), ("mi", "milwaukee"),
                      ("si", "singapore")] {
        c.office_in("u", o, city);
    }
    c.pay("u", "a", 1500000.0).pay("u", "b", 4700000.0).pay("u", "c", 2300000.0)
        .at("u", "a", 100);
    c.at("u", "b", 65).at_loc("u", "b", 35, "la", None).at("u", "c", 40)
        .at_loc("u", "c", 20, "la", None);
    c.at_loc("u", "c", 15, "bo", None).at_loc("u", "c", 15, "mi", None)
        .at_loc("u", "c", 10, "si", None);
    c.serves("u", "c", &[("seattle", 40), ("los_angeles", 20), ("boston", 15), ("milwaukee", 15),
                         ("singapore", 10)]);
    c.ev_is("resides(c, 2025)", "c", "seattle").want(&[&sht("u", 275000.0)]);
    cs.case(H, 15, "four days a week from home in Seattle", 2025)
        .office_in("e", "renton_office", "renton").pay("e", "o", 1600000.0)
        .at_loc("e", "o", 20, "renton_office", None)
        .serves("e", "o", &[("seattle", 80), ("renton", 20)])
        .want(&["in_seattle(e, o, 2025, housing) = 100%"]);
    cs.case(H, 16, "51 percent in Seattle, 49 at the Bedford office", 2025)
        .office_in("f", "bedford_office", "bedford").pay("f", "n", 1600000.0)
        .at_loc("f", "n", 49, "bedford_office", None)
        .serves("f", "n", &[("seattle", 51), ("bedford", 49)])
        .want(&["in_seattle(f, n, 2025, housing) = 100%"]);
    cs.case(H, 17, "51 percent in Hohman, 49 at the Seattle office", 2025).office("g")
        .pay("g", "m", 1600000.0).at("g", "m", 49)
        .serves("g", "m", &[("hohman", 51), ("seattle", 49)])
        .want(&["in_seattle(g, m, 2025, housing) = 0%"]);
    let c = cs.case(H, 18, "guaranteed payments and distributions by the quarter", 2026)
        .office("vv");
    c.at("vv", "a", 100);
    for q in 1..=4 {
        c.payment("vv", "a", 125000.0, "guaranteed_payment", q, None)
            .payment("vv", "a", 250000.0, "draw", q, None);
    }
    c.want(&["no owes(vv, seattle, social_housing_tax, 2026-04-30)",
             "no owes(vv, seattle, social_housing_tax, 2026-07-31)",
             &sht_due("vv", 6250.0, "2026-10-31"), &sht_due("vv", 18750.0, "2027-01-31")]);
    cs.case(H, 19, "a contractor is the hirer's employee", 2025).office("r")
        .pay_as("r", "z", 1200000.0, "contract_payment").at("r", "z", 100)
        .ev("contractor(r, z, 2025)", "r").ev("included_by(z, z, 2025, draw, r)", "r")
        .note("Z's own business, with the same money")
        .office("z").pay_as("z", "z", 1200000.0, "draw").at("z", "z", 100)
        .want(&["seattle_excess(r, z, 2025, 4) = $200,000", "no seattle_excess(z, z, 2025, 4)"]);
    let c = cs.case(H, 20, "and of each of two hirers", 2025);
    for b in ["r", "s"] {
        c.office(b).pay_as(b, "z", 1250000.0, "contract_payment").at(b, "z", 100)
            .ev(&format!("contractor({b}, z, 2025)"), b)
            .want(&[&format!("seattle_excess({b}, z, 2025, 4) = $250,000")]);
    }
    cs.case(H, 21, "but not a company", 2025).office("cyberdyne").office("justlaunchit")
        .pay_as("cyberdyne", "justlaunchit", 2500000.0, "contract_payment")
        .at("cyberdyne", "justlaunchit", 100)
        .ev("entity(justlaunchit)", "justlaunchit").pay("justlaunchit", "e", 1800000.0)
        .at("justlaunchit", "e", 100)
        .want(&[&format!("no owes(cyberdyne, seattle, social_housing_tax, {DUE})"),
                &sht("justlaunchit", 40000.0)]);
    cs.case(H, 22, "part of the income from alcohol", 2025).office("l")
        .note("90 percent, and one employee at $2,000,000, are ours").pay("l", "w", 2000000.0)
        .at("l", "w", 100).ev_is("supports(l, w, 2025)", "l", "both")
        .ev_is("preempted_income(l, 2025)", "l", "90%")
        .want(&["seattle_excess(l, w, 2025, 4) = $100,000"]);
    cs.case(H, 23, "a temporary worker hired through an agency", 2025).office("a")
        .note("the pay is ours").pay("a", "t", 1100000.0).at("a", "t", 100)
        .want(&["seattle_excess(a, t, 2025, 4) = $100,000"]);
    let c = cs.case(H, 24, "temporary workers employed by the agency", 2025).office("b")
        .office("agency");
    c.note("the pay is ours").pay_as("b", "agency", 2500000.0, "contract_payment")
        .at("b", "agency", 100);
    c.ev("entity(agency)", "agency").want(&["no seattle_excess(b, agency, 2025, 4)"]);
    for w in ["x", "y"] {
        c.pay("agency", w, 1100000.0).at("agency", w, 100);
        c.want(&[&format!("seattle_excess(agency, {w}, 2025, 4) = $100,000")]);
    }
    cs.case(H, 25, "over a million in the second quarter", 2026).office("a")
        .note("how the $1,200,000 falls in the two quarters is ours").at("a", "w", 100)
        .payment("a", "w", 600000.0, "salary", 1, None)
        .payment("a", "w", 600000.0, "salary", 2, None)
        .want(&["no owes(a, seattle, social_housing_tax, 2026-04-30)",
                &sht_due("a", 10000.0, "2026-07-31")]);
    let c = cs.case(H, 26, "a bonus in December", 2026).office("qrs").at("qrs", "a", 100);
    for q in 1..=4 {
        c.payment("qrs", "a", 200000.0, "salary", q, None);
    }
    c.pay_as("qrs", "a", 300000.0, "bonus");
    for d in ["04-30", "07-31", "10-31"] {
        c.want(&[&format!("no owes(qrs, seattle, social_housing_tax, 2026-{d})")]);
    }
    c.want(&[&sht_due("qrs", 5000.0, "2027-01-31")]);
    let c = cs.case(H, 27, "leaves after the first quarter", 2026).office("tt").at("tt", "a", 100)
        .note("$1,200,000 is ours").payment("tt", "a", 1200000.0, "salary", 1, None)
        .want(&[&sht_due("tt", 10000.0, "2026-04-30")]);
    for d in ["2026-07-31", "2026-10-31", "2027-01-31"] {
        c.want(&[&format!("no owes(tt, seattle, social_housing_tax, {d})")]);
    }
    let c = cs.case(H, 28, "the hours method by the quarter", 2026).elects("globex", "housing");
    c.hours("globex", "a", 900);
    for (q, h) in [(1, 200), (2, 180), (3, 300)] {
        c.ev_is(&format!("quarter_hours_in_seattle(globex, a, 2026, {q})"), "globex", h);
        c.ev_is(&format!("quarter_hours_everywhere(globex, a, 2026, {q})"), "globex", 480);
    }
    for q in 1..=4 {
        c.payment("globex", "a", 600000.0, "salary", q, None);
    }
    c.pay_as("globex", "a", 480000.0, "bonus");
    c.want(&["sht_to_date(globex, 2026, 4) = $44,062.50", &sht_due("globex", 3750.0, "2026-07-31"),
             &sht_due("globex", 18750.0, "2026-10-31"),
             &sht_due("globex", 21562.50, "2027-01-31")]);
    for (n, title, a, b, total) in
        [(29, "estimated by the year before, and more", 1550000.0, 1150000.0, 35000.0),
         (30, "estimated by the year before, and less", 1450000.0, 1050000.0, 25000.0)] {
        cs.case(H, n, title, 2026).office("ee").at("ee", "a", 100).at("ee", "b", 100)
            .pay("ee", "a", a).pay("ee", "b", b)
            .want(&[&format!("sht_to_date(ee, 2026, 4) = {}", usd(total))]);
    }
    // 31 gives totals by quarter that fall in the fourth, and no payments they could come from.
}

// ================================================================ 5-013, the B&O threshold
const B: &str = "5-013";

fn gross<'a>(c: &'a mut Case, b: &str, q: u32, cls: &str, amount: f64, less: f64)
             -> &'a mut Case {
    let year = c.year;
    c.ev_is(&format!("gross_income({b}, {year}, {q}, {cls})"), b, usd(amount));
    if less != 0.0 {
        c.ev_is(&format!("deductions({b}, {year}, {q}, {cls})"), b, usd(less));
    }
    c
}

fn business(cs: &mut Cases) {
    let c = cs.case(B, 1, "retail, by the quarter", 2026).ev("files_quarterly(x, 2026)", "x");
    gross(c, "x", 1, "retailing", 5100000.0, 3600000.0);
    gross(c, "x", 2, "retailing", 6000000.0, 4000000.0);
    c.want(&["standard_deduction(x, 2026, 1, 0.342%) = $1,500,000",
             "standard_deduction(x, 2026, 2, 0.342%) = $500,000",
             "bo_line(x, 2026, 1, 0.342%) = $0", "bo_line(x, 2026, 2, 0.342%) = $5,130"]);
    let c = cs.case(B, 2, "under the threshold", 2026);
    gross(c, "y", 4, "service", 1200000.0, 0.0);
    gross(c, "y", 4, "retailing", 800000.0, 80000.0);
    c.want(&["taxable_revenue(y, 2026) = $1,920,000",
             "no owes(y, seattle, business_license_tax, 2026)"]);
    let c = gross(cs.case(B, 3, "freight", 2026), "aa", 4, "transporting_freight", 5000000.0,
                  2900000.0);
    c.want(&["owes(aa, seattle, business_license_tax, 2026) = $658"]);
    let c = gross(cs.case(B, 4, "apportioned service income", 2026), "y", 4, "service", 3000000.0,
                  0.0);
    c.want(&["standard_deduction(y, 2026, 1, 0.658%) = $2,000,000"]);
}

/// Write the cases into the directory: the large ones too, if `large`; using the rules by path,
/// from `rule_path`, if given, else by name.
pub fn write_cases(out: &Path, large: bool, rule_path: Option<String>) {
    let config = Config { out: out.to_path_buf(), large, rule_path };
    let mut cs = Cases::default();
    payroll(&mut cs);
    housing(&mut cs);
    business(&mut cs);
    std::fs::create_dir_all(&config.out).expect("could not make the directory");
    for c in &cs.0 {
        c.write(&config).expect("could not write a case");
    }
}

#[allow(dead_code)] // where the tests take this file in, as a module
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(out) = args.get(1) else {
        eprintln!("usage: seattle_cases DIRECTORY [--large] [--rules=PATH]");
        std::process::exit(2);
    };
    write_cases(Path::new(out), args.iter().any(|a| a == "--large"),
                args.iter().find_map(|a| a.strip_prefix("--rules=")).map(String::from));
}
