"""The language: syntax tree, parser, and the checks made before anything is run.

A file is a sequence of blocks. A block starts at the left margin with a keyword, and
its indented lines belong to it. `#` starts a comment.
"""

from __future__ import annotations

import csv
import re
from dataclasses import dataclass, field
from urllib.parse import quote
from datetime import date
from fractions import Fraction
from pathlib import Path

from . import names, project
from .where import Where
from .types import PARTY, Type, mismatch, parse_type
import unicodedata

from .values import ANY, FUNCTIONS, USD, Period, Quantity, Span, Symbol, Unit, ValueProblem, arith, call, show


class LangError(Exception):
    """LangError(where, text), or LangError(text) of nowhere in particular. It reads
    `where: text`, and keeps both."""

    def __init__(self, *said):
        *where, text = said
        self.where = where[0] if where and isinstance(where[0], Where) else None
        self.text = text if self.where else ": ".join(map(str, said))
        super().__init__(": ".join(map(str, said)))


# ---------------------------------------------------------------- syntax tree

@dataclass(frozen=True)
class Var:
    name: str


@dataclass(frozen=True)
class Wild:
    pass


@dataclass(frozen=True)
class Lit:
    value: object


IMPLICIT = Lit(True)        # the value of an atom written without one; compared by identity


@dataclass(frozen=True)
class Unencoded:
    """There is law here that nobody has written down yet."""


@dataclass(frozen=True)
class Bin:
    op: str
    left: object
    right: object


@dataclass(frozen=True)
class Call:
    fn: str
    args: tuple


@dataclass(frozen=True)
class Atom:
    """p(args) = value. Written without a value: yes, or, as a premise about something that
    has values, that it has one (IMPLICIT, replaced once the program is known)."""
    pred: str
    args: tuple
    value: object = IMPLICIT


@dataclass(frozen=True)
class Sum:
    """An aggregate over every match: sum (0 of nothing), min, max, count, or latest by an
    expression. But for sum and count, there must be something to take it of."""
    atom: Atom
    where: tuple = ()
    kind: str = "sum"
    by: object = None


@dataclass(frozen=True)
class Not:
    atom: Atom
    where: tuple = ()           # with conditions, unbound variables are the negation's own


@dataclass(frozen=True)
class Judged:
    atom: Atom
    wanted: bool


@dataclass(frozen=True)
class Cmp:
    op: str
    left: object
    right: object


@dataclass(frozen=True)
class Either:
    """Conditions joined by `or`: it holds if any of them does."""
    options: tuple


@dataclass(frozen=True)
class Both:
    """Conditions joined by `and`: it holds if all of them do."""
    parts: tuple


@dataclass(frozen=True)
class Lookup:
    """A term's value, read in an expression: `$28 * gnp_factor(1990, Y)`. Where the term has no
    value for those arguments, the comparison it is in does not hold."""
    pred: str
    args: tuple


@dataclass
class FactDecl:
    atom: Atom
    gloss: str
    attesters: tuple            # patterns; who is competent to say it happened
    where: str
    types: tuple = ()           # a Type or None for each argument
    value_type: object = None
    asks: str = ""              # how to ask for it, in words, with {Arg} where an argument goes
    asks_none: str = ""         # and what answering none means, in words, where it means something


@dataclass
class TermDecl:
    """A word the rules use and leave to contracts, or to other rules, to fill in."""
    atom: Atom
    gloss: str
    where: str
    types: tuple = ()           # a Type or None for each argument
    value_type: object = None
    over: int | None = None     # the argument over which it may rest on itself, at earlier values
    given: bool = False         # worked out for whatever arguments it is read with: see infer_demand
    stub: bool = False          # law not encoded yet: no rule concludes it; a ledger may assume it
    asks: str = ""              # for a stub: how to ask for it, as a fact's `asks` says
    asks_none: str = ""


@dataclass
class JudgmentDecl:
    atom: Atom
    question: str
    answered_by: object
    open_to: object
    settled_by: object
    where: str
    types: tuple = ()           # a Type or None for each argument
    value_type: object = None

    @property
    def asks_value(self) -> bool:
        """Answered with a value, not yes or no."""
        return isinstance(self.atom.value, Var)


@dataclass
class Cite:
    """Words a rule takes from the text it encodes, and the place they are found."""
    place: str                  # as a label is written: 3102(f)(1)
    words: str                  # the words themselves, or "" for the whole of the place
    ruleset: "Source"
    where: str

    @property
    def url(self) -> str:
        """Where the place is published, opening at the words in a browser that can find them."""
        url = published(self.ruleset, self.place)
        if not url or not self.words:
            return url
        return f"{url}{'' if '#' in url else '#'}:~:text={quote(self.words, safe='').replace('-', '%2D')}"


def published(source: "Source", label: str) -> str:
    """The address a file's links give for a label or a place: the first pattern it fits."""
    for pattern, template in source.links:
        m = pattern.fullmatch(label)
        if m:
            return fill_link(template, m, label)
    return ""


class Cited:
    """What a rule or a contradiction encodes: where its text is published, and what it quotes."""

    @property
    def url(self) -> str:
        """The published text this encodes: its own source, or its file's link for its label."""
        return self.source or published(self.ruleset, self.label.split("/", 1)[1])

    @property
    def links(self) -> list[str]:
        """Its address, and that of each place it cites, opening at the words it takes from there."""
        own = self.label.split("/", 1)[1]
        cited = list(dict.fromkeys(c.url for c in self.cites if c.url))
        mine = [] if any(c.place == own and c.url for c in self.cites) else [self.url]
        return [u for u in mine + cited if u]


@dataclass
class Rule(Cited):
    label: str                  # ruleset/label
    gloss: str
    head: Atom | None           # None: the rule only takes another rule out of play
    key: Atom                   # what it speaks about
    targets: tuple              # labels of the rules it prevails over
    body: tuple
    due: object | None
    periods: tuple              # (start, end), either may be None
    at: object | None
    waivable: bool
    ruleset: "Source"
    where: str
    source: str = ""            # where the text it encodes is published, if its file's links miss
    cites: tuple = ()           # the words it takes from that text


NOTHING = Atom("", ())          # what a contradiction concludes, for the checks it shares with rules


@dataclass
class Contradiction(Cited):
    """Premises the law says cannot all be so. Where they are, each is undecided, and so is all
    that rests on it: the law does not say which is wrong."""
    label: str                  # ruleset/label
    gloss: str
    body: tuple
    ruleset: "Source"
    where: str
    source: str = ""
    cites: tuple = ()

    def as_rule(self) -> Rule:
        """As a rule that concludes nothing, for the checks of its premises."""
        return Rule(self.label, self.gloss, None, NOTHING, (), self.body, None, (), None, False,
                    self.ruleset, self.where, self.source, self.cites)


@dataclass
class Event:
    atom: Atom
    on: date
    attested: tuple             # (who, how) pairs
    where: str


@dataclass
class Assumption:
    """A value assumed for a stub: law nobody has encoded yet, which the rules rest on."""
    atom: Atom
    because: str
    where: str
    attested: tuple = ()        # nobody attests it
    on: object = None


@dataclass
class Answer:
    atom: Atom
    answer: bool
    on: date
    by: object
    for_: object
    because: str
    where: str


@dataclass
class Challenge:
    atom: Atom
    on: date
    by: object
    because: str
    where: str


@dataclass
class Expect:
    kind: str                   # value | none | asks | undecided
    atom: Atom
    where: str
    within: object = None       # for a source that states its answer roughly
    words: str = ""             # for undecided: words one of its open issues must contain


@dataclass
class Source:
    """What a file says it is: public rules, a contract, a ledger or a case."""
    kind: str
    name: str
    title: str
    parties: tuple = ()
    path: Path | None = None
    links: list = field(default_factory=list)       # (pattern, template): where labels are published
    types: dict = field(default_factory=dict)       # argument name: its type, for the whole file


@dataclass
class Program:
    sources: list = field(default_factory=list)
    terms: dict = field(default_factory=dict)
    facts: dict = field(default_factory=dict)
    judgments: dict = field(default_factory=dict)
    rules: list = field(default_factory=list)
    events: list = field(default_factory=list)
    answers: list = field(default_factory=list)
    challenges: list = field(default_factory=list)
    expects: list = field(default_factory=list)
    assumptions: list = field(default_factory=list)
    contradictions: list = field(default_factory=list)
    order: list = field(default_factory=list)       # predicates, premises before conclusions
    groups: dict = field(default_factory=dict)      # a term declared over: the terms worked out with it
    demand: set = field(default_factory=set)        # predicates worked out for the arguments read with
    warnings: list = field(default_factory=list)    # names that may deceive
    units: dict = field(default_factory=dict)
    gap_tables: dict = field(default_factory=dict)  # predicate: what is not encoded where no row is
    projects: dict = field(default_factory=dict)    # root directory: the Project read from it

    @property
    def main(self) -> Source:
        return self.sources[-1]


# ---------------------------------------------------------------- tokens

TOKEN = re.compile(r"""
    (?P<ws>\s+)
  | (?P<date>\d{4}-\d{2}-\d{2})
  | (?P<period>\d{4}-(Q[1-4]|\d{2})(?![\d-]))
  | (?P<pct>\d+(\.\d+)?%)
  | (?P<num>\d[\d,]*(\.\d+)?)
  | (?P<str>"(?:[^"]|"")*")
  | (?P<op><=|>=|!=|\.\.|[-+*/=<>(),:])
""", re.X)

AGGREGATES = ("sum", "min", "max", "count", "latest")

