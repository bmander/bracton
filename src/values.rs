//! The values the language computes with. All arithmetic is exact; nothing is a float.

use crate::date::Date;
use crate::num::Num;
use crate::text;
use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::ToPrimitive;
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// An operation that makes no sense, such as dollars times dollars, or dollars plus euros.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueProblem(pub String);

impl fmt::Display for ValueProblem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub type VResult = Result<Value, ValueProblem>;

fn problem<T>(text: impl Into<String>) -> Result<T, ValueProblem> {
    Err(ValueProblem(text.into()))
}

/// A unit of account: a currency, a company's scrip, points, hours. Declared, except the US
/// dollar, which `$` writes. Two units are the same if they have the same name.
#[derive(Clone, Debug)]
pub struct Unit {
    pub name: Rc<str>,
    pub gloss: Rc<str>,
    pub minor: Option<u32>,   // decimal places of its least part
    pub written: Rc<str>,     // a sign written before amounts
}

impl Unit {
    pub fn new(name: &str, gloss: &str, minor: Option<u32>, written: &str) -> Unit {
        Unit { name: name.into(), gloss: gloss.into(), minor, written: written.into() }
    }

    pub fn plain(name: &str) -> Unit {
        Unit::new(name, "", None, "")
    }

    pub fn usd() -> Unit {
        Unit::new("USD", "US dollar", Some(2), "$")
    }
}

impl PartialEq for Unit {
    fn eq(&self, o: &Unit) -> bool {
        self.name == o.name
    }
}

impl Eq for Unit {}

impl Hash for Unit {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.name.hash(h)
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.name)
    }
}

pub type Units = Rc<Vec<(Unit, i32)>>;

/// An exact amount in a unit, or in a ratio of units such as dollars per hour. A plain number
/// has no unit and is a Num, not a Qty.
#[derive(Clone, Debug)]
pub struct Qty {
    pub amount: Num,
    pub units: Units, // sorted by name, never empty
}

impl Qty {
    pub fn new(amount: Num, units: Units) -> Qty {
        Qty { amount, units }
    }

    /// The unit, if it is just one.
    pub fn unit(&self) -> Option<&Unit> {
        if self.units.len() == 1 && self.units[0].1 == 1 {
            Some(&self.units[0].0)
        } else {
            None
        }
    }

    pub fn unit_name(&self) -> String {
        unit_name(&self.units)
    }
}

pub fn unit_name(units: &[(Unit, i32)]) -> String {
    let top: Vec<&str> = units.iter().filter(|(_, p)| *p > 0).map(|(u, _)| &*u.name).collect();
    let mut out = if top.is_empty() { "1".to_string() } else { top.join("*") };
    for (u, p) in units {
        if *p < 0 {
            out.push('/');
            out.push_str(&u.name);
        }
    }
    out
}

impl PartialEq for Qty {
    fn eq(&self, o: &Qty) -> bool {
        self.amount == o.amount && self.units == o.units
    }
}

impl fmt::Display for Qty {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let top: Vec<&Unit> = self.units.iter().filter(|(_, p)| *p > 0).map(|(u, _)| u).collect();
        let lead = if top.len() == 1 { Some(top[0]) } else { None };
        let sign = if self.amount.signum() < 0 { "-" } else { "" };
        let number = amount_text(&self.amount.abs(), lead.and_then(|u| u.minor));
        if let Some(lead) = lead {
            if !lead.written.is_empty() {
                let below: String = self.units.iter().filter(|(_, p)| *p < 0)
                    .map(|(u, _)| format!("/{}", u.name)).collect();
                return write!(f, "{}{}{}{}", sign, lead.written, number, below);
            }
        }
        write!(f, "{}{} {}", sign, number, self.unit_name())
    }
}

pub fn money(amount: Num) -> Value {
    Value::Qty(Qty::new(amount, Rc::new(vec![(Unit::usd(), 1)])))
}

pub fn money_in(amount: Num, unit: &Unit) -> Value {
    Value::Qty(Qty::new(amount, Rc::new(vec![(unit.clone(), 1)])))
}

