"""The values the language computes with. All arithmetic is exact; nothing is a float."""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import date, timedelta
from fractions import Fraction
from functools import total_ordering


class ValueProblem(Exception):
    """An operation that makes no sense, such as dollars times dollars, or dollars plus euros."""


@dataclass(frozen=True)
class Unit:
    """A unit of account: a currency, a company's scrip, points, hours. Declared, except the
    US dollar, which `$` writes. Two units are the same if they have the same name."""
    name: str
    gloss: str = field(default="", compare=False)
    minor: int | None = field(default=None, compare=False)     # decimal places of its least part
    written: str = field(default="", compare=False)            # a sign written before amounts

    def __str__(self):
        return self.name


USD = Unit("USD", "US dollar", 2, "$")


@total_ordering
@dataclass(frozen=True)
class Quantity:
    """An exact amount in a unit, or in a ratio of units such as dollars per hour. A plain
    number has no unit and is a Fraction, not a Quantity."""
    amount: Fraction
    units: tuple = ((USD, 1),)          # ((Unit, power), ...), sorted by name, never empty

    def __lt__(self, other):
        if isinstance(other, Quantity) and other.units == self.units:
            return self.amount < other.amount
        return NotImplemented

    @property
    def unit(self) -> Unit | None:
        """The unit, if it is just one."""
        return self.units[0][0] if len(self.units) == 1 and self.units[0][1] == 1 else None

    def unit_name(self) -> str:
        top = "*".join(u.name for u, p in self.units if p > 0) or "1"
        below = [u.name for u, p in self.units if p < 0]
        return top + "".join("/" + b for b in below)

    def __str__(self):
        top = [u for u, p in self.units if p > 0]
        lead = top[0] if len(top) == 1 else None
        sign = "-" if self.amount < 0 else ""
        number = amount_text(abs(self.amount), lead.minor if lead else None)
        if lead and lead.written:
            below = "".join("/" + u.name for u, p in self.units if p < 0)
            return f"{sign}{lead.written}{number}{below}"
        return f"{sign}{number} {self.unit_name()}"


def Money(amount, unit: Unit = USD) -> Quantity:
    return Quantity(Fraction(amount), ((unit, 1),))


def amount_text(x: Fraction, minor: int | None) -> str:
    if minor is not None and (x * 10 ** minor).denominator == 1:
        whole, part = divmod(int(x * 10 ** minor), 10 ** minor)
        return f"{whole:,}" + (f".{part:0{minor}d}" if minor else "")
    if x.denominator == 1:
        return f"{x.numerator:,}"
    return f"{float(x):,.6f}".rstrip("0")       # e.g. a rate of $9.375 an hour


@total_ordering
@dataclass(frozen=True)
class Period:
    """A calendar month or quarter: 2026-11, 2026-Q3. Periods of a kind are in order, and adding
    a number moves that many periods on."""
    kind: str                   # "month" or "quarter"
    year: int
    n: int                      # 1 to 12, or 1 to 4

    def __str__(self):
        return f"{self.year}-Q{self.n}" if self.kind == "quarter" else f"{self.year}-{self.n:02d}"

    def __lt__(self, other):
        if isinstance(other, Period) and other.kind == self.kind:
            return (self.year, self.n) < (other.year, other.n)
        return NotImplemented

    @property
    def per_year(self):
        return 4 if self.kind == "quarter" else 12

    def moved(self, k: int) -> "Period":
        y, n = divmod(self.year * self.per_year + self.n - 1 + k, self.per_year)
        return Period(self.kind, y, n + 1)

    def start(self) -> date:
        return date(self.year, (self.n - 1) * 3 + 1 if self.kind == "quarter" else self.n, 1)

    def end(self) -> date:
        return self.moved(1).start() - timedelta(days=1)


@dataclass(frozen=True)
class Span:
    """The days from one date to another, both included: a fiscal year, 2025-07-01..2026-06-30."""
    first: date
    last: date

    def __str__(self):
        return f"{self.first}..{self.last}"

    def start(self) -> date:
        return self.first

    def end(self) -> date:
        return self.last


@dataclass(frozen=True)
class Symbol:
    name: str

    def __str__(self):
        return self.name


class _Unknown:
    """A value that cannot be computed until an open question is answered."""

    def __repr__(self):
        return "?"


UNKNOWN = _Unknown()


class _Any:
    """A table row or conclusion that holds for any value of an argument: `_`."""

    def __repr__(self):
        return "_"

    __str__ = __repr__


ANY = _Any()


def round_half_up(x: Fraction) -> int:
    return (x * 2 + 1).__floor__() // 2


def show(v) -> str:
    if isinstance(v, bool):
        return "yes" if v else "no"
    if isinstance(v, Fraction):
        if v.denominator == 1:
            return str(v.numerator)
        return f"{float(v):.6f}".rstrip("0")
    if isinstance(v, str):
        return f'"{v}"'
    return str(v)