# Words the language uses. None of them can be a name; `:word` is the symbol.
RESERVED = set("""
    public contract ledger case use term fact judgment rule table row event answer challenge
    expect unit link source cites types otherwise over when overrides disapplies waivable from until at due for where and not judged sum
    of unencoded yes no attested by or via on is because within asks between answered open to
    settled stub assume contradiction exclusive events""".split())


class Tokens:
    """A line's tokens. Where `ground` is set, as in a ledger, a bare name is a symbol, since
    nothing there can be a variable; elsewhere it is a variable, and `:name` is the symbol."""

    seen: dict | None = None        # every name read while loading, and where first
    units: dict = {"USD": USD}      # the units declared so far, by name
    written: dict = {"$": USD}      # and by the sign written before an amount

    def __init__(self, text: str, where: str, ground: bool = False):
        self.where, self.items, self.pos, self.ground = where, [], 0, ground
        i = 0
        while i < len(text):
            sym = text[i] == ":" and i + 1 < len(text) and names.starts_name(text[i + 1])
            if sym or names.starts_name(text[i]):
                start = i + 1 if sym else i
                end = names.scan_name(text, start)
                name = names.normal(text[start:end])
                if Tokens.seen is not None and name != "_" and name not in RESERVED:
                    Tokens.seen.setdefault(name, where)
                self.items.append(("sym" if sym else "name", name))
                i = end
                continue
            if unicodedata.category(text[i]) == "Sc":
                # A sign and an amount, $30 or €1,470.50; a comma groups only three digits.
                grouped = re.match(r"(\d{1,3}(,\d{3})+(?!\d)|\d+)(\.\d+)?", text[i + 1:])
                if not grouped:
                    raise LangError(where, f"{text[i]} must be followed by an amount")
                self.items.append(("money", text[i] + grouped.group()))
                i += 1 + grouped.end()
                continue
            m = TOKEN.match(text, i)
            if not m:
                if text[i].isprintable() and not text[i].isspace():
                    raise LangError(where, f"cannot read {text[i:]!r}")
                raise LangError(where, f"cannot read {names.describe(text[i])}: "
                                "invisible characters may only be in quotes and comments")
            if m.lastgroup == "num":
                # "46, 8" is two numbers: only a comma with three digits after it groups.
                grouped = re.match(r"\d{1,3}(,\d{3})+(?!\d)(\.\d+)?|\d+(\.\d+)?", text[i:])
                self.items.append(("num", grouped.group()))
                i += grouped.end()
                continue
            if m.lastgroup != "ws":
                self.items.append((m.lastgroup, m.group()))
            i = m.end()

    def peek(self, offset=0):
        i = self.pos + offset
        return self.items[i] if i < len(self.items) else ("end", "")

    def next(self):
        t = self.peek()
        self.pos += 1
        return t

    def at(self, *texts):
        kind, text = self.peek()
        return kind in ("op", "name") and text in texts

    def accept(self, text):
        if self.at(text):
            self.pos += 1
            return True
        return False

    def unit_hint(self) -> str:
        """After a number, a name nobody declared as a unit is likely meant to be one."""
        before = self.items[self.pos - 1] if self.pos else ("", "")
        return (f"; no unit is called {self.peek()[1]}"
                if before[0] == "num" and self.peek()[0] == "name" else "")

    def error(self, message) -> LangError:
        return LangError(self.where, f"{message}")

    def expect(self, text):
        if not self.accept(text):
            raise LangError(self.where, f"expected {text!r}, found {self.peek()[1]!r}"
                            + self.unit_hint())

    def expect_kind(self, kind):
        k, text = self.next()
        if k != kind:
            raise LangError(self.where, f"expected a {kind}, found {text!r}")
        return text

    def end(self):
        if self.peek()[0] != "end":
            raise LangError(self.where, f"did not expect {self.peek()[1]!r}" + self.unit_hint())


def parse_date(t: Tokens) -> date:
    text = t.expect_kind("date")
    try:
        return date.fromisoformat(text)
    except ValueError as e:
        raise LangError(t.where, f"{text}: {e}") from None


def unquoted(text: str) -> str:
    """What a string written in quotes says: a quotation mark inside it is written twice."""
    return text[1:-1].replace('""', '"')


def parse_string(t: Tokens) -> str:
    return unquoted(t.expect_kind("str"))


def parse_optional_string(t: Tokens) -> str:
    return parse_string(t) if t.peek()[0] == "str" else ""


def parse_expr(t: Tokens):
    left = parse_term(t)
    while t.at("+", "-"):
        op = t.next()[1]
        left = Bin(op, left, parse_term(t))
    return left


def parse_term(t: Tokens):
    left = parse_factor(t)
    while t.at("*", "/"):
        op = t.next()[1]
        left = Bin(op, left, parse_factor(t))
    return left


def parse_factor(t: Tokens):
    if t.accept("("):
        e = parse_expr(t)
        t.expect(")")
        return e
    if t.accept("-"):
        return Bin("-", Lit(Fraction(0)), parse_factor(t))
    kind, text = t.peek()
    if kind == "date":
        first = parse_date(t)
        if t.accept(".."):                              # a span of days: 2025-07-01..2026-06-30
            last = parse_date(t)
            if last < first:
                raise t.error(f"a span cannot end, on {last}, before it starts, on {first}")
            return Lit(Span(first, last))
        return Lit(first)
    if kind == "period":
        t.next()
        year, _, rest_ = text.partition("-")
        if rest_.startswith("Q"):
            return Lit(Period("quarter", int(year), int(rest_[1])))
        if not 1 <= int(rest_) <= 12:
            raise t.error(f"{text} is not a month")
        return Lit(Period("month", int(year), int(rest_)))
    t.next()
    if kind == "money":
        if text[0] not in Tokens.written:
            raise LangError(t.where, f"no unit is written {text[0]}")
        return Lit(Quantity(Fraction(text[1:].replace(",", "")), ((Tokens.written[text[0]], 1),)))
    if kind == "pct":
        return Lit(Fraction(text[:-1]) / 100)
    if kind == "num":
        number = Fraction(text.replace(",", ""))
        if t.peek()[0] == "name" and t.peek()[1] in Tokens.units:     # 500 points
            return Lit(Quantity(number, ((Tokens.units[t.next()[1]], 1),)))
        return Lit(number)
    if kind == "str":
        return Lit(unquoted(text))
    if kind == "sym":
        return Lit(Symbol(text))
    if kind == "name":
        if text == "_":
            return Wild()
        if text in AGGREGATES and t.accept("of"):
            atom = parse_atom(t)
            # whatever its value is, unless it says: count of p(X) = V where V > 0
            atom = Atom(atom.pred, atom.args, parse_factor(t) if t.accept("=") else Wild())
            by = None
            if text == "latest":
                t.expect("by")
                by = parse_expr(t)
            return Sum(atom, parse_where(t), text, by)
        if t.at("(") and not (t.ground and text not in FUNCTIONS):     # a row: usd (1.08 ...)
            if text not in FUNCTIONS:
                if text in RESERVED:
                    raise LangError(t.where, f"{text} is a word of the language, not a predicate")
                return Lookup(text, parse_args(t))
            args = parse_args(t)
            if len(args) != FUNCTIONS[text][0]:
                raise LangError(t.where, f"{text} takes {FUNCTIONS[text][0]} argument(s)")
            return Call(text, args)
        if text in ("yes", "no"):
            return Lit(text == "yes")
        if text in RESERVED and not t.ground:
            raise LangError(t.where, f"{text} is a word of the language; "
                            f"for the symbol, write :{text}")
        return Lit(Symbol(text)) if t.ground else Var(text)
    raise LangError(t.where, f"expected a value, found {text!r}")


def parse_args(t: Tokens) -> tuple:
    t.expect("(")
    args = []
    if not t.at(")"):
        args.append(parse_expr(t))
        while t.accept(","):
            args.append(parse_expr(t))
    t.expect(")")
    return tuple(args)


def parse_atom(t: Tokens) -> Atom:
    pred = t.expect_kind("name")
    if pred in RESERVED:
        raise LangError(t.where, f"{pred} is a word of the language, not a predicate")
    return Atom(pred, parse_args(t))


def parse_valued_atom(t: Tokens) -> Atom:
    atom = parse_atom(t)
    if t.accept("="):
        return Atom(atom.pred, atom.args, parse_expr(t))
    return atom


def parse_comparison(t: Tokens) -> Cmp:
    left = parse_expr(t)
    if not t.at("=", "!=", "<", "<=", ">", ">="):
        raise LangError(t.where, f"expected a comparison")
    op = t.next()[1]
    return Cmp(op, left, parse_expr(t))


COMPARING = ("=", "!=", "<", "<=", ">", ">=")


def parse_condition(t: Tokens):
    """Comparisons joined by `and` and `or`, `and` binding closer, in parentheses as need be."""
    options = [parse_conjunct(t)]
    while t.accept("or"):
        options.append(parse_conjunct(t))
    return options[0] if len(options) == 1 else Either(tuple(options))


def parse_conjunct(t: Tokens):
    parts = [parse_condition_part(t)]
    while t.accept("and"):
        parts.append(parse_condition_part(t))
    return parts[0] if len(parts) == 1 else Both(tuple(parts))


def parse_condition_part(t: Tokens):
    if t.at("("):           # a condition in parentheses, or an expression that starts with one
        start = t.pos
        try:
            t.next()
            inner = parse_condition(t)
            t.expect(")")
            if not t.at(*COMPARING, "+", "-", "*", "/"):
                return inner
        except LangError:
            pass
        t.pos = start
    return parse_comparison(t)


def parse_where(t: Tokens) -> tuple:
    return (parse_condition(t),) if t.accept("where") else ()