pub fn amount_text(x: &Num, minor: Option<u32>) -> String {
    if let Some(minor) = minor {
        let scaled = x.mul(&Num::pow10(minor));
        if scaled.is_integer() {
            let n = scaled.floor();
            let base = num_traits::pow(BigInt::from(10), minor as usize);
            let (whole, part) = n.div_mod_floor(&base);
            let mut text = text::grouped(&whole.to_string());
            if minor > 0 {
                text.push_str(&format!(".{:0>width$}", part.to_string(), width = minor as usize));
            }
            return text;
        }
    }
    if x.is_integer() {
        return text::grouped(&x.floor().to_string());
    }
    text::fixed6(x.to_f64(), true).trim_end_matches('0').to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PeriodKind {
    Month,
    Quarter,
}

/// A calendar month or quarter: 2026-11, 2026-Q3. Periods of a kind are in order, and adding a
/// number moves that many periods on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Period {
    pub kind: PeriodKind,
    pub year: i64,
    pub n: i64, // 1 to 12, or 1 to 4
}

impl Period {
    pub fn month(year: i32, n: i32) -> Period {
        Period { kind: PeriodKind::Month, year: year as i64, n: n as i64 }
    }

    pub fn quarter(year: i32, n: i32) -> Period {
        Period { kind: PeriodKind::Quarter, year: year as i64, n: n as i64 }
    }

    pub fn per_year(&self) -> i64 {
        if self.kind == PeriodKind::Quarter { 4 } else { 12 }
    }

    pub fn moved(&self, k: i64) -> Period {
        let (y, n) = (self.year * self.per_year() + self.n - 1 + k).div_mod_floor(&self.per_year());
        Period { kind: self.kind, year: y, n: n + 1 }
    }

    pub fn start(&self) -> Result<Date, ValueProblem> {
        let month = if self.kind == PeriodKind::Quarter { (self.n - 1) * 3 + 1 } else { self.n };
        Date::new(self.year, month, 1).map_err(ValueProblem)
    }

    pub fn end(&self) -> Result<Date, ValueProblem> {
        self.moved(1).start()?.plus_days(-1).map_err(ValueProblem)
    }

    pub fn kind_name(&self) -> &'static str {
        if self.kind == PeriodKind::Quarter { "quarter" } else { "month" }
    }
}

impl fmt::Display for Period {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.kind == PeriodKind::Quarter {
            write!(f, "{}-Q{}", self.year, self.n)
        } else {
            write!(f, "{}-{:02}", self.year, self.n)
        }
    }
}

/// A value. Yes and no compare equal to 1 and 0, as they always have.
#[derive(Clone, Debug)]
pub enum Value {
    Bool(bool),
    Num(Num),
    Qty(Qty),
    Date(Date),
    Period(Period),
    Span(Date, Date), // the days from one date to another, both included
    Sym(Rc<str>),
    Text(Rc<str>),
    Unknown, // cannot be computed until an open question is answered
    Any,     // a table row or conclusion that holds for any value of an argument: `_`
}

impl Value {
    pub fn sym(name: &str) -> Value {
        Value::Sym(name.into())
    }

    pub fn text(t: &str) -> Value {
        Value::Text(t.into())
    }

    pub fn int(n: i64) -> Value {
        Value::Num(Num::int(n))
    }

    pub fn is_unknown(&self) -> bool {
        matches!(self, Value::Unknown)
    }

    pub fn is_any(&self) -> bool {
        matches!(self, Value::Any)
    }

    /// Yes itself: not 1, which equals it.
    pub fn is_true(&self) -> bool {
        matches!(self, Value::Bool(true))
    }

    pub fn as_num(&self) -> Option<&Num> {
        if let Value::Num(n) = self { Some(n) } else { None }
    }

    pub fn as_qty(&self) -> Option<&Qty> {
        if let Value::Qty(q) = self { Some(q) } else { None }
    }

    pub fn as_date(&self) -> Option<Date> {
        if let Value::Date(d) = self { Some(*d) } else { None }
    }

