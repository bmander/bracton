"""The values the language computes with. All arithmetic is exact; nothing is a float."""

from __future__ import annotations

from dataclasses import dataclass
from datetime import date, timedelta
from fractions import Fraction
from functools import total_ordering


class ValueProblem(Exception):
    """An operation that makes no sense, such as money times money."""


@total_ordering
@dataclass(frozen=True)
class Money:
    amount: Fraction

    def __lt__(self, other):
        return self.amount < other.amount if isinstance(other, Money) else NotImplemented

    def __str__(self):
        cents = round_half_up(self.amount * 100)
        if Fraction(cents, 100) != self.amount:     # e.g. a rate of $9.375 an hour
            return f"${float(self.amount):,.6f}".rstrip("0")
        sign = "-" if cents < 0 else ""
        return f"{sign}${abs(cents) // 100:,}.{abs(cents) % 100:02d}"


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


def arith(op: str, a, b):
    if a is UNKNOWN or b is UNKNOWN:
        return UNKNOWN
    num_a, num_b = isinstance(a, Fraction), isinstance(b, Fraction)
    mon_a, mon_b = isinstance(a, Money), isinstance(b, Money)
    # The sum of nothing is a plain 0, and may be added to or compared with money.
    if op in "+-":
        if mon_a and num_b and b == 0:
            return a
        if mon_b and num_a and a == 0:
            return b if op == "+" else Money(-b.amount)
    sign = 1 if op == "+" else -1
    if op in "+-":
        if num_a and num_b:
            return a + sign * b
        if mon_a and mon_b:
            return Money(a.amount + sign * b.amount)
        if isinstance(a, date) and num_b and b.denominator == 1:
            return a + timedelta(days=sign * int(b))
        if op == "-" and isinstance(a, date) and isinstance(b, date):
            return Fraction((a - b).days)
    if op == "*":
        if num_a and num_b:
            return a * b
        if mon_a and num_b:
            return Money(a.amount * b)
        if num_a and mon_b:
            return Money(a * b.amount)
    if op == "/":
        divisor = b.amount if mon_b else b if num_b else None
        if divisor == 0:
            raise ValueProblem(f"division by zero: {show(a)} / {show(b)}")
        if num_a and num_b:
            return a / b
        if mon_a and num_b:
            return Money(a.amount / b)
        if mon_a and mon_b:
            return a.amount / b.amount
    raise ValueProblem(f"cannot compute {show(a)} {op} {show(b)}")


def compare(op: str, a, b):
    """True, False, or UNKNOWN."""
    if a is UNKNOWN or b is UNKNOWN:
        return UNKNOWN
    if isinstance(a, Money) and isinstance(b, Fraction) and b == 0:
        b = Money(Fraction(0))
    if isinstance(b, Money) and isinstance(a, Fraction) and a == 0:
        a = Money(Fraction(0))
    if op == "=":
        return a == b
    if op == "!=":
        return a != b
    if type(a) is not type(b) or not isinstance(a, (Fraction, Money, date)):
        raise ValueProblem(f"cannot compare {show(a)} {op} {show(b)}")
    return {"<": a < b, "<=": a <= b, ">": a > b, ">=": a >= b}[op]


def _as_money_pair(a, b):
    if isinstance(a, Money) and isinstance(b, Fraction) and b == 0:
        return a, Money(b)
    if isinstance(b, Money) and isinstance(a, Fraction) and a == 0:
        return Money(a), b
    return a, b


def _max(a, b):
    a, b = _as_money_pair(a, b)
    return a if compare(">=", a, b) else b


def _min(a, b):
    a, b = _as_money_pair(a, b)
    return a if compare("<=", a, b) else b


def _cents(m):
    if isinstance(m, Fraction) and m == 0:
        return Money(m)
    if not isinstance(m, Money):
        raise ValueProblem(f"cents() wants money, not {show(m)}")
    return Money(Fraction(round_half_up(m.amount * 100), 100))


def _dollars(m):
    if isinstance(m, Fraction) and m == 0:
        return Money(m)
    if not isinstance(m, Money):
        raise ValueProblem(f"dollars() wants money, not {show(m)}")
    return Money(Fraction(round_half_up(m.amount)))


def _year(d):
    if not isinstance(d, date):
        raise ValueProblem(f"year() wants a date, not {show(d)}")
    return Fraction(d.year)


def _next_month(d, day):
    """The given day of the month after the date."""
    if not isinstance(d, date) or not isinstance(day, Fraction):
        raise ValueProblem("next_month() wants a date and a day of the month")
    year, month = (d.year + 1, 1) if d.month == 12 else (d.year, d.month + 1)
    return date(year, month, int(day))


def _day(y, m, d):
    try:
        return date(int(y), int(m), int(d))
    except (TypeError, ValueError):
        raise ValueProblem(f"no such day: {show(y)}-{show(m)}-{show(d)}") from None


def _nearest(x, n):
    """x rounded to the nearest multiple of n, halves up."""
    if not isinstance(x, Fraction) or not isinstance(n, Fraction) or n <= 0:
        raise ValueProblem(f"nearest() wants numbers, not {show(x)} and {show(n)}")
    return round_half_up(x / n) * n


def _weekday(d):
    """1 for Monday to 7 for Sunday."""
    if not isinstance(d, date):
        raise ValueProblem(f"weekday() wants a date, not {show(d)}")
    return Fraction(d.isoweekday())


FUNCTIONS = {
    "max": (2, _max),
    "min": (2, _min),
    "cents": (1, _cents),
    "dollars": (1, _dollars),
    "year": (1, _year),
    "next_month": (2, _next_month),
    "day": (3, _day),
    "nearest": (2, _nearest),
    "weekday": (1, _weekday),
}


def call(name: str, args: list):
    if any(a is UNKNOWN for a in args):
        return UNKNOWN
    return FUNCTIONS[name][1](*args)