def parse_literal(t: Tokens):
    if t.accept("not"):
        lit = Not(parse_valued_atom(t), parse_where(t))
    elif t.accept("judged"):
        wanted = not t.accept("not")
        atom = parse_atom(t)
        if t.accept("="):           # a judgment answered with a value
            if not wanted:
                raise t.error("a judgment answered with a value is read as judged j(...) = V")
            atom = Atom(atom.pred, atom.args, parse_expr(t))
        lit = Judged(atom, wanted)
    elif t.peek()[0] == "name" and t.peek(1) == ("op", "(") and t.peek()[1] not in FUNCTIONS:
        start = t.pos
        lit = parse_valued_atom(t)
        if t.peek()[0] != "end":        # not an atom after all: a condition that reads a term
            t.pos = start
            lit = parse_condition(t)
    else:
        lit = parse_condition(t)
    t.end()
    return lit


# ---------------------------------------------------------------- files

@dataclass
class Line:
    text: str
    where: str
    indent: int = 0             # how far in it is written


def strip_comment(line: str) -> str:
    quoted = False
    for i, c in enumerate(line):
        if c == '"':
            quoted = not quoted
        elif c == "#" and not quoted:
            return line[:i]
    return line


def read_blocks(path: Path, text: str | None = None) -> list[list[Line]]:
    """The file's blocks; from `text` where an editor holds it open, unsaved."""
    blocks: list[list[Line]] = []
    for n, raw in enumerate((path.read_text() if text is None else text).splitlines(), 1):
        for c in raw:
            if c in names.REORDERING:
                raise LangError(Where(path, n), f"{names.describe(c)} changes the order in "
                                "which text is shown from the order in which it is read")
        text = strip_comment(raw).rstrip()
        if not text.strip():
            continue
        line = Line(text.strip(), Where(path, n), len(text) - len(text.lstrip()))
        if text[0].isspace():
            if not blocks:
                raise LangError(line.where, f"an indented line with nothing above it")
            if line.text[0] == '"' and len(blocks[-1]) == 1:    # a gloss too long for its line
                blocks[-1][0].text += " " + line.text
            else:
                blocks[-1].append(line)
        else:
            blocks.append([line])
    return blocks


def load(path: str | Path, open_files: dict | None = None) -> Program:
    """The program a file and all it uses make. `open_files` gives the text of files an editor
    holds open, by resolved path, to be read in place of what is saved."""
    program = Program()
    Tokens.seen = {}
    Tokens.units, Tokens.written = {"USD": USD}, {"$": USD}
    try:
        _load_file(Path(path).resolve(), program, set(), open_files or {})
        seen = Tokens.seen
        program.units = dict(Tokens.units)
    finally:
        Tokens.seen = None
        Tokens.units, Tokens.written = {"USD": USD}, {"$": USD}
    if not program.sources:
        raise LangError(f"{path}: nothing in it")
    check(program)
    program.warnings = names.deceptive(seen)
    return program


def _load_file(path: Path, program: Program, seen: set, open_files: dict):
    if path in seen:
        return
    seen.add(path)
    if not path.exists() and path not in open_files:
        raise LangError(f"no such file: {path}")
    blocks = read_blocks(path, open_files.get(path))
    if not blocks:
        raise LangError(f"{path.name}: empty")
    source = parse_header(blocks[0], path)
    for block in blocks[1:]:
        if word(block[0].text) == "use":
            _load_file(used_file(block[0], path, program), program, seen, open_files)
    # Units first, so that amounts in them can be read anywhere in the file; then types.
    first = {"unit": 0, "types": 1}
    blocks = blocks[:1] + sorted(blocks[1:], key=lambda b: first.get(word(b[0].text), 2))
    for block in blocks[1:]:
        kind = word(block[0].text)
        if kind != "use":
            if kind not in BLOCKS:
                raise LangError(block[0].where, f"{kind!r} does not start anything")
            law = ("unit", "link", "types", "term", "fact", "judgment", "rule", "table", "stub",
                   "contradiction", "exclusive")
            allowed = {"public": law, "contract": law,
                       "ledger": ("event", "events", "answer", "challenge", "assume"),
                       "case": ("event", "events", "answer", "challenge", "assume", "expect")}[source.kind]
            if kind not in allowed:
                raise LangError(block[0].where, f"a {source.kind} file cannot hold a {kind}")
            BLOCKS[kind](block, source, program)
    program.sources.append(source)


def used_file(line, path: Path, program: Program) -> Path:
    """The file a `use` line means: a name is a file under the project's root, wherever it is
    written, and a path in quotes is a file from where the line is."""
    text = rest(line.text)
    if text.startswith('"'):
        t = Tokens(text, line.where)
        found = (path.parent / parse_string(t)).resolve()
        t.end()
        return found
    parts = project.parts_of(text)
    if parts is None:
        raise LangError(line.where, f"use takes a name, such as rules.fica, or a path in quotes; not {text!r}")
    root = project.find_root(path.parent)
    if root is None:
        raise LangError(line.where, f"use {text} needs a project, and there is no {project.MARKER} "
                        f"in {path.parent} or above it. A file outside a project is used by its "
                        "path, in quotes.")
    if root not in program.projects:
        try:
            program.projects[root] = project.read(root)
        except project.ProjectError as e:
            raise LangError(line.where, str(e)) from None
    found = project.file(root, parts)
    if not found.exists():
        raise LangError(line.where, f"no such file: {found.relative_to(root)}, in the project "
                        f"{program.projects[root].name} at {root}")
    return found.resolve()


def word(text: str) -> str:
    return text.split(None, 1)[0]


def rest(text: str) -> str:
    parts = text.split(None, 1)
    return parts[1] if len(parts) > 1 else ""


def joined(block: list[Line], skip_first_word=True, ground=False) -> Tokens:
    texts = [l.text for l in block]
    if skip_first_word:
        texts[0] = rest(texts[0])
    return Tokens(" ".join(texts), block[0].where, ground)


def parse_header(block: list[Line], path: Path) -> Source:
    kind = word(block[0].text)
    where = block[0].where
    if kind not in ("public", "contract", "ledger", "case"):
        raise LangError(where, f"a file starts by saying it is a public, contract, ledger or case")
    name, _, tail = rest(block[0].text).partition(" ")
    name = names.normal(name)
    t = Tokens(" ".join([tail] + [l.text for l in block[1:]]), where, ground=True)
    title = parse_optional_string(t)
    parties = ()
    if kind == "contract":
        t.expect("between")
        parties = tuple(parse_symbols(t))
    t.end()
    return Source(kind, name, title, parties, path)


def parse_symbols(t: Tokens) -> list:
    out = [parse_factor(t)]
    while t.accept(","):
        out.append(parse_factor(t))
    for s in out:
        if not (isinstance(s, Lit) and isinstance(s.value, Symbol)):
            raise LangError(t.where, f"expected the name of a party")
    return [s.value for s in out]


def parse_typed_name(t: Tokens, noted=True):
    """Name, or Name: type: an argument's name and its type, or None. Where `noted`, words in
    quotes after the type say what the argument is: Payer: symbol "who paid it"."""
    kind, name = t.next()
    if kind != "name" or name in RESERVED or name == "_":
        raise t.error(f"expected the name of an argument, found {name!r}")
    typ = None
    if t.accept(":"):
        typ = parse_type(t, Tokens.units)
    elif t.peek()[0] == "sym":              # Name:type, without the space
        t.items[t.pos] = ("name", t.peek()[1])
        typ = parse_type(t, Tokens.units)
    if typ is not None and noted and t.peek()[0] == "str":
        typ = typ.noted(parse_string(t))
    return Var(name), typ


def parse_declared(t: Tokens, source, valued=True):
    """NAME(Arg: type, ...) [= Value: type]: an atom of variables, each with a type or none. One
    left out is taken from the file's types line."""
    pred = t.expect_kind("name")
    if pred in RESERVED:
        raise t.error(f"{pred} is a word of the language, not a predicate")
    t.expect("(")
    args, types = [], []
    if not t.at(")"):
        while True:
            arg, typ = parse_typed_name(t)
            args.append(arg)
            types.append(typ)
            if not t.accept(","):
                break
    t.expect(")")
    value, value_type = Lit(True), None
    if valued and t.accept("="):
        value, value_type = parse_typed_name(t, noted=False)     # words after it are the gloss
    names_used = [a.name for a in args] + ([value.name] if isinstance(value, Var) else [])
    if len(set(names_used)) != len(names_used):
        raise t.error(f"{pred} names an argument twice")
    types = [typ or source.types.get(a.name) for a, typ in zip(args, types)]
    if value_type is None and isinstance(value, Var):
        value_type = source.types.get(value.name)
    return Atom(pred, tuple(args), value), tuple(types), value_type


def parse_types(block, source, program):
    """types Name: type, ...: the type of an argument of that name in every declaration of the file
    that does not give one."""
    t = joined(block)
    while True:
        name, typ = parse_typed_name(t)
        if typ is None:
            raise t.error(f"expected ':' and a type after {name.name}")
        if name.name in source.types:
            raise t.error(f"{name.name} is given a type twice")
        source.types[name.name] = typ
        if not t.accept(","):
            break
    t.end()


def head_lines(block, clauses) -> Tokens:
    """A declaration's first line, and any after it that do not start one of its clauses."""
    texts = [rest(block[0].text)]
    for line in block[1:]:
        if word(line.text) in clauses:
            break
        texts.append(line.text)
    return Tokens(" ".join(texts), block[0].where)


def with_parties(types, atom, patterns):
    """An argument that names who may attest or answer is a party."""
    types = list(types)
    for p in patterns:
        if isinstance(p, Var) and p in atom.args:
            i = atom.args.index(p)
            types[i] = types[i] or PARTY
    return tuple(types)