    /// A number, or yes and no as 1 and 0: what equality sees.
    fn numeric(&self) -> Option<Num> {
        match self {
            Value::Bool(b) => Some(Num::int(*b as i64)),
            Value::Num(n) => Some(n.clone()),
            _ => None,
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Value::Bool(_) | Value::Num(_) => 0,
            Value::Qty(_) => 1,
            Value::Date(_) => 2,
            Value::Period(_) => 3,
            Value::Span(..) => 4,
            Value::Sym(_) => 5,
            Value::Text(_) => 6,
            Value::Unknown => 7,
            Value::Any => 8,
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, o: &Value) -> bool {
        match (self, o) {
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Num(a), Value::Num(b)) => a == b,
            (Value::Bool(_), Value::Num(_)) | (Value::Num(_), Value::Bool(_)) => self.numeric() == o.numeric(),
            (Value::Qty(a), Value::Qty(b)) => a == b,
            (Value::Date(a), Value::Date(b)) => a == b,
            (Value::Period(a), Value::Period(b)) => a == b,
            (Value::Span(a, b), Value::Span(c, d)) => a == c && b == d,
            (Value::Sym(a), Value::Sym(b)) => a == b,
            (Value::Text(a), Value::Text(b)) => a == b,
            (Value::Unknown, Value::Unknown) | (Value::Any, Value::Any) => true,
            _ => false,
        }
    }
}

impl Eq for Value {}

impl Hash for Value {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.rank().hash(h);
        match self {
            Value::Bool(_) | Value::Num(_) => self.numeric().unwrap().hash(h),
            Value::Qty(q) => {
                q.amount.hash(h);
                for (u, p) in q.units.iter() {
                    u.hash(h);
                    p.hash(h);
                }
            }
            Value::Date(d) => d.hash(h),
            Value::Period(p) => p.hash(h),
            Value::Span(a, b) => {
                a.hash(h);
                b.hash(h);
            }
            Value::Sym(s) | Value::Text(s) => s.hash(h),
            Value::Unknown | Value::Any => {}
        }
    }
}

/// An order for keeping values in sets: any order that agrees with equality.
impl Ord for Value {
    fn cmp(&self, o: &Value) -> Ordering {
        let r = self.rank().cmp(&o.rank());
        if r != Ordering::Equal {
            return r;
        }
        match (self, o) {
            (Value::Qty(a), Value::Qty(b)) => a.amount.cmp(&b.amount).then_with(|| {
                let names = |q: &Qty| q.units.iter().map(|(u, p)| (u.name.clone(), *p)).collect::<Vec<_>>();
                names(a).cmp(&names(b))
            }),
            (Value::Date(a), Value::Date(b)) => a.cmp(b),
            (Value::Period(a), Value::Period(b)) => (a.kind, a.year, a.n).cmp(&(b.kind, b.year, b.n)),
            (Value::Span(a, b), Value::Span(c, d)) => (a, b).cmp(&(c, d)),
            (Value::Sym(a), Value::Sym(b)) | (Value::Text(a), Value::Text(b)) => a.cmp(b),
            (Value::Unknown, Value::Unknown) | (Value::Any, Value::Any) => Ordering::Equal,
            _ => self.numeric().unwrap().cmp(&o.numeric().unwrap()),
        }
    }
}

impl PartialOrd for Value {
    fn partial_cmp(&self, o: &Value) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// A value as `show` writes it, or None where there is none.
pub fn show_opt(v: Option<&Value>) -> String {
    v.map(show).unwrap_or_else(|| "None".into())
}

/// A value as the language writes it.
pub fn show(v: &Value) -> String {
    match v {
        Value::Bool(b) => (if *b { "yes" } else { "no" }).to_string(),
        Value::Num(n) => show_num(n),
        Value::Text(t) => format!("\"{}\"", t),
        _ => py_str(v),
    }
}

pub fn show_num(n: &Num) -> String {
    if n.is_integer() {
        n.to_string()
    } else {
        text::fixed6(n.to_f64(), false).trim_end_matches('0').to_string()
    }
}

/// A value as plain text: a fraction as 9/4, text without its quotes.
pub fn py_str(v: &Value) -> String {
    match v {
        Value::Bool(b) => (if *b { "True" } else { "False" }).to_string(),
        Value::Num(n) => n.to_string(),
        Value::Qty(q) => q.to_string(),
        Value::Date(d) => d.to_string(),
        Value::Period(p) => p.to_string(),
        Value::Span(a, b) => format!("{}..{}", a, b),
        Value::Sym(s) | Value::Text(s) => s.to_string(),
        Value::Unknown => "?".to_string(),
        Value::Any => "_".to_string(),
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&py_str(self))
    }
}