def combine(a: Quantity | Fraction, b: Quantity | Fraction, sign: int):
    """The units of a * b (sign 1) or a / b (sign -1)."""
    powers: dict = {}
    for q, k in ((a, 1), (b, sign)):
        for u, p in getattr(q, "units", ()):
            powers[u] = powers.get(u, 0) + k * p
    return tuple(sorted(((u, p) for u, p in powers.items() if p), key=lambda x: x[0].name))


def with_units(amount: Fraction, units: tuple, a, b, op):
    if not units:
        return amount
    if any(abs(p) > 1 for _, p in units):
        raise ValueProblem(f"cannot compute {show(a)} {op} {show(b)}: "
                           "a unit times itself means nothing")
    return Quantity(amount, units)


def _zero_as(x, other):
    """The sum of nothing is a plain 0, which stands for nothing of any unit."""
    if isinstance(x, Fraction) and x == 0 and isinstance(other, Quantity):
        return Quantity(Fraction(0), other.units)
    return x


def arith(op: str, a, b):
    if a is UNKNOWN or b is UNKNOWN:
        return UNKNOWN
    if op in "+-":
        a, b = _zero_as(a, b), _zero_as(b, a)
    num_a, num_b = isinstance(a, Fraction), isinstance(b, Fraction)
    q_a, q_b = isinstance(a, Quantity), isinstance(b, Quantity)
    sign = 1 if op == "+" else -1
    if op in "+-":
        if num_a and num_b:
            return a + sign * b
        if q_a and q_b:
            if a.units != b.units:
                raise ValueProblem(f"cannot compute {show(a)} {op} {show(b)}: "
                                   f"{a.unit_name()} and {b.unit_name()} are different units")
            return Quantity(a.amount + sign * b.amount, a.units)
        if isinstance(a, date) and num_b and b.denominator == 1:
            return a + timedelta(days=sign * int(b))
        if isinstance(a, Period) and num_b and b.denominator == 1:
            return a.moved(sign * int(b))
        if op == "-" and isinstance(a, Period) and isinstance(b, Period) and a.kind == b.kind:
            return Fraction((a.year - b.year) * a.per_year + a.n - b.n)
        if op == "-" and isinstance(a, date) and isinstance(b, date):
            return Fraction((a - b).days)
    if op in "*/" and (num_a or q_a) and (num_b or q_b):
        x, y = (a.amount if q_a else a), (b.amount if q_b else b)
        if op == "/" and y == 0:
            raise ValueProblem(f"division by zero: {show(a)} / {show(b)}")
        return with_units(x * y if op == "*" else x / y, combine(a, b, 1 if op == "*" else -1),
                          a, b, op)
    raise ValueProblem(f"cannot compute {show(a)} {op} {show(b)}")


def compare(op: str, a, b):
    """True, False, or UNKNOWN."""
    if a is UNKNOWN or b is UNKNOWN:
        return UNKNOWN
    a, b = _zero_as(a, b), _zero_as(b, a)
    if op == "=":
        return a == b
    if op == "!=":
        return a != b
    if isinstance(a, Quantity) and isinstance(b, Quantity) and a.units != b.units:
        raise ValueProblem(f"cannot compare {show(a)} {op} {show(b)}: "
                           f"{a.unit_name()} and {b.unit_name()} are different units")
    if isinstance(a, Period) and isinstance(b, Period) and a.kind != b.kind:
        raise ValueProblem(f"cannot compare {show(a)} {op} {show(b)}: a {a.kind} and a {b.kind}")
    if type(a) is not type(b) or not isinstance(a, (Fraction, Quantity, date, Period)):
        raise ValueProblem(f"cannot compare {show(a)} {op} {show(b)}")
    return {"<": a < b, "<=": a <= b, ">": a > b, ">=": a >= b}[op]


def _max(a, b):
    a, b = _zero_as(a, b), _zero_as(b, a)
    return a if compare(">=", a, b) else b


def _min(a, b):
    a, b = _zero_as(a, b), _zero_as(b, a)
    return a if compare("<=", a, b) else b


def _round_to(m, places, what):
    if isinstance(m, Fraction) and m == 0:
        return Money(0)                 # the sum of nothing, in dollars as it always was
    if not isinstance(m, Quantity) or m.unit is None:
        raise ValueProblem(f"{what}() wants an amount in one unit, not {show(m)}")
    scale = 10 ** places
    return Quantity(Fraction(round_half_up(m.amount * scale), scale), m.units)


def _cents(m):
    """To the hundredth of the unit."""
    return _round_to(m, 2, "cents")


def _whole(m):
    """To a whole unit."""
    return _round_to(m, 0, "whole")


def _minor(m):
    """To the least part of the unit: a cent, a whole yen, a thousandth of a dinar."""
    if isinstance(m, Quantity) and m.unit is not None and m.unit.minor is None:
        raise ValueProblem(f"minor(): {m.unit.name} has no least part declared")
    if isinstance(m, Fraction) and m == 0:
        return m
    return _round_to(m, m.unit.minor if isinstance(m, Quantity) and m.unit else 0, "minor")


def _unit_of(x):
    if isinstance(x, Quantity):
        return Symbol(x.unit_name())
    if isinstance(x, Fraction):
        return Symbol("number")
    raise ValueProblem(f"unit_of() wants an amount, not {show(x)}")