def parse_asks(t: Tokens, atom) -> tuple[str, str]:
    """asks "words" [or "words"]: how an interview asks for it, with {Arg} where an argument's
    value goes, or {Arg's} for whose it is (your, for you); and, after `or`, what answering none
    means, where it means something: "December 31, {Year}", for a year that ends on no other day."""
    texts = [parse_string(t)]
    if t.accept("or"):
        texts.append(parse_string(t))
    known = {a.name for a in atom.args} | ({atom.value.name} if isinstance(atom.value, Var) else set())
    for text in texts:
        for name in re.findall(r"\{([^{}]*)\}", text):
            name = name.removesuffix("'s")
            if name not in known:
                raise t.error(f"{atom.pred} has no argument {name} to ask with")
    return texts[0], texts[1] if len(texts) > 1 else ""


def parse_fact(block, source, program):
    head = head_lines(block, ("attested", "asks"))
    atom, types, value_type = parse_declared(head, source)
    gloss = parse_optional_string(head)
    head.end()
    attesters, asks = (), ("", "")
    for line in block[1:]:
        if word(line.text) == "asks":
            t = Tokens(line.text, line.where)
            t.expect("asks")
            asks = parse_asks(t, atom)
            t.end()
        if word(line.text) != "attested":
            continue
        t = Tokens(line.text, line.where)
        t.expect("attested")
        t.expect("by")
        found = [parse_factor(t)]
        while t.accept("or"):
            found.append(parse_factor(t))
        t.end()
        attesters = tuple(found)
    if not attesters:
        raise LangError(block[0].where, f"say who may attest {atom.pred}")
    declare(program.facts, FactDecl(atom, gloss, attesters, block[0].where,
                                    with_parties(types, atom, attesters), value_type, *asks))


def declare(table, decl):
    pred = decl.atom.pred
    if pred in table:
        raise LangError(decl.where, f"{pred} is already declared at {table[pred].where}")
    table[pred] = decl


UNIT = re.compile(r'(?P<name>\S+)\s*(?P<gloss>"(?:[^"]|"")*")?\s*(minor\s+(?P<minor>\d+))?\s*'
                  r'(written\s+(?P<written>\S+))?$')


def parse_unit(block, source, program):
    """unit NAME "gloss" [minor PLACES] [written SIGN]"""
    where = block[0].where
    m = UNIT.match(" ".join([rest(block[0].text)] + [l.text for l in block[1:]]))
    if not m:
        raise LangError(where, 'unit NAME "what it is" minor PLACES written SIGN')
    name = names.normal(m["name"])
    if not names.starts_name(name[0]) or names.scan_name(name, 0) != len(name) \
            or name in RESERVED:
        raise LangError(where, f"{name!r} cannot be the name of a unit")
    if name in Tokens.units:
        raise LangError(where, f"there is already a unit {name}")
    sign = m["written"]
    if sign is not None and (len(sign) != 1 or unicodedata.category(sign) != "Sc"):
        raise LangError(where, f"a unit is written with one currency sign, such as € or £")
    if sign in Tokens.written:
        raise LangError(where, f"{sign} already writes {Tokens.written[sign]}")
    unit = Unit(name, unquoted(m["gloss"] or '""'), int(m["minor"]) if m["minor"] else None,
                sign or "")
    Tokens.units[name] = unit
    if sign:
        Tokens.written[sign] = unit
    if Tokens.seen is not None:
        Tokens.seen.setdefault(name, where)


def parse_term_decl(block, source, program):
    t = joined(block)
    atom, types, value_type = parse_declared(t, source)
    over = None
    if t.accept("over"):
        name = t.expect_kind("name")
        names_ = [a.name for a in atom.args]
        if name not in names_:
            raise t.error(f"{atom.pred} has no argument {name} to rest on itself over")
        over = names_.index(name)
    gloss = parse_optional_string(t)
    t.end()
    declare(program.terms, TermDecl(atom, gloss, t.where, types, value_type, over))


def parse_stub(block, source, program):
    """stub NAME(Arg[: type], ...) [= Var[: type]] "gloss": a word the rules rest on whose law is
    not encoded yet. No rule may conclude it; a ledger or case assumes what it comes to, and every
    proof that rests on such a value says it was assumed. Where nothing is assumed, there is none,
    as for a fact nobody attested. `asks "words"` after the gloss is how an interview asks for it."""
    t = joined(block)
    atom, types, value_type = parse_declared(t, source)
    gloss = parse_string(t)
    asks, none = parse_asks(t, atom) if t.accept("asks") else ("", "")
    t.end()
    declare(program.terms, TermDecl(atom, gloss, t.where, types, value_type, stub=True, asks=asks, asks_none=none))


def parse_assume(block, source, program):
    """assume NAME(values) [= value] [because "why"]: a value for a stub, standing in for law that
    is not encoded."""
    t = joined(block, ground=True)
    atom = ground(parse_valued_atom(t), t.where)
    because = parse_string(t) if t.accept("because") else ""
    t.end()
    program.assumptions.append(Assumption(atom, because, t.where))


def parse_judgment(block, source, program):
    clauses = ("answered", "open", "settled")
    head = head_lines(block, clauses)
    atom, types, value_type = parse_declared(head, source)
    question = re.sub(r"\{([^{}]*)\}", lambda m: "{" + names.normal(m.group(1)) + "}",
                      parse_string(head))
    head.end()
    parts = {}
    for line in block[1:]:
        if word(line.text) not in clauses:
            continue
        t = Tokens(line.text, line.where)
        key = t.next()[1] + " " + t.next()[1]
        if key not in ("answered by", "open to", "settled by"):
            raise LangError(line.where, f"{key!r}: expected answered by, open to or settled by")
        parts[key] = parse_factor(t)
        t.end()
    for key in ("answered by", "open to", "settled by"):
        if key not in parts:
            raise LangError(block[0].where, f"a judgment needs {key!r}")
    declare(program.judgments, JudgmentDecl(
        atom, question, parts["answered by"], parts["open to"], parts["settled by"],
        block[0].where, with_parties(types, atom, parts.values()), value_type))


def fill_link(template: str, m: re.Match, label: str) -> str:
    """{1} is a group of the pattern, {1|_} the same with (a)(1) written a_1, {label} the label."""
    def one(x):
        name, _, how = x.group(1).partition("|")
        text = label if name == "label" else (m.group(int(name)) or "")
        if how == "_":
            text = "_".join(re.findall(r"\(([^)]*)\)", text))
        return text
    return re.sub(r"\{([^{}]+)\}", one, template)


def parse_link(block, source, program):
    """link "PATTERN" "URL": a label matching the pattern is published at the URL. First match wins."""
    t = joined(block)
    pattern, template = parse_string(t), parse_string(t)
    t.end()
    try:
        compiled = re.compile(pattern)
    except re.error as e:
        raise LangError(t.where, f"{pattern!r} is not a pattern: {e}") from None
    if not re.match(r"https?://", template):
        raise LangError(t.where, f"a link is to an http or https address")
    for g in re.findall(r"\{(\d+)", template):
        if int(g) > compiled.groups:
            raise LangError(t.where, f"the pattern has no group {g}")
    source.links.append((compiled, template))


def parse_cite(text: str, own: str, source, where) -> Cite:
    """cites ["PLACE"] ["WORDS"]: the words are in the place, or in the place the label names."""
    place = ""
    if text and not text.startswith('"'):
        place, text = names.normal(word(text)), rest(text)
    t = Tokens(text, where)
    words = " ".join(parse_optional_string(t).split())
    t.end()
    if not place and not words:
        raise LangError(where, f"cites needs a place, the words in quotes, or both")
    if text and not words:
        raise LangError(where, f"cites quotes words, and \"\" has none")
    return Cite(place or own, words, source, where)


def split_cites(text: str) -> list[str]:
    """A row, and after it what follows each `cites` written outside quotes."""
    parts, start, quoted = [], 0, False
    for m in re.finditer(r'"|(?<![\w-])cites(?![\w-])', text):
        if m[0] == '"':
            quoted = not quoted
        elif not quoted:
            parts.append(text[start:m.start()].strip())
            start = m.end()
    return parts + [text[start:].strip()]


def parse_labelled(block, kind) -> tuple:
    """The label and gloss on a block's first line: `rule LABEL "gloss"`."""
    label, _, gloss = rest(block[0].text).partition(" ")
    if not label:
        raise LangError(block[0].where, f"a {kind} needs a label")
    t = Tokens(gloss, block[0].where)
    gloss = parse_optional_string(t)
    t.end()
    return names.normal(label), gloss


def parse_source(line) -> str:
    """`source "ADDRESS"`: where the text is published, if its file's links miss."""
    t = Tokens(rest(line.text), line.where)
    address = parse_string(t)
    t.end()
    if not re.match(r"https?://", address):
        raise LangError(line.where, f"a source is an http or https address")
    return address