fn combine(a: &Value, b: &Value, sign: i32) -> Vec<(Unit, i32)> {
    let mut powers: Vec<(Unit, i32)> = Vec::new();
    for (q, k) in [(a, 1), (b, sign)] {
        if let Value::Qty(q) = q {
            for (u, p) in q.units.iter() {
                match powers.iter_mut().find(|(x, _)| x == u) {
                    Some(entry) => entry.1 += k * p,
                    None => powers.push((u.clone(), k * p)),
                }
            }
        }
    }
    let mut out: Vec<(Unit, i32)> = powers.into_iter().filter(|(_, p)| *p != 0).collect();
    out.sort_by(|x, y| x.0.name.cmp(&y.0.name));
    out
}

fn with_units(amount: Num, units: Vec<(Unit, i32)>, a: &Value, b: &Value, op: &str) -> VResult {
    if units.is_empty() {
        return Ok(Value::Num(amount));
    }
    if units.iter().any(|(_, p)| p.abs() > 1) {
        return problem(format!("cannot compute {} {} {}: a unit times itself means nothing", show(a), op, show(b)));
    }
    Ok(Value::Qty(Qty::new(amount, Rc::new(units))))
}

/// The sum of nothing is a plain 0, which stands for nothing of any unit.
pub fn zero_as(x: &Value, other: &Value) -> Value {
    if let (Value::Num(n), Value::Qty(q)) = (x, other) {
        if n.is_zero() {
            return Value::Qty(Qty::new(Num::zero(), q.units.clone()));
        }
    }
    x.clone()
}

pub fn arith(op: &str, a: &Value, b: &Value) -> VResult {
    if a.is_unknown() || b.is_unknown() {
        return Ok(Value::Unknown);
    }
    let (a, b) = if op == "+" || op == "-" { (zero_as(a, b), zero_as(b, a)) } else { (a.clone(), b.clone()) };
    let sign: i64 = if op == "+" { 1 } else { -1 };
    if op == "+" || op == "-" {
        match (&a, &b) {
            (Value::Num(x), Value::Num(y)) => return Ok(Value::Num(if sign == 1 { x.add(y) } else { x.sub(y) })),
            (Value::Qty(x), Value::Qty(y)) => {
                if x.units != y.units {
                    return problem(format!("cannot compute {} {} {}: {} and {} are different units",
                        show(&a), op, show(&b), x.unit_name(), y.unit_name()));
                }
                let amount = if sign == 1 { x.amount.add(&y.amount) } else { x.amount.sub(&y.amount) };
                return Ok(Value::Qty(Qty::new(amount, x.units.clone())));
            }
            (Value::Date(d), Value::Num(n)) if n.is_integer() => {
                let days = n.to_i64().unwrap_or(i64::MAX / 4);
                return d.plus_days(sign * days).map(Value::Date).map_err(ValueProblem);
            }
            (Value::Period(p), Value::Num(n)) if n.is_integer() => {
                return Ok(Value::Period(p.moved(sign * n.to_i64().unwrap_or(0))));
            }
            (Value::Period(p), Value::Period(q)) if op == "-" && p.kind == q.kind => {
                return Ok(Value::int((p.year - q.year) * p.per_year() + p.n - q.n));
            }
            (Value::Date(x), Value::Date(y)) if op == "-" => {
                return Ok(Value::int((x.days() - y.days()) as i64));
            }
            _ => {}
        }
    }
    if op == "*" || op == "/" {
        let amount = |v: &Value| match v {
            Value::Num(n) => Some(n.clone()),
            Value::Qty(q) => Some(q.amount.clone()),
            _ => None,
        };
        if let (Some(x), Some(y)) = (amount(&a), amount(&b)) {
            if op == "/" && y.is_zero() {
                return problem(format!("division by zero: {} / {}", show(&a), show(&b)));
            }
            let n = if op == "*" { x.mul(&y) } else { x.div(&y) };
            return with_units(n, combine(&a, &b, if op == "*" { 1 } else { -1 }), &a, &b, op);
        }
    }
    problem(format!("cannot compute {} {} {}", show(&a), op, show(&b)))
}

/// True, false, or not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tri {
    True,
    False,
    Unknown,
}

impl Tri {
    pub fn of(b: bool) -> Tri {
        if b { Tri::True } else { Tri::False }
    }
}

