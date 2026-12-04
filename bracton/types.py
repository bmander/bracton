"""Types on declarations: what each argument and value of a fact, term or judgment may be.

    fact hours(Employer: party, Worker: party, Week: date) = H: number
    fact filing(Employer: party, Worker: party) = Status: one of (:single, :married, :head)
    term rate(Shop: party, Courier: party) = Price: USD
    fact paid(Payer: symbol "who paid it, such as acme") = Kind: one of (:wages "wages or salary", :tips)

A type is optional, and an argument without one may be anything. Types are checked when the
files are read, against every value written down (events, answers, expectations, and the
values written into rules), and when a rule gives a term its value. They are also what an
interface needs to build a form: the words in quotes after a choice say what it means, and the
words after an argument's type say what the argument is, to whoever is asked for it. Neither
changes what the type admits.
"""

from __future__ import annotations

from dataclasses import dataclass, field, replace
from datetime import date
from fractions import Fraction

from .values import Period, Quantity, Span, Symbol, Unit, show

KINDS = {
    "party": "a party",
    "symbol": "a symbol",
    "date": "a date",
    "number": "a number",
    "text": "text in quotes",
    "yes_or_no": "yes or no",
    "amount": "an amount in some unit",
    "period": "a month, a quarter or a span of days, such as 2026-11, 2026-Q3 or 2025-07-01..2026-06-30",
}


@dataclass(frozen=True)
class Type:
    kind: str                       # one of KINDS, or "unit", or "one_of"
    units: tuple = ()               # for "unit": ((Unit, power), ...)
    choices: tuple = ()             # for "one_of": the symbols allowed
    labels: tuple = field(default=(), compare=False)    # for "one_of": what each choice means, or ""
    note: str = field(default="", compare=False)        # what an argument of the type is, in words

    def __str__(self):
        if self.kind == "unit":
            return "/".join(u.name for u, _ in self.units)
        if self.kind == "one_of":
            return "one of (" + ", ".join(":" + c.name for c in self.choices) + ")"
        return self.kind

    def label(self, choice: Symbol) -> str:
        """What a choice means, in words: as the type says, or its name, written as words."""
        if choice in self.choices and self.labels[self.choices.index(choice)]:
            return self.labels[self.choices.index(choice)]
        return choice.name.replace("_", " ")

    def noted(self, note: str) -> "Type":
        return replace(self, note=note)

    def describe(self) -> str:
        if self.kind == "unit":
            return f"an amount in {self}"
        if self.kind == "one_of":
            return "one of " + ", ".join(c.name for c in self.choices)
        return KINDS[self.kind]

    def admits(self, v) -> bool:
        if self.kind in ("party", "symbol"):
            return isinstance(v, Symbol)
        if self.kind == "one_of":
            return v in self.choices
        if self.kind == "date":
            return isinstance(v, date)
        if self.kind == "period":
            return isinstance(v, (Period, Span))
        if self.kind == "number":
            return isinstance(v, Fraction)
        if self.kind == "text":
            return isinstance(v, str)
        if self.kind == "yes_or_no":
            return isinstance(v, bool)
        zero = isinstance(v, Fraction) and v == 0       # the sum of nothing, in any unit
        if self.kind == "amount":
            return zero or isinstance(v, Quantity) and v.unit is not None
        if self.kind == "unit":
            return zero or isinstance(v, Quantity) and v.units == self.units
        raise AssertionError(self.kind)


PARTY = Type("party")


def parse_type(t, units: dict) -> Type:
    """After `Name:`, one of the kinds, a unit (USD, hour, USD/hour), or one of (:a, :b), each
    choice with what it means in quotes after it, if the file says: one of (:a "the first", :b)."""
    kind, text = t.next()
    if kind != "name":
        raise t.error(f"expected a type, found {text!r}")
    if text == "one":
        t.expect("of")
        t.expect("(")
        choices, labels = [], []
        while True:
            choices.append(_symbol(t))
            labels.append(_unquoted(t.next()[1]) if t.peek()[0] == "str" else "")
            if not t.accept(","):
                break
        t.expect(")")
        if len(set(choices)) != len(choices):
            raise t.error("a choice is named twice")
        return Type("one_of", choices=tuple(choices), labels=tuple(labels))
    if text in KINDS:
        return Type(text)
    if text not in units:
        raise t.error(f"{text} is not a type: {', '.join(KINDS)}, a unit, or one of (...)")
    powers = [(units[text], 1)]
    while t.accept("/"):
        kind, below = t.next()
        if kind != "name" or below not in units:
            raise t.error(f"{below!r} is not a unit")
        powers.append((units[below], -1))
    return Type("unit", units=tuple(sorted(powers, key=lambda x: x[0].name)))


def _symbol(t) -> Symbol:
    kind, text = t.next()
    if kind != "sym":
        raise t.error(f"a choice is a symbol, such as :single; found {text!r}")
    return Symbol(text)


def _unquoted(text: str) -> str:
    return text[1:-1].replace('""', '"')


def mismatch(name: str, typ: Type | None, v) -> str | None:
    """Why v cannot be the value of a declared argument, or None if it can."""
    if typ is None or typ.admits(v):
        return None
    return f"{name} is {typ.describe()}, not {show(v)}"


__all__ = ["Type", "PARTY", "KINDS", "parse_type", "mismatch", "Unit"]