def parse_rule(block, source, program):
    where = block[0].where
    label, gloss = parse_labelled(block, "rule")
    qualified = f"{source.name}/{label}"
    head = key = due = at = None
    targets, body, periods, waivable, in_body = [], [], [], False, False
    cited, cites = "", []
    under = conditions = 0      # how far in `when` is written, and how many conditions follow it
    body += signatures(source)
    for line in block[1:]:
        kw = word(line.text)
        if in_body and kw not in ("from", "until", "source"):
            if line.indent <= under:
                raise LangError(line.where, f"a condition is indented under `when`")
            body.append(parse_literal(Tokens(line.text, line.where)))
            conditions += 1
        elif kw == "when":
            if rest(line.text):
                raise LangError(line.where, f"`when` goes on a line of its own, with the conditions indented under it")
            in_body, under = True, line.indent
        elif kw == "overrides":
            targets += [qualify(names.normal(x), source) for x in rest(line.text).split()]
        elif kw == "waivable":
            waivable = True
        elif kw == "cites":
            cites.append(parse_cite(rest(line.text), label, source, line.where))
        elif kw == "source":
            cited = parse_source(line)
        elif kw == "disapplies":
            label_text, _, tail = rest(line.text).partition(" ")
            targets.append(qualify(names.normal(label_text), source))
            t = Tokens(tail, line.where)
            t.expect("for")
            key = parse_atom(t)
            t.end()
        elif kw in ("from", "until"):
            # in force:  from DATE [until DATE] [at WHEN]
            t = Tokens(line.text, line.where)
            start = parse_date(t) if t.accept("from") else None
            end = parse_date(t) if t.accept("until") else None
            t.expect("at")
            at = parse_expr(t)
            t.end()
            periods.append((start, end))
        else:
            if head or key:
                raise LangError(line.where, f"a rule has one conclusion")
            t = Tokens(line.text, line.where)
            head = parse_atom(t)
            if t.accept("="):
                value = Unencoded() if t.accept("unencoded") else parse_expr(t)
                head = Atom(head.pred, head.args, value)
            if t.accept("due"):
                due = parse_expr(t)
            t.end()
            key = Atom(head.pred, head.args)
    if in_body and not conditions:
        raise LangError(where, f"rule {label} has `when` and no conditions")
    if key is None:
        raise LangError(where, f"rule {label} concludes nothing")
    if head is None and not targets:
        raise LangError(where, f"rule {label} concludes nothing")
    if key.pred == "owes" and head is not None and due is None:
        raise LangError(where, f"an obligation needs a due date")
    program.rules.append(Rule(qualified, gloss, head, key, tuple(targets), tuple(body), due,
                              tuple(periods), at, waivable, source, where, cited, tuple(cites)))


def parse_cited(block, source, kind):
    """The first line of a contradiction or an exclusion, and its cites and source: (label, gloss,
    cites, source, the lines left)."""
    label, gloss = parse_labelled(block, kind)
    cites, cited, left = [], "", []
    for line in block[1:]:
        kw = word(line.text)
        if kw == "cites":
            cites.append(parse_cite(rest(line.text), label, source, line.where))
        elif kw == "source":
            cited = parse_source(line)
        else:
            left.append(line)
    return label, gloss, tuple(cites), cited, left


def parse_contradiction(block, source, program):
    """contradiction LABEL "gloss", then its cites, and `when` with the premises that cannot all
    be so. They say what is so: a premise with `not` would make a contradiction of what has not
    yet been said."""
    label, gloss, cites, cited, lines = parse_cited(block, source, "contradiction")
    where = block[0].where
    if not lines or word(lines[0].text) != "when" or rest(lines[0].text):
        raise LangError(where, f"contradiction {label}: `when` goes on a line of its own, "
                        "with the premises that cannot all be so indented under it")
    body = []
    for line in lines[1:]:
        if line.indent <= lines[0].indent:
            raise LangError(line.where, f"a premise is indented under `when`")
        lit = parse_literal(Tokens(line.text, line.where))
        if isinstance(lit, Not):
            raise LangError(line.where, f"contradiction {label} rests on what is not so: a "
                            "contradiction is of what is so, and `not` would make one of what "
                            "nobody has said yet")
        body.append(lit)
    if not any(True for lit in body for _ in lit_atoms(lit)):
        raise LangError(where, f"contradiction {label} reads nothing")
    program.contradictions.append(Contradiction(
        f"{source.name}/{label}", gloss, tuple(body), source, where, cited, cites))


def parse_exclusive(block, source, program):
    """exclusive LABEL "gloss", then its cites, and two or more atoms, a line each, of which no
    two may be so together: a contradiction for each pair of them."""
    label, gloss, cites, cited, lines = parse_cited(block, source, "exclusion")
    where = block[0].where
    atoms = []
    for line in lines:
        t = Tokens(line.text, line.where)
        atoms.append(parse_valued_atom(t))
        t.end()
    if len(atoms) < 2:
        raise LangError(where, f"exclusive {label} names fewer than two things to keep apart")
    for i, a in enumerate(atoms):
        for b in atoms[i + 1:]:
            program.contradictions.append(Contradiction(
                f"{source.name}/{label}", gloss, (a, b), source, where, cited, cites))


def signatures(source) -> list:
    """A contract binds nobody until each of its parties has signed it."""
    return [Atom("signed", (Lit(Symbol(source.name)), Lit(p))) for p in source.parties]


def parse_table(block, source, program):
    """A published table: one rule for each row, with the first line saying what a row means."""
    where = block[0].where
    label, _, gloss = rest(block[0].text).partition(" ")
    label = names.normal(label)
    gloss_t = Tokens(gloss, where)
    gloss = parse_optional_string(gloss_t)
    otherwise = gloss_t.accept("otherwise")
    if otherwise:
        gloss_t.expect("unencoded")
    gloss_t.end()
    whole = []                                          # what the table as a whole cites
    while len(block) > 1 and word(block[1].text) == "cites":
        whole.append(parse_cite(rest(block[1].text), label, source, block[1].where))
        del block[1]
    if len(block) < 2:
        raise LangError(where, f"a table needs a line saying what its rows mean")
    t = Tokens(block[1].text, block[1].where)
    meaning = parse_valued_atom(t)
    t.end()
    columns = [x.name for x in (*meaning.args, meaning.value) if isinstance(x, Var)]
    seen = {}
    shared = []                                         # what the rows from here on cite
    for line in block[2:]:
        if word(line.text) == "cites":
            if shared and shared[-1][1] is None:
                shared[-1] = (shared[-1][0] + [parse_cite(rest(line.text), label, source, line.where)], None)
            else:
                shared.append(([parse_cite(rest(line.text), label, source, line.where)], None))
            continue
        if word(line.text) != "row":
            raise LangError(line.where, f"expected a row, or cites for the rows after it")
        if shared and shared[-1][1] is None:
            shared[-1] = (shared[-1][0], line.where)    # the cites lines before this row are done
        cells, *cited = split_cites(rest(line.text))
        cites = [parse_cite(c, label, source, line.where) for c in cited]
        if shared:
            cites = shared[-1][0] + cites
        t = Tokens(cells, line.where, ground=True)
        values = []
        while t.peek()[0] != "end":
            cell = parse_term(t)                        # a value, or one written as 1/6
            values.append(Lit(ANY) if isinstance(cell, Wild) else Lit(ground_term(cell, line.where)))
        if len(values) != len(columns):
            raise LangError(line.where, f"{len(values)} value(s) for {len(columns)} column(s)")
        env = dict(zip(columns, values))

        def fill(x):
            return env[x.name] if isinstance(x, Var) else Lit(ground_term(x, line.where))

        head = Atom(meaning.pred, tuple(map(fill, meaning.args)), fill(meaning.value))
        if head.value == Lit(ANY):
            raise LangError(line.where, f"_ stands for any value of an argument, not of the value")
        if head.args in seen:
            raise LangError(line.where, f"the same row as {seen[head.args]}")
        seen[head.args] = line.where
        program.rules.append(Rule(f"{source.name}/{label}", gloss, head, Atom(head.pred, head.args),
                                  (), tuple(signatures(source)), None, (), None, False, source,
                                  line.where, "", tuple(whole + cites)))
    if otherwise:
        program.gap_tables[meaning.pred] = gloss or label


def qualify(label, source):
    # Legal citations use parentheses, not slashes, so a slash means another ruleset.
    return label if "/" in label else f"{source.name}/{label}"


def parse_event(block, source, program):
    t = joined(block, ground=True)
    atom = ground(parse_valued_atom(t), t.where)
    t.expect("on")
    on = parse_date(t)
    t.expect("attested")
    t.expect("by")
    attested = []
    while True:
        who = parse_factor(t)
        how = parse_string(t) if t.accept("via") else ""
        attested.append((ground_term(who, t.where), how))
        if not t.accept(","):
            break
    t.end()
    program.events.append(Event(atom, on, tuple(attested), t.where))


def parse_events(block, source, program):
    """events NAME from "file.csv" [on DATE | on COLUMN] attested by who [via "how"], ...

    An event for each row of a CSV file. Its header names a column for each argument of the fact,
    as its declaration names them, one for its value if it has one, and `on` for the day, unless
    the block gives one day for every row or names the column that has it. A cell is written as it
    would be in an event, except that a plain number where the declaration has a unit is an amount
    in that unit, and text is taken as it is."""
    t = joined(block, ground=True)
    pred = t.expect_kind("name")
    decl = program.facts.get(pred)
    if decl is None:
        raise LangError(t.where, f"{pred} is not a fact declared in a file this one uses")
    t.expect("from")
    path = (block[0].where.path.parent / parse_string(t)).resolve()
    on = day_column = None
    if t.accept("on"):
        if t.peek()[0] == "name":
            day_column = t.next()[1]
        else:
            on = parse_date(t)
    t.expect("attested")
    t.expect("by")
    attested = []
    while True:
        who = parse_factor(t)
        how = parse_string(t) if t.accept("via") else ""
        attested.append((ground_term(who, t.where), how))
        if not t.accept(","):
            break
    t.end()

    params = [a.name if isinstance(a, Var) else None for a in decl.atom.args]
    if None in params or len(set(params)) < len(params):
        raise LangError(t.where, f"{pred}'s declaration does not name each argument once, so no "
                        f"column can say which is which")
    types = list(decl.types or (None,) * len(params))
    valued = isinstance(decl.atom.value, Var)
    columns = params + ([decl.atom.value.name] if valued else [])
    kinds = types + ([decl.value_type] if valued else [])
    if day_column is not None and day_column not in columns:
        raise LangError(t.where, f"{day_column} is not a column for {pred}: {', '.join(columns)}")
    if on is None and day_column is None:
        columns, kinds, day_column = columns + ["on"], kinds + [Type("date")], "on"
    if not path.exists():
        raise LangError(t.where, f"no such file: {path}")
    with path.open(newline="", encoding="utf-8") as f:
        rows = csv.reader(f)
        header = [h.strip() for h in next(rows, [])]
        where = Where(path, 1)
        if sorted(header) != sorted(columns):
            missing = [c for c in columns if c not in header]
            extra = [h for h in header if h not in columns]
            raise LangError(where, f"the columns for {pred} are {', '.join(columns)}"
                            + (f"; missing {', '.join(missing)}" if missing else "")
                            + (f"; not one of them: {', '.join(extra)}" if extra else ""))
        order = [header.index(c) for c in columns]
        for row in rows:
            where = Where(path, rows.line_num)
            if not any(c.strip() for c in row):
                continue
            if len(row) != len(header):
                raise LangError(where, f"{len(row)} cells, and {len(header)} columns")
            values = [cell_value(row[i], kind, where) for i, kind in zip(order, kinds)]
            day = on or values[columns.index(day_column)]
            if day_column == "on":
                values.pop()
            if not isinstance(day, date):
                raise LangError(where, f"on is a date, not {show(day)}")
            value = values.pop() if valued else True
            program.events.append(Event(Atom(pred, tuple(map(Lit, values)), Lit(value)), day,
                                        tuple(attested), where))