pub fn compare(op: &str, a: &Value, b: &Value) -> Result<Tri, ValueProblem> {
    if a.is_unknown() || b.is_unknown() {
        return Ok(Tri::Unknown);
    }
    let (a, b) = (zero_as(a, b), zero_as(b, a));
    if op == "=" {
        return Ok(Tri::of(a == b));
    }
    if op == "!=" {
        return Ok(Tri::of(a != b));
    }
    let order = match (&a, &b) {
        (Value::Qty(x), Value::Qty(y)) => {
            if x.units != y.units {
                return problem(format!("cannot compare {} {} {}: {} and {} are different units",
                    show(&a), op, show(&b), x.unit_name(), y.unit_name()));
            }
            x.amount.cmp(&y.amount)
        }
        (Value::Period(x), Value::Period(y)) => {
            if x.kind != y.kind {
                return problem(format!("cannot compare {} {} {}: a {} and a {}",
                    show(&a), op, show(&b), x.kind_name(), y.kind_name()));
            }
            (x.year, x.n).cmp(&(y.year, y.n))
        }
        (Value::Num(x), Value::Num(y)) => x.cmp(y),
        (Value::Date(x), Value::Date(y)) => x.cmp(y),
        _ => return problem(format!("cannot compare {} {} {}", show(&a), op, show(&b))),
    };
    Ok(Tri::of(match op {
        "<" => order == Ordering::Less,
        "<=" => order != Ordering::Greater,
        ">" => order == Ordering::Greater,
        ">=" => order != Ordering::Less,
        _ => unreachable!("not a comparison: {}", op),
    }))
}

/// Whether a = b, an unknown on either side not being so.
pub fn same(a: &Value, b: &Value) -> bool {
    matches!(compare("=", a, b), Ok(Tri::True))
}

fn round_half_up(x: &Num) -> BigInt {
    let twice = x.mul(&Num::int(2)).add(&Num::int(1));
    twice.floor().div_floor(&BigInt::from(2))
}

fn is_zero_num(v: &Value) -> bool {
    matches!(v, Value::Num(n) if n.is_zero())
}

fn round_to(m: &Value, places: u32, what: &str) -> VResult {
    if is_zero_num(m) {
        return Ok(money(Num::zero())); // the sum of nothing, in dollars as it always was
    }
    match m {
        Value::Qty(q) if q.unit().is_some() => {
            let scale = Num::pow10(places);
            let n = Num::from_bigint(round_half_up(&q.amount.mul(&scale))).div(&scale);
            Ok(Value::Qty(Qty::new(n, q.units.clone())))
        }
        _ => problem(format!("{}() wants an amount in one unit, not {}", what, show(m))),
    }
}

fn minor(m: &Value) -> VResult {
    if let Value::Qty(q) = m {
        if let Some(u) = q.unit() {
            if u.minor.is_none() {
                return problem(format!("minor(): {} has no least part declared", u.name));
            }
        }
    }
    if is_zero_num(m) {
        return Ok(m.clone());
    }
    let places = match m {
        Value::Qty(q) => q.unit().and_then(|u| u.minor).unwrap_or(0),
        _ => 0,
    };
    round_to(m, places, "minor")
}

fn want_date(d: &Value, what: &str) -> Result<Date, ValueProblem> {
    match d {
        Value::Date(d) => Ok(*d),
        _ => problem(format!("{}() wants a date, not {}", what, show(d))),
    }
}

pub fn month_of(d: Date) -> Period {
    Period { kind: PeriodKind::Month, year: d.year() as i64, n: d.month() as i64 }
}

pub fn quarter_of(d: Date) -> Period {
    Period { kind: PeriodKind::Quarter, year: d.year() as i64, n: (d.month() as i64 - 1) / 3 + 1 }
}

/// The first and last days of a month, a quarter or a span.
pub fn bounds(p: &Value, what: &str) -> Result<(Date, Date), ValueProblem> {
    match p {
        Value::Period(p) => Ok((p.start()?, p.end()?)),
        Value::Span(a, b) => Ok((*a, *b)),
        _ => problem(format!("{}() wants a month, a quarter or a span of days, not {}", what, show(p))),
    }
}

fn whole_number(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(*b as i64),
        Value::Num(n) => n.trunc_i64(),
        Value::Text(t) => {
            let t = text::strip(t).replace('_', "");
            t.parse::<i64>().ok()
        }
        _ => None,
    }
}