def _date(d, what):
    if not isinstance(d, date):
        raise ValueProblem(f"{what}() wants a date, not {show(d)}")
    return d


def _year(d):
    return Fraction(_date(d, "year").year)


def _next_month(d, day):
    """The given day of the month after the date."""
    if not isinstance(d, date) or not isinstance(day, Fraction):
        raise ValueProblem("next_month() wants a date and a day of the month")
    p = _month_of(d).moved(1)
    return date(p.year, p.n, int(day))


def _month(d):
    """1 for January to 12 for December."""
    return Fraction(_date(d, "month").month)


def _month_end(d):
    """The last day of the date's month."""
    return _month_of(_date(d, "month_end")).end()


def _add_months(d, n):
    """The same day n months on, or the month's last day if it has no such day."""
    d = _date(d, "add_months")
    if not isinstance(n, Fraction) or n.denominator != 1:
        raise ValueProblem(f"add_months() wants a whole number of months, not {show(n)}")
    p = _month_of(d).moved(int(n))
    return date(p.year, p.n, min(d.day, p.end().day))


def _quarter_start(d):
    return _quarter_of(_date(d, "quarter_start")).start()


def _quarter_end(d):
    return _quarter_of(_date(d, "quarter_end")).end()


def _quarter_of(d):
    d = _date(d, "quarter_of")
    return Period("quarter", d.year, (d.month - 1) // 3 + 1)


def _month_of(d):
    d = _date(d, "month_of")
    return Period("month", d.year, d.month)


def _period(p, what):
    if not isinstance(p, (Period, Span)):
        raise ValueProblem(f"{what}() wants a month, a quarter or a span of days, not {show(p)}")
    return p


def _span(a, b):
    """The days from a to b, both included."""
    a, b = _date(a, "span"), _date(b, "span")
    if b < a:
        raise ValueProblem(f"a span cannot end, on {b}, before it starts, on {a}")
    return Span(a, b)


def _days(p):
    """How many days a period has."""
    p = _period(p, "days")
    return Fraction((p.end() - p.start()).days + 1)


def _overlap(p, q):
    """How many days two periods have in common."""
    p, q = _period(p, "overlap"), _period(q, "overlap")
    first, last = max(p.start(), q.start()), min(p.end(), q.end())
    return Fraction(max(0, (last - first).days + 1))


def _calendar_year(y):
    """The calendar year, January 1 to December 31, as a span."""
    if not isinstance(y, Fraction) or y.denominator != 1:
        raise ValueProblem(f"calendar_year() wants a year, not {show(y)}")
    return Span(date(int(y), 1, 1), date(int(y), 12, 31))


def _day(y, m, d):
    try:
        return date(int(y), int(m), int(d))
    except (TypeError, ValueError):
        raise ValueProblem(f"no such day: {show(y)}-{show(m)}-{show(d)}") from None


def _nearest(x, n):
    """x rounded to the nearest multiple of n, halves up."""
    ratio = arith("/", x, n) if isinstance(n, (Fraction, Quantity)) else None
    if not isinstance(ratio, Fraction) or compare("<=", n, _zero_as(Fraction(0), n)):
        raise ValueProblem(f"nearest() wants two amounts in the same unit, not {show(x)} and {show(n)}")
    return arith("*", Fraction(round_half_up(ratio)), n)


def _floor(x, n):
    """x rounded down to a multiple of n."""
    ratio = arith("/", x, n) if isinstance(n, (Fraction, Quantity)) else None
    if not isinstance(ratio, Fraction) or compare("<=", n, _zero_as(Fraction(0), n)):
        raise ValueProblem(f"floor() wants two amounts in the same unit, not {show(x)} and {show(n)}")
    return arith("*", Fraction(ratio.__floor__()), n)


def _weekday(d):
    """1 for Monday to 7 for Sunday."""
    return Fraction(_date(d, "weekday").isoweekday())


FUNCTIONS = {
    "max": (2, _max),
    "min": (2, _min),
    "cents": (1, _cents),
    "dollars": (1, _whole),
    "whole": (1, _whole),
    "minor": (1, _minor),
    "unit_of": (1, _unit_of),
    "year": (1, _year),
    "next_month": (2, _next_month),
    "month": (1, _month),
    "month_end": (1, _month_end),
    "add_months": (2, _add_months),
    "quarter_start": (1, _quarter_start),
    "quarter_end": (1, _quarter_end),
    "quarter_of": (1, _quarter_of),
    "month_of": (1, _month_of),
    "start": (1, lambda p: _period(p, "start").start()),
    "end": (1, lambda p: _period(p, "end").end()),
    "day": (3, _day),
    "nearest": (2, _nearest),
    "floor": (2, _floor),
    "weekday": (1, _weekday),
    "span": (2, _span),
    "days": (1, _days),
    "overlap": (2, _overlap),
    "calendar_year": (1, _calendar_year),
}


def call(name: str, args: list):
    if any(a is UNKNOWN for a in args):
        return UNKNOWN
    return FUNCTIONS[name][1](*args)