def cell_value(text: str, kind, where):
    """A cell of a CSV file of events: written as in an event, a plain number being an amount in
    the declared unit, and text as it is."""
    text = text.strip()
    if not text:
        raise LangError(where, f"an empty cell")
    if kind is not None and kind.kind == "text":
        return text
    t = Tokens(text, where, ground=True)
    value = ground_term(parse_expr(t), where)
    t.end()
    if kind is not None and kind.kind == "unit" and isinstance(value, Fraction) \
            and len(kind.units) == 1 and kind.units[0][1] == 1:
        value = Quantity(value, kind.units)
    return value


def parse_answer(block, source, program):
    t = joined(block, ground=True)
    atom = ground(parse_atom(t), t.where)
    t.expect("is")
    answer = ground_term(parse_factor(t), t.where)     # yes or no, or the value asked for
    t.expect("on")
    on = parse_date(t)
    t.expect("by")
    by = ground_term(parse_factor(t), t.where)
    t.expect("for")
    for_ = ground_term(parse_factor(t), t.where)
    t.expect("because")
    because = parse_string(t)
    t.end()
    program.answers.append(Answer(atom, answer, on, by, for_, because, t.where))


def parse_challenge(block, source, program):
    t = joined(block, ground=True)
    atom = ground(parse_atom(t), t.where)
    t.expect("on")
    on = parse_date(t)
    t.expect("by")
    by = ground_term(parse_factor(t), t.where)
    t.expect("because")
    because = parse_string(t)
    t.end()
    program.challenges.append(Challenge(atom, on, by, because, t.where))


def parse_expect(block, source, program):
    t = joined(block, ground=True)
    kind = "value"
    if t.accept("no"):
        kind = "none"
    elif t.accept("asks"):
        kind = "asks"
    elif t.peek() == ("name", "undecided") and t.peek(1) != ("op", "("):
        t.next()
        kind = "undecided"
    atom = parse_valued_atom(t) if kind == "value" else parse_atom(t)
    within, words = None, ""
    if kind == "value" and t.accept("within"):
        within = ground_term(parse_factor(t), t.where)
    if kind == "undecided" and t.accept("because"):
        words = " ".join(parse_string(t).split())
    t.end()
    program.expects.append(Expect(kind, ground(atom, t.where), t.where, within, words))


def ground_term(term, where):
    """A value, or arithmetic on values such as (1.08 USD / 1 EUR)."""
    if isinstance(term, Lit):
        return term.value
    try:
        if isinstance(term, Bin):
            return arith(term.op, ground_term(term.left, where), ground_term(term.right, where))
        if isinstance(term, Call):
            return call(term.fn, [ground_term(a, where) for a in term.args])
    except ValueProblem as e:
        raise LangError(where, f"{e}") from None
    raise LangError(where, f"expected a plain value here")


def ground(atom: Atom, where) -> Atom:
    return Atom(atom.pred, tuple(Lit(ground_term(a, where)) for a in atom.args),
                Lit(ground_term(atom.value, where)))


BLOCKS = {"unit": parse_unit, "link": parse_link, "types": parse_types, "term": parse_term_decl, "fact": parse_fact, "judgment": parse_judgment, "rule": parse_rule, "table": parse_table,
          "event": parse_event, "events": parse_events, "answer": parse_answer, "challenge": parse_challenge,
          "stub": parse_stub, "assume": parse_assume,
          "contradiction": parse_contradiction, "exclusive": parse_exclusive,
          "expect": parse_expect}


# ---------------------------------------------------------------- checks before running

def parts_of(x):
    """The expressions and conditions directly inside one."""
    if isinstance(x, (Bin, Cmp)):
        return (x.left, x.right)
    if isinstance(x, (Call, Lookup)):
        return x.args
    if isinstance(x, Either):
        return x.options
    if isinstance(x, Both):
        return x.parts
    return ()


def variables(x) -> set:
    if isinstance(x, Var):
        return {x.name}
    if isinstance(x, Atom):
        return set().union(variables(x.value), *map(variables, x.args))
    if isinstance(x, Sum):
        return set()            # its free variables are its own
    return set().union(*map(variables, parts_of(x)))


def occurrences(x):
    """Every variable written, as often as it is written."""
    if isinstance(x, Var):
        yield x.name
    elif isinstance(x, Atom):
        for a in (*x.args, x.value):
            yield from occurrences(a)
    elif isinstance(x, (Sum, Not)):
        yield from occurrences(x.atom)
        for w in x.where:
            yield from occurrences(w)
        if isinstance(x, Sum) and x.by is not None:
            yield from occurrences(x.by)
    elif isinstance(x, Judged):
        yield from occurrences(x.atom)
    else:
        for part in parts_of(x):
            yield from occurrences(part)


def check_singletons(r: Rule):
    """A variable written once matches anything and joins nothing. It is usually a symbol
    without its colon, so it is refused; `_` or a name starting with `_` says it is meant."""
    counts: dict[str, int] = {}
    left = set()      # a disapplying rule's key arguments that its targets supply
    if r.head is None:
        inside = set().union(*(occurrences(b) for b in r.body))
        left = {n for n in occurrences(r.key) if n not in inside}
    for part in (r.head if r.head is not None else r.key, *r.body, r.due, r.at):
        for name in occurrences(part):
            counts[name] = counts.get(name, 0) + 1
    once = sorted(n for n, k in counts.items() if k == 1 and not n.startswith("_") and n not in left)
    if once:
        raise LangError(r.where, f"in {r.label}, {', '.join(once)} "
                        f"{'is' if len(once) == 1 else 'are'} written only once. "
                        "For a symbol write :name; to match anything write _")


def show_expr(x, env) -> str:
    """As written, with what is known filled in."""
    if isinstance(x, Var):
        return show(env[x.name]) if x.name in env else x.name
    if isinstance(x, Lit):
        return show(x.value)
    if isinstance(x, (Bin, Cmp)):
        return f"{show_expr(x.left, env)} {x.op} {show_expr(x.right, env)}"
    if isinstance(x, (Call, Lookup)):
        return f"{x.fn if isinstance(x, Call) else x.pred}({', '.join(show_expr(a, env) for a in x.args)})"
    if isinstance(x, Either):
        return " or ".join(show_expr(c, env) for c in x.options)
    if isinstance(x, Both):
        return " and ".join(f"({show_expr(c, env)})" if isinstance(c, Either) else show_expr(c, env)
                            for c in x.parts)
    return "_"


def inside(x):
    """Every expression and condition within one, itself first, and those in its aggregates'
    conditions."""
    yield x
    if isinstance(x, Sum):
        for w in x.where:
            yield from inside(w)
        if x.by is not None:
            yield from inside(x.by)
    for part in parts_of(x):
        yield from inside(part)


def sums(x):
    return [y for y in inside(x) if isinstance(y, Sum)]


def lookups(x):
    return [y for y in inside(x) if isinstance(y, Lookup)]


def expr_atoms(x):
    """Every (atom, role) an expression or condition reads: what it aggregates, and the terms
    whose values it takes."""
    for y in inside(x):
        if isinstance(y, Sum):
            yield y.atom, "read"
        elif isinstance(y, Lookup):
            yield Atom(y.pred, y.args, Wild()), "read"


def lit_atoms(lit):
    """Every (atom, role) a premise reads."""
    if isinstance(lit, Atom):
        yield lit, "read"
    elif isinstance(lit, Not):
        yield lit.atom, "read"
        for w in lit.where:
            yield from expr_atoms(w)
    elif isinstance(lit, Judged):
        yield lit.atom, "judged"
    else:
        yield from expr_atoms(lit)


def body_atoms(rule: Rule):
    """Every (atom, role) the rule's premises read."""
    for lit in rule.body:
        yield from lit_atoms(lit)


def rule_atoms(rule: Rule):
    """Every (atom, role) the rule reads: in its premises, and in its value and due date."""
    yield from body_atoms(rule)
    for part in (rule.head.value if rule.head is not None else None, rule.due):
        if part is not None:
            yield from expr_atoms(part)


def binds(lit) -> set:
    """The variables a premise gives values to, for the premises after it."""
    if isinstance(lit, Atom):
        return variables(lit)
    if isinstance(lit, Judged) and isinstance(lit.atom.value, Var):
        return {lit.atom.value.name}
    if isinstance(lit, Cmp) and lit.op == "=" and isinstance(lit.left, Var):
        return {lit.left.name}
    return set()