fn integer(v: &Value) -> Option<i64> {
    match v {
        Value::Num(n) if n.is_integer() => n.to_i64(),
        _ => None,
    }
}

/// x rounded to a multiple of n: the nearest (half up), the one at or below, or the one at or above.
fn nearest_or_floor(x: &Value, n: &Value, name: &str, how: Rounding) -> VResult {
    let ratio = match n {
        Value::Num(_) | Value::Qty(_) => Some(arith("/", x, n)?),
        _ => None,
    };
    let zero = zero_as(&Value::int(0), n);
    let bad = match &ratio {
        Some(Value::Num(_)) => compare("<=", n, &zero)? != Tri::False,
        _ => true,
    };
    if bad {
        return problem(format!("{}() wants two amounts in the same unit, not {} and {}", name, show(x), show(n)));
    }
    let r = ratio.unwrap();
    let r = r.as_num().unwrap();
    let k = match how {
        Rounding::Nearest => round_half_up(r),
        Rounding::Down => r.floor(),
        Rounding::Up => -r.neg().floor(),
    };
    arith("*", &Value::Num(Num::from_bigint(k)), n)
}

#[derive(Clone, Copy)]
enum Rounding {
    Nearest,
    Down,
    Up,
}

pub const FUNCTIONS: &[(&str, usize)] = &[
    ("max", 2), ("min", 2), ("cents", 1), ("dollars", 1), ("whole", 1), ("minor", 1),
    ("unit_of", 1), ("year", 1), ("next_month", 2), ("month", 1), ("month_end", 1),
    ("add_months", 2), ("quarter_start", 1), ("quarter_end", 1), ("quarter_of", 1),
    ("month_of", 1), ("start", 1), ("end", 1), ("day", 3), ("nearest", 2), ("floor", 2),
    ("ceiling", 2),    ("weekday", 1), ("span", 2), ("days", 1), ("overlap", 2), ("calendar_year", 1),
];

pub fn function_arity(name: &str) -> Option<usize> {
    FUNCTIONS.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
}

fn date_value(r: Result<Date, String>) -> VResult {
    r.map(Value::Date).map_err(ValueProblem)
}