def valued_predicates(program) -> set:
    """Predicates whose values are more than yes or no."""
    out = set()
    for table in (program.facts, program.terms):
        for pred, d in table.items():
            if isinstance(d.atom.value, Var) and not (d.value_type and d.value_type.kind == "yes_or_no"):
                out.add(pred)
    for r in program.rules:
        if r.head is not None and r.head.pred not in program.facts and r.head.pred not in program.terms:
            v = r.head.value
            if not (isinstance(v, Unencoded) or isinstance(v, Lit) and isinstance(v.value, bool)):
                out.add(r.head.pred)
    return out


def read_implicit_values(program):
    """A premise written without a value, about something that has values, says it has one."""
    valued = valued_predicates(program)

    def fix(atom):
        if atom.value is IMPLICIT and atom.pred in valued:
            return Atom(atom.pred, atom.args, Wild())
        return atom

    for r in (*program.rules, *program.contradictions):
        r.body = tuple(fix(b) if isinstance(b, Atom)
                       else Not(fix(b.atom), b.where) if isinstance(b, Not) else b
                       for b in r.body)


def check(program: Program):
    read_implicit_values(program)
    concluded = {p: len(d.atom.args) for p, d in program.terms.items()}
    for r in program.rules:
        known = concluded.setdefault(r.key.pred, len(r.key.args))
        if known != len(r.key.args):
            raise LangError(r.where, f"{r.key.pred} has {known} argument(s) elsewhere")
        if r.key.pred in program.facts or r.key.pred in program.judgments:
            raise LangError(r.where, f"{r.key.pred} is declared as something attested, "
                            "so a rule cannot conclude it")
        stub = program.terms.get(r.key.pred)
        if stub is not None and stub.stub:
            raise LangError(r.where, f"{r.key.pred} is a stub, whose law is not encoded: to encode "
                            f"it, declare it a term")
        if r.key.pred == "owes" and len(r.key.args) != 4:
            raise LangError(r.where, f"owes(Debtor, Creditor, Kind, Period)")
    for pred in {*program.facts, *program.judgments, *program.terms}:
        if sum(pred in t for t in (program.facts, program.judgments, program.terms)) > 1:
            raise LangError(f"{pred} is declared twice, as different things")

    by_label = {}
    for r in program.rules:
        by_label.setdefault(r.label, []).append(r)

    denials = [c.as_rule() for c in program.contradictions]
    for r in (*program.rules, *denials):
        for atom, role in rule_atoms(r):
            if role == "judged":
                arity = program.judgments[atom.pred].atom.args \
                    if atom.pred in program.judgments else None
                if arity is None:
                    raise LangError(r.where, f"{atom.pred} is not declared as a judgment")
                arity = len(arity)
                asks_value = program.judgments[atom.pred].asks_value
                if asks_value and atom.value is IMPLICIT:
                    raise LangError(r.where, f"{atom.pred} is answered with a value: "
                                    f"write judged {atom.pred}(...) = V")
                if not asks_value and atom.value is not IMPLICIT:
                    raise LangError(r.where, f"{atom.pred} is answered yes or no")
            elif atom.pred in program.facts:
                arity = len(program.facts[atom.pred].atom.args)
            elif atom.pred in concluded:
                arity = concluded[atom.pred]
            elif atom.pred in program.judgments:
                raise LangError(r.where, f"{atom.pred} is a judgment; write 'judged {atom.pred}(...)'")
            else:
                raise LangError(r.where, f"nothing declares or concludes {atom.pred}")
            if arity != len(atom.args):
                raise LangError(r.where, f"{atom.pred} takes {arity} argument(s)")
        check_targets(r, by_label)
        if r.key is not NOTHING:            # a contradiction speaks of no one in particular
            check_parties(r)

    program.demand = infer_demand(program)
    for p in program.demand:
        if p in program.terms:
            program.terms[p].given = True
    for r in (*program.rules, *denials):
        check_safety(r, program.demand)
        check_singletons(r)
    check_attack_cycles(program, by_label)
    close_priorities(program, by_label)
    program.order = dependency_order(program)
    for r in program.rules:
        check_over(program, r)

    for what, table in ((program.events, program.facts), (program.answers, program.judgments),
                        (program.challenges, program.judgments)):
        for item in what:
            if item.atom.pred not in table:
                raise LangError(item.where, f"{item.atom.pred} is not declared")
            if len(item.atom.args) != len(table[item.atom.pred].atom.args):
                raise LangError(item.where, f"wrong number of arguments to {item.atom.pred}")
    for a in program.assumptions:
        d = program.terms.get(a.atom.pred)
        if d is None or not d.stub:
            raise LangError(a.where, f"only a stub may be assumed, and {a.atom.pred} is not one")
        if len(a.atom.args) != len(d.atom.args):
            raise LangError(a.where, f"wrong number of arguments to {a.atom.pred}")
    for e in program.expects:
        table = program.judgments if e.kind == "asks" else {**program.facts, **concluded}
        if e.atom.pred not in table:
            raise LangError(e.where, f"nothing declares or concludes {e.atom.pred}")
    check_types(program)


def declared(program, pred):
    return (program.facts.get(pred) or program.terms.get(pred) or program.judgments.get(pred))


def type_trouble(decl, atom, with_value=True) -> str | None:
    """Why the written values of an atom do not fit its declaration, or None."""
    if decl is None or len(atom.args) != len(decl.atom.args):
        return None
    pairs = list(zip(decl.atom.args, decl.types or (None,) * len(atom.args), atom.args))
    if with_value and isinstance(decl.atom.value, Var):
        pairs.append((decl.atom.value, decl.value_type, atom.value))
    for param, typ, given in pairs:
        if isinstance(given, Lit) and given.value is not ANY:
            why = mismatch(param.name, typ, given.value)
            if why:
                return f"{atom.pred}: {why}"
    return None


def check_types(program: Program):
    """Every value written down fits the declared type of its place."""
    def need(where, decl, atom, with_value=True):
        why = type_trouble(decl, atom, with_value)
        if why:
            raise LangError(where, f"{why}")

    for e in program.events:
        need(e.where, program.facts.get(e.atom.pred), e.atom)
    for a in program.assumptions:
        need(a.where, program.terms.get(a.atom.pred), a.atom)
    for a in (*program.answers, *program.challenges):
        need(a.where, program.judgments.get(a.atom.pred), a.atom, with_value=False)
    for a in program.answers:
        d = program.judgments.get(a.atom.pred)
        if d is None:
            continue
        if d.asks_value:
            if isinstance(a.answer, bool):
                raise LangError(a.where, f"{a.atom.pred} is answered with a value, not yes or no")
            need(a.where, d, Atom(a.atom.pred, a.atom.args, Lit(a.answer)))
        elif not isinstance(a.answer, bool):
            raise LangError(a.where, f"an answer is yes or no")
    for e in program.expects:
        need(e.where, declared(program, e.atom.pred), e.atom, e.kind == "value")
    for r in (*program.rules, *(c.as_rule() for c in program.contradictions)):
        # A value written in a premise that cannot fit could never match.
        for atom in [a for a, _ in rule_atoms(r)] + ([r.head] if r.head else []):
            need(r.where, declared(program, atom.pred), atom)
        need(r.where, declared(program, r.key.pred), r.key, with_value=False)


def head_unbound(r: Rule, demand=frozenset()) -> set:
    """The variables of a rule's key that its premises give no value to. An argument written as
    `Y - 1` gives Y none, and nor does reading a term worked out for the arguments it is given."""
    if r.head is None:
        return set()
    bound, needed, key = set(), set(), variables(r.key)
    for lit in r.body:
        for atom, _ in lit_atoms(lit):     # reading such a term before its arguments are known
            if atom.pred in demand:
                needed |= (set().union(*map(variables, atom.args)) - bound) & key
        if isinstance(lit, Atom):
            if lit.pred in demand:
                bound |= variables(lit.value) if isinstance(lit.value, Var) else set()
            else:
                bound |= {a.name for a in (*lit.args, lit.value) if isinstance(a, Var)}
        else:
            bound |= binds(lit)
    return needed | (key - bound)


def infer_demand(program) -> set:
    """The predicates worked out for the arguments they are read with, when they are read: those
    with a rule whose premises leave an argument of its conclusion without a value, as a function
    of its arguments does (`factor(B, Y) = ...`), and so on to those that take theirs only from
    such a term. Only a declared term, or a conclusion something reads, can be one; any other rule
    that leaves its conclusion without a value is refused, as it always was."""
    read = {a.pred for r in program.rules for a, role in rule_atoms(r) if role == "read"}
    read |= {a.pred for c in program.contradictions for a, role in body_atoms(c) if role == "read"}
    read |= {e.atom.pred for e in program.expects}
    demand: set = set()
    while True:
        more = set(demand)
        for r in program.rules:
            p = r.key.pred
            decl = program.terms.get(p)
            if p not in more and head_unbound(r, more) and (p in read or decl is not None) \
                    and p != "owes" and p not in program.facts \
                    and not (decl is not None and decl.over is not None):
                more.add(p)
        if more == demand:
            return demand
        demand = more


def check_safety(r: Rule, demand=frozenset()):
    """Reading the body top to bottom, every variable is bound before it is used. A term worked
    out for the arguments it is read with has them from the start, and is read only with all of
    them. A term's value read in an expression is read with all its arguments, and only where it
    is an expression's: in a condition, the conclusion's value, or its due date."""
    bound: set = set().union(*map(variables, r.key.args)) if r.key.pred in demand else set()

    def need(names, what):
        missing = names - bound
        if missing:
            raise LangError(r.where, f"in {r.label}, {', '.join(sorted(missing))} "
                            f"has no value in {what}")

    def no_lookups(x, where):
        for y in lookups(x) if x is not None else ():
            raise LangError(r.where, f"in {r.label}, {y.pred}(...) is read in {where}: read it "
                            "as a premise of its own, or in a condition")

    def check_lookups(x):
        for y in lookups(x):
            if any(isinstance(a, Wild) for a in y.args):
                raise LangError(r.where, f"in {r.label}, {y.pred}(...) is read for its value, "
                                "so with all its arguments")

    def check_sums(x):
        check_lookups(x)
        for s in sums(x):
            local = variables(s.atom)
            for a in (*s.atom.args, s.atom.value):
                no_lookups(a, f"what {s.kind} of reads")
            for w in s.where:
                need(variables(w) - local, "a sum")
            if s.by is not None:
                need(variables(s.by) - local, f"what the latest is by")

    def need_given(atom):
        if atom.pred in demand:
            if any(isinstance(a, Wild) for a in atom.args):
                raise LangError(r.where, f"in {r.label}, {atom.pred} is worked out for the "
                                "arguments it is read with, so it is read with all of them")
            need(set().union(*map(variables, atom.args)), f"{atom.pred}, which is worked out "
                 "for the arguments it is read with")

    for a in r.key.args:
        no_lookups(a, "the arguments of the conclusion")
    no_lookups(r.at, "the date it is in force at")
    for lit in r.body:
        for atom, _ in lit_atoms(lit):
            need_given(atom)
        if isinstance(lit, (Atom, Not, Judged)):
            atom = lit if isinstance(lit, Atom) else lit.atom
            for a in (*atom.args, atom.value):
                no_lookups(a, f"the arguments of {atom.pred}")
        if isinstance(lit, Atom):
            for a in (*lit.args, lit.value):
                if not isinstance(a, Var):
                    need(variables(a), lit.pred)
        elif isinstance(lit, Not):
            if not lit.where:
                need(variables(lit.atom), f"not {lit.atom.pred}")
            for w in lit.where:
                check_sums(w)
                need(variables(w) - variables(lit.atom), f"not {lit.atom.pred}")
        elif isinstance(lit, Judged):
            need(set().union(*map(variables, lit.atom.args)), f"judged {lit.atom.pred}")
            if not isinstance(lit.atom.value, Var):
                need(variables(lit.atom.value), f"judged {lit.atom.pred}")
        elif isinstance(lit, Cmp):
            check_sums(lit)
            need(variables(lit.right), "a comparison")
            if not binds(lit):
                need(variables(lit.left), "a comparison")
        elif isinstance(lit, (Either, Both)):
            check_sums(lit)
            need(variables(lit), "a condition joined by and or or")
        bound |= binds(lit)
    # A rule that only takes another out of play may leave the key's other arguments to whatever
    # that rule concludes.
    if r.head is not None:
        check_sums(r.head.value)
    need(variables(r.head) if r.head else variables(r.key) & bound, "the conclusion")
    if r.due is not None:
        check_sums(r.due)
        need(variables(r.due), "the due date")
    if r.at is not None:
        need(variables(r.at), "the date it is in force at")


def first_read(r: Rule, preds) -> int:
    """Where the rule first reads one of preds (a name, or a collection of names), or the length
    of its body if it reads none."""
    preds = {preds} if isinstance(preds, str) else set(preds)
    return next((i for i, lit in enumerate(r.body)
                 if any(a.pred in preds and role == "read" for a, role in lit_atoms(lit))),
                len(r.body))


def check_over(program, r: Rule):
    """A rule for something that rests on itself, or on the terms worked out with it, over time
    must know the time before it looks at any of them."""
    decl = program.terms.get(r.key.pred)
    if decl is None or decl.over is None:
        return
    group = program.groups.get(r.key.pred, (r.key.pred,))
    split = first_read(r, group)
    if split == len(r.body):
        return
    bound = set().union(*map(binds, r.body[:split]))
    time = r.key.args[decl.over]
    if not variables(time) <= bound or isinstance(time, Wild):
        read = next(a.pred for a, role in lit_atoms(r.body[split]) if a.pred in group)
        raise LangError(r.where, f"{r.label} reads {read} before it knows "
                        f"{show_expr(time, {})}, the time it rests on earlier values of")


def check_parties(r: Rule):
    """A contract speaks only of its own parties: they are the first two arguments."""
    if r.ruleset.kind != "contract":
        return
    for a in r.key.args[:2]:
        if not (isinstance(a, Lit) and a.value in r.ruleset.parties):
            raise LangError(r.where, f"a contract between "
                            f"{' and '.join(map(str, r.ruleset.parties))} can only speak of them")
    if len(r.key.args) < 2:
        raise LangError(r.where, f"{r.key.pred} does not say which parties it concerns")


def check_targets(r: Rule, by_label):
    for label in r.targets:
        if label not in by_label:
            raise LangError(r.where, f"there is no rule {label}")
        for t in by_label[label]:
            if t.key.pred != r.key.pred:
                raise LangError(r.where, f"{r.label} speaks of {r.key.pred}, "
                                f"but {label} of {t.key.pred}")
            if r.ruleset.kind == "contract" and t.ruleset.kind == "public" and not t.waivable:
                raise LangError(r.where, f"a contract cannot set aside {label}: "
                                "that rule is not marked waivable")
            if r.ruleset.kind == "contract" and t.ruleset.kind == "contract" \
                    and t.ruleset is not r.ruleset \
                    and set(t.ruleset.parties) != set(r.ruleset.parties):
                raise LangError(r.where, f"{label} is between other parties")


def check_attack_cycles(program, by_label):
    state = {}

    def visit(label, path):
        if state.get(label) == "done":
            return
        if label in path:
            raise LangError("rules override each other in a circle: "
                            + " > ".join(path[path.index(label):] + [label]))
        for r in by_label[label]:
            for t in r.targets:
                visit(t, path + [label])
        state[label] = "done"

    for label in by_label:
        visit(label, [])


def close_priorities(program, by_label):
    """A result that replaces another also prevails over whatever that one would have replaced.

    Only between rules that conclude something. A rule that merely disapplies another does not
    inherit its targets: taking out an exception is meant to bring the general rule back."""
    done = {}

    def closed(label):
        if label not in done:
            done[label] = set()
            for r in by_label[label]:
                for t in r.targets:
                    done[label].add(t)
                    if r.head is not None and any(x.head is not None for x in by_label[t]):
                        done[label] |= {u for u in closed(t)
                                        if any(x.head is not None for x in by_label[u])}
        return done[label]

    for r in program.rules:
        if r.head is not None and r.targets:
            extra = set().union(*(closed(t) for t in r.targets
                                  if any(x.head is not None for x in by_label[t])))
            r.targets = tuple(dict.fromkeys((*r.targets, *sorted(
                u for u in extra if any(x.head is not None for x in by_label[u])))))


def dependency_order(program) -> list:
    """Predicates so that each comes after those it rests on. Circular definitions are refused,
    but for terms declared `over` an argument, which may rest on themselves and on each other:
    each such circle is worked out together, a time at a time (program.groups)."""
    deps = {p: set() for p in (*program.facts, *program.terms)}
    over = {p for p, d in program.terms.items() if d.over is not None}
    for r in program.rules:
        deps.setdefault(r.key.pred, set())
        for atom, role in rule_atoms(r):
            if role == "read":
                deps[r.key.pred].add(atom.pred)
    for p in list(deps):
        for d in deps[p]:
            deps.setdefault(d, set())

    # Tarjan's strongly connected components, iteratively, in an order that puts each after
    # those it rests on.
    index, low, on, stack, comps, counter = {}, {}, set(), [], [], [0]

    def strong(root):
        work = [(root, iter(sorted(deps[root])))]
        index[root] = low[root] = counter[0]
        counter[0] += 1
        stack.append(root)
        on.add(root)
        while work:
            node, it = work[-1]
            nxt = next(it, None)
            if nxt is None:
                work.pop()
                if work:
                    low[work[-1][0]] = min(low[work[-1][0]], low[node])
                if low[node] == index[node]:
                    comp = []
                    while True:
                        x = stack.pop()
                        on.discard(x)
                        comp.append(x)
                        if x == node:
                            break
                    comps.append(sorted(comp))
            elif nxt not in index:
                index[nxt] = low[nxt] = counter[0]
                counter[0] += 1
                stack.append(nxt)
                on.add(nxt)
                work.append((nxt, iter(sorted(deps[nxt]))))
            elif nxt in on:
                low[node] = min(low[node], index[nxt])

    for p in deps:
        if p not in index:
            strong(p)
    order, groups = [], {}
    for comp in comps:
        circular = len(comp) > 1 or comp[0] in deps[comp[0]]
        if circular and not all(p in over for p in comp):
            raise LangError("circular definition: " + circle(comp, deps, over))
        if circular or comp[0] in over:
            for p in comp:
                groups[p] = tuple(comp)
        order += comp
    program.groups = groups
    return order


def circle(comp, deps, over) -> str:
    """A way round a circle of predicates, through one not declared `over` if there is one."""
    inside = set(comp)
    start = next((p for p in comp if p not in over), comp[0])
    back = {start: None}
    queue = [start]
    while queue:
        node = queue.pop(0)
        for d in sorted(deps[node]):
            if d == start:
                path = [node]
                while back[path[-1]] is not None:
                    path.append(back[path[-1]])
                return " <- ".join([start] + path[::-1][1:] + [start]) if node != start \
                    else f"{start} <- {start}"
            if d in inside and d not in back:
                back[d] = node
                queue.append(d)
    return " <- ".join(comp)