pub fn call(name: &str, args: &[Value]) -> VResult {
    if args.iter().any(|a| a.is_unknown()) {
        return Ok(Value::Unknown);
    }
    let a = &args[0];
    match name {
        "max" | "min" => {
            let (x, y) = (zero_as(a, &args[1]), zero_as(&args[1], a));
            let first = compare(if name == "max" { ">=" } else { "<=" }, &x, &y)? != Tri::False;
            Ok(if first { x } else { y })
        }
        "cents" => round_to(a, 2, "cents"),
        "dollars" | "whole" => round_to(a, 0, "whole"),
        "minor" => minor(a),
        "unit_of" => match a {
            Value::Qty(q) => Ok(Value::sym(&q.unit_name())),
            Value::Num(_) => Ok(Value::sym("number")),
            _ => problem(format!("unit_of() wants an amount, not {}", show(a))),
        },
        "year" => Ok(Value::int(want_date(a, "year")?.year() as i64)),
        "next_month" => {
            let (Value::Date(d), Value::Num(day)) = (a, &args[1]) else {
                return problem("next_month() wants a date and a day of the month");
            };
            let p = month_of(*d).moved(1);
            date_value(Date::new(p.year, p.n, day.trunc_i64().unwrap_or(0)))
        }
        "month" => Ok(Value::int(want_date(a, "month")?.month() as i64)),
        "month_end" => Ok(Value::Date(month_of(want_date(a, "month_end")?).end()?)),
        "add_months" => {
            let d = want_date(a, "add_months")?;
            let Some(n) = integer(&args[1]) else {
                return problem(format!("add_months() wants a whole number of months, not {}", show(&args[1])));
            };
            let p = month_of(d).moved(n);
            let last = p.end()?.day();
            date_value(Date::new(p.year, p.n, d.day().min(last) as i64))
        }
        "quarter_start" => Ok(Value::Date(quarter_of(want_date(a, "quarter_start")?).start()?)),
        "quarter_end" => Ok(Value::Date(quarter_of(want_date(a, "quarter_end")?).end()?)),
        "quarter_of" => Ok(Value::Period(quarter_of(want_date(a, "quarter_of")?))),
        "month_of" => Ok(Value::Period(month_of(want_date(a, "month_of")?))),
        "start" => Ok(Value::Date(bounds(a, "start")?.0)),
        "end" => Ok(Value::Date(bounds(a, "end")?.1)),
        "day" => {
            let parts: Vec<Option<i64>> = args.iter().map(whole_number).collect();
            let fail = || ValueProblem(format!("no such day: {}-{}-{}", show(&args[0]), show(&args[1]), show(&args[2])));
            match (parts[0], parts[1], parts[2]) {
                (Some(y), Some(m), Some(d)) => Date::new(y, m, d).map(Value::Date).map_err(|_| fail()),
                _ => Err(fail()),
            }
        }
        "nearest" => nearest_or_floor(a, &args[1], "nearest", Rounding::Nearest),
        "floor" => nearest_or_floor(a, &args[1], "floor", Rounding::Down),
        "ceiling" => nearest_or_floor(a, &args[1], "ceiling", Rounding::Up),
        "weekday" => Ok(Value::int(want_date(a, "weekday")?.isoweekday() as i64)),
        "span" => {
            let (x, y) = (want_date(a, "span")?, want_date(&args[1], "span")?);
            if y < x {
                return problem(format!("a span cannot end, on {}, before it starts, on {}", y, x));
            }
            Ok(Value::Span(x, y))
        }
        "days" => {
            let (s, e) = bounds(a, "days")?;
            Ok(Value::int((e.days() - s.days() + 1) as i64))
        }
        "overlap" => {
            let (s1, e1) = bounds(a, "overlap")?;
            let (s2, e2) = bounds(&args[1], "overlap")?;
            let (first, last) = (s1.max(s2), e1.min(e2));
            Ok(Value::int(((last.days() - first.days() + 1) as i64).max(0)))
        }
        "calendar_year" => {
            let Some(y) = integer(a) else {
                return problem(format!("calendar_year() wants a year, not {}", show(a)));
            };
            let first = Date::new(y, 1, 1).map_err(ValueProblem)?;
            let last = Date::new(y, 12, 31).map_err(ValueProblem)?;
            Ok(Value::Span(first, last))
        }
        _ => problem(format!("no function {}", name)),
    }
}

/// The value of a span's or period's argument as a number, for messages.
pub fn to_usize(n: &Num) -> Option<usize> {
    n.to_i64().and_then(|x| x.to_usize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd(text: &str) -> Value {
        money(Num::parse(text).unwrap())
    }

    #[test]
    fn display() {
        let yen = Unit::new("JPY", "", Some(0), "");
        let euro = Unit::new("EUR", "", Some(2), "€");
        assert_eq!(show(&money_in(Num::int(800), &yen)), "800 JPY");
        assert_eq!(show(&money_in(Num::ratio(147050, 100), &euro)), "€1,470.50");
        assert_eq!(show(&usd("-5")), "-$5.00");
        let hour = Unit::plain("hour");
        assert_eq!(show(&arith("/", &usd("30"), &money_in(Num::int(1), &hour)).unwrap()), "$30.00/hour");
        assert_eq!(show(&money(Num::ratio(75, 8))), "$9.375");
        assert_eq!(show(&Value::Num(Num::ratio(9, 4))), "2.25");
        assert_eq!(show(&Value::Num(Num::ratio(1, 3))), "0.333333");
    }

    #[test]
    fn functions() {
        assert_eq!(call("floor", &[usd("1249.99"), usd("50")]).unwrap(), usd("1200"));
        assert_eq!(call("floor", &[usd("-1"), usd("50")]).unwrap(), usd("-50"));
        assert_eq!(call("ceiling", &[usd("49000.01"), usd("1000")]).unwrap(), usd("50000"));
        assert_eq!(call("ceiling", &[usd("49000"), usd("1000")]).unwrap(), usd("49000"));
        assert_eq!(call("ceiling", &[usd("-1"), usd("50")]).unwrap(), usd("0"));
        assert_eq!(call("cents", &[money(Num::ratio(1, 200))]).unwrap(), usd("0.01"));
        assert!(Value::Bool(true) == Value::int(1));
    }
}
