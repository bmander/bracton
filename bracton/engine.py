"""Derivation: from facts and rules to conclusions, each with the reasons for it.

Every predicate is worked out once, after the predicates it rests on. For each key (a
predicate and its arguments) all the rules that speak about it are collected; those that a
prevailing rule takes out are removed; what is left is the conclusion.

There are three outcomes, not two. A conclusion may hold, not hold, or be *undecided*,
because it turns on a judgment nobody has made, a fact the parties dispute, or two rules
that conflict with neither prevailing. The engine never guesses at an undecided matter; it
carries the open issue forward to whatever depends on it. An issue that cannot make a
difference, because some other rule settles the matter, is dropped on the way.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import date

from .lang import (IMPLICIT, Answer, Atom, first_read, Bin, Call, Cmp, Event, Judged, Lit, Not, Program, Rule, Sum,
                   Unencoded, Var, Wild, show_expr)
from .types import mismatch
from .where import Said
from .values import ANY, UNKNOWN, Quantity, Symbol, ValueProblem, arith, call, compare, show
from fractions import Fraction
from functools import reduce

IN, OUT, UNDECIDED, DEFEATED = "in", "out", "undecided", "defeated"


def show_key(pred, args, value=True) -> str:
    text = f"{pred}({', '.join(show(a) for a in args)})"
    return text if value is True else f"{text} = {show(value) if value is not UNKNOWN else '?'}"


@dataclass(frozen=True)
class Issue:
    kind: str                   # judgment | disputed | conflict | gap | error
    pred: str
    args: tuple
    text: str


# ---- what a step of a proof rests on

@dataclass
class Read:
    inst: "Instance"


@dataclass
class Absent:
    pred: str
    pattern: tuple              # None stands for anything
    where: str = ""


@dataclass
class Decision:
    pred: str
    args: tuple
    wanted: bool
    answer: Answer | None


@dataclass
class Test:
    text: str


@dataclass
class Missing:
    """A table with no row for the key, where its law is not encoded."""
    pred: str
    args: tuple


@dataclass
class Total:
    pred: str
    insts: list
    value: object
    kind: str = "sum"


@dataclass
class Instance:
    """One rule (or one attested event) speaking about one key."""
    pred: str
    args: tuple
    value: object               # None if the rule only takes another out of play
    rule: Rule | None
    status: str
    premises: list = field(default_factory=list)
    issues: frozenset = frozenset()
    reason: str = ""            # why it is out
    env: dict = field(default_factory=dict)
    due: date | None = None
    event: Event | None = None
    defeated_by: "Instance | None" = None
    final: str = ""

    def __str__(self):
        return show_key(self.pred, self.args, True if self.value is None else self.value)


@dataclass
class Cell:
    instances: list
    holding: list = field(default_factory=list)     # IN or UNDECIDED, with a value

    @property
    def winner(self) -> Instance | None:
        return self.holding[0] if self.holding and self.holding[0].final == IN else None

    @property
    def undecided(self) -> bool:
        return bool(self.holding) and self.winner is None

    @property
    def issues(self) -> frozenset:
        return frozenset().union(*(i.issues for i in self.holding))


class Step:
    """The state of matching one rule's body."""

    def __init__(self, env=None, premises=None, issues=frozenset()):
        self.env = env or {}
        self.premises = premises or []
        self.issues = issues

    def copy(self):
        return Step(dict(self.env), list(self.premises), self.issues)


def gap(pred, args, gloss) -> Issue:
    return Issue("gap", pred, args, f"not encoded: {gloss}: {show_key(pred, args)}")


# ---- aggregates

class Nothing(Exception):
    """An aggregate other than a sum or count of no matches: the premise does not hold."""


def aggregate(kind, values, keys=(), of=""):
    if kind == "sum":
        total = Fraction(0)
        for v in values:
            total = arith("+", total, v)
        return total
    if kind == "count":
        return Fraction(len(values))
    if not values:
        raise Nothing(f"no {of} to take the {kind} of")
    if UNKNOWN in values or UNKNOWN in keys:
        return UNKNOWN
    if kind in ("min", "max"):
        return reduce(lambda a, b: call(kind, [a, b]), values)
    # latest: the value of the match latest by the key; matches tied for latest must agree
    top = reduce(lambda a, b: call("max", [a, b]), keys)
    found = {v for v, k in zip(values, keys) if compare("=", k, top)}
    if len(found) > 1:
        raise ValueProblem(f"more than one latest, with different values: {', '.join(map(show, found))}")
    return found.pop()


class Model:
    def __init__(self, program: Program, as_of: date | None = None,
                 suppose: dict | None = None):
        """suppose: hypothetical answers, {(judgment, args): bool}."""
        self.program, self.as_of = program, as_of
        self.suppose = suppose or {}
        self.warnings: list[str] = list(program.warnings)
        self.asked: set[Issue] = set()      # every open judgment met, needed or not
        self.tables: dict[str, dict[tuple, Cell]] = {}
        self._indexes: dict[tuple, dict] = {}
        self._now: dict = {}                # a predicate resting on itself: the time being worked out
        self.answers = self._accept_answers()
        self.contested = self._accept_challenges()
        self._run()

    # ---- what counts as established

    def _in_time(self, item):
        return self.as_of is None or item.on <= self.as_of

    def _resolve_party(self, pattern, decl, args):
        if isinstance(pattern, Lit):
            return pattern.value
        for p, a in zip(decl.atom.args, args):
            if p == pattern:
                return a
        return None

    def _accept_events(self):
        merged: dict[tuple, Event] = {}
        for e in self.program.events:
            if not self._in_time(e):
                continue
            decl = self.program.facts[e.atom.pred]
            args = tuple(a.value for a in e.atom.args)
            values = dict(zip([getattr(a, "name", None) for a in decl.atom.args], args))
            if isinstance(decl.atom.value, Var):
                values[decl.atom.value.name] = e.atom.value.value
            elif e.atom.value != Lit(True):
                self.warnings.append(Said(e.where, f"{e.atom.pred} does not take a value; ignored"))
                continue
            competent = {self._resolve_party(p, decl, args) for p in decl.attesters}
            if not competent & {who for who, _ in e.attested}:
                names = ", ".join(str(who) for who, _ in e.attested)
                self.warnings.append(Said(
                    e.where, f"{show_key(e.atom.pred, args)} ignored: {names} cannot attest it, "
                             f"only {' or '.join(sorted(map(show, competent)))}"))
                continue
            key = (e.atom.pred, args, e.atom.value.value)
            if key in merged:
                old = merged[key]
                merged[key] = Event(old.atom, min(old.on, e.on), old.attested + tuple(
                    a for a in e.attested if a not in old.attested), old.where)
            else:
                merged[key] = e
        return merged

    def _accept_answers(self):
        answers: dict[tuple, Answer] = {}
        settled = set()
        for a in sorted(self.program.answers, key=lambda a: a.on):
            if not self._in_time(a):
                continue
            decl = self.program.judgments[a.atom.pred]
            args = tuple(x.value for x in a.atom.args)
            key = (a.atom.pred, args)
            if a.for_ == self._resolve_party(decl.settled_by, decl, args):
                answers[key] = a
                settled.add(key)
            elif a.for_ == self._resolve_party(decl.answered_by, decl, args):
                if key not in settled:
                    answers[key] = a
            else:
                self.warnings.append(Said(a.where, f"{show_key(*key)} ignored: "
                                                   f"{show(a.for_)} may not answer it"))
        self._settled = settled
        return answers

    def _accept_challenges(self):
        contested = {}
        for c in self.program.challenges:
            if not self._in_time(c):
                continue
            decl = self.program.judgments[c.atom.pred]
            args = tuple(x.value for x in c.atom.args)
            key = (c.atom.pred, args)
            if c.by != self._resolve_party(decl.open_to, decl, args):
                self.warnings.append(Said(c.where, f"{show_key(*key)}: it is not open to "
                                                   f"{show(c.by)} to challenge it"))
            elif key in self.answers and key not in self._settled:
                contested.setdefault(key, []).append(c)
        return contested

    def answer_to(self, pred, args):
        """(yes/no/None, the recorded Answer if there is one)"""
        if (pred, args) in self.suppose:
            return self.suppose[pred, args], None
        a = self.answers.get((pred, args))
        return (a.answer, a) if a else (None, None)

    def question(self, pred, args) -> str:
        decl = self.program.judgments[pred]
        text = decl.question
        for p, a in zip(decl.atom.args, args):
            if isinstance(p, Var):
                text = text.replace("{" + p.name + "}", show(a))
        return text

    # ---- running

    def _run(self):
        by_pred: dict[str, list[Rule]] = {}
        for r in self.program.rules:
            by_pred.setdefault(r.key.pred, []).append(r)
        by_key: dict[str, dict[tuple, list[Instance]]] = {}
        for (pred, args, value), e in self._accept_events().items():
            by_key.setdefault(pred, {}).setdefault(args, []).append(
                Instance(pred, args, value, None, IN, event=e))
        for pred in self.program.order:
            found = by_key.get(pred, {})
            decl = self.program.terms.get(pred)
            if decl is not None and decl.over is not None:
                self._run_over_time(pred, decl.over, self._targets_first(by_pred.get(pred, [])))
                continue
            for rule in self._targets_first(by_pred.get(pred, [])):
                for inst in self._fire(rule, found):
                    found.setdefault(inst.args, []).append(inst)
            self.tables[pred] = {k: self._settle(pred, k, v) for k, v in found.items()}

    def _run_over_time(self, pred, k, rules):
        """Something that rests on itself at earlier times: each time in turn, from the earliest,
        each seeing only the times before it."""
        self.tables[pred] = {}
        pending, keyless = [], []
        for rule in rules:
            split = first_read(rule, pred)
            for step, failed in self._match(rule.body[:split], 0, Step()):
                try:
                    pending.append((self._eval(rule.key.args[k], step), (rule, step, failed, split)))
                except KeyError:        # takes another out of play, for keys that rule gives
                    keyless.append((rule, step, failed, split))
                except ValueProblem as e:
                    self.warnings.append(Said(rule.where, f"{rule.label}: {e}"))
        by_time: dict = {}
        for t, item in pending:
            if t is not UNKNOWN:
                by_time.setdefault(t, []).append(item)
        for t in sorted(by_time):
            self._now[pred] = t
            found: dict = {}
            for rule, step, failed, split in by_time[t] + keyless:
                for step2, failed2 in ([(step.copy(), failed)] if failed else
                                       self._match(rule.body, split, step.copy())):
                    for inst in self._fire_matched(rule, step2, failed2, found):
                        if compare("=", inst.args[k], t):
                            found.setdefault(inst.args, []).append(inst)
            for args, insts in found.items():
                self.tables[pred][args] = self._settle(pred, args, insts)
            for where in [w for w in self._indexes if w[0] == pred]:
                del self._indexes[where]
        self._now.pop(pred, None)

    def cells(self, pred) -> dict:
        return self.tables.get(pred, {})

    def cell(self, pred, args) -> Cell | None:
        return self.tables.get(pred, {}).get(args)

    @staticmethod
    def _targets_first(rules):
        """A rule after those it takes out of play, so that it can speak of what they conclude."""
        by_label = {}
        for r in rules:
            by_label.setdefault(r.label, []).append(r)
        out, done = [], set()

        def visit(r):
            if id(r) in done:
                return
            done.add(id(r))
            for t in r.targets:
                for target in by_label.get(t, []):
                    visit(target)
            out.append(r)

        for r in rules:
            visit(r)
        return out

    def _from_targets(self, rule, step, found):
        """For a rule that only takes others out of play: the keys they conclude that fit its own."""
        for args, insts in found.items():
            if not any(i.rule is not None and i.rule.label in rule.targets for i in insts):
                continue
            env = dict(step.env)
            if all(self._unify(p, a, env) for p, a in zip(rule.key.args, args)):
                nxt = step.copy()
                nxt.env = env
                yield args, nxt

    def _fire(self, rule: Rule, found):
        for step, failed in self._match(rule.body, 0, Step()):
            yield from self._fire_matched(rule, step, failed, found)

    def _fire_matched(self, rule: Rule, step, failed, found):
        try:
            keyed = [(tuple(ANY if isinstance(a, Wild) else self._eval(a, step)
                            for a in rule.key.args), step)]
        except KeyError:
            if rule.head is not None:
                return                  # failed before it said what it was about
            keyed = list(self._from_targets(rule, step, found))
        except ValueProblem as e:
            self.warnings.append(Said(rule.where, f"{rule.label}: {e}"))
            return
        for args, step in keyed:
            yield self._instance(rule, step, failed, args)

    def _instance(self, rule, step, failed, args):
        status, reason = (OUT, failed) if failed else (IN, "")
        if not failed and not self._in_force(rule, step):
            status, reason = OUT, "not in force on that date"
        value = due = None
        try:
            if rule.head is not None and status != OUT \
                    and isinstance(rule.head.value, Unencoded):
                value = UNKNOWN
                step.issues |= {gap(rule.key.pred, args, rule.gloss or rule.label)}
            elif rule.head is not None and status != OUT:
                value = self._eval(rule.head.value, step)
                term = self.program.terms.get(rule.key.pred)
                if term is not None and value is not UNKNOWN:
                    trouble = mismatch(getattr(term.atom.value, "name", "its value"),
                                       term.value_type, value)
                    if trouble:
                        raise ValueProblem(trouble)
                if rule.key.pred == "owes" and value is not UNKNOWN \
                        and not (isinstance(value, Quantity) and value.unit is not None):
                    raise ValueProblem(f"an obligation is an amount in one unit, "
                                       f"not {show(value)}")
                if rule.due is not None:
                    due = self._eval(rule.due, step)
        except ValueProblem as e:
            step.issues |= {Issue("error", rule.key.pred, args, f"{rule.label}: {e}")}
            value = UNKNOWN
        if status == IN and step.issues:
            status = UNDECIDED
        return Instance(rule.key.pred, args, value, rule, status, step.premises,
                        step.issues, reason, step.env, due)

    def _in_force(self, rule, step):
        if not rule.periods:
            return True
        at = self._eval(rule.at, step)
        return any((s is None or s <= at) and (u is None or at <= u) for s, u in rule.periods)

    def _match(self, body, i, step: Step):
        """Yield (step, None) for each way the body holds or may hold, and (step, reason) for
        each way it got as far as a test and failed it."""
        if i == len(body):
            yield step, None
            return
        lit = body[i]
        if isinstance(lit, Atom):
            sure = set()
            try:
                hits = list(self._lookup(lit, step.env))
            except ValueProblem as e:
                self.warnings.append(f"{lit.pred}: {e}")
                yield step, str(e)
                return
            if not hits:
                missing = self._missing_row(lit, step)
                if missing is not None:
                    yield from self._match(body, i + 1, missing)
                    return
            if any(isinstance(a, Wild) for a in (*lit.args, lit.value)):
                hits.sort(key=lambda hit: hit[0].final != IN)
            for inst, env in hits:
                # One witness is enough: the same bindings again would prove the same thing.
                bindings = tuple(env.items())
                if bindings in sure:
                    continue
                if inst.final == IN:
                    sure.add(bindings)
                nxt = step.copy()
                nxt.env = env
                nxt.premises.append(Read(inst))
                nxt.issues |= inst.issues
                yield from self._match(body, i + 1, nxt)
            return
        step = step.copy()
        failure = None
        try:
            if isinstance(lit, Judged):
                args = tuple(self._eval(a, step) for a in lit.atom.args)
                got, answer = self.answer_to(lit.atom.pred, args)
                step.premises.append(Decision(lit.atom.pred, args, lit.wanted, answer))
                valued = lit.atom.value is not IMPLICIT
                if got is None:
                    issue = Issue("judgment", lit.atom.pred, args,
                                  self.question(lit.atom.pred, args))
                    self.asked.add(issue)
                    step.issues |= {issue}
                    if valued and isinstance(lit.atom.value, Var):
                        step.env.setdefault(lit.atom.value.name, UNKNOWN)
                elif valued:
                    if not self._unify(lit.atom.value, got, step.env):
                        failure = f"{show_key(lit.atom.pred, args)} was judged {show(got)}"
                elif got != lit.wanted:
                    failure = f"{show_key(lit.atom.pred, args)} was judged {show(got)}"
            elif isinstance(lit, Not):
                hits = []
                for inst, env in self._lookup(lit.atom, step.env):
                    verdicts = self._verdicts(lit.where, env)
                    if not any(v is False for v in verdicts):
                        hits.append((inst, any(v is UNKNOWN for v in verdicts)))
                pattern = tuple(
                    None if isinstance(a, Wild) or isinstance(a, Var) and a.name not in step.env
                    else self._eval(a, step) for a in lit.atom.args)
                sure = [inst for inst, unsure in hits if inst.final == IN and not unsure]
                gap = None if hits else self._missing_row(lit.atom, step)
                if gap is not None:
                    step = gap
                elif sure:
                    step.premises.append(Read(sure[0]))
                    failure = str(sure[0])
                else:
                    for inst, _ in hits:
                        step.issues |= inst.issues
                    step.premises.append(Absent(lit.atom.pred, pattern, " and ".join(
                        show_expr(w, step.env) for w in lit.where)))
            else:
                right = self._eval(lit.right, step)
                if lit.op == "=" and isinstance(lit.left, Var) and lit.left.name not in step.env:
                    step.env[lit.left.name] = right
                else:
                    left = self._eval(lit.left, step)
                    text = f"{self._show_side(lit.left, left)} {lit.op} " \
                           f"{self._show_side(lit.right, right)}"
                    step.premises.append(Test(text))
                    if compare(lit.op, left, right) is False:
                        failure = f"not {text}"
        except Nothing as e:
            failure = str(e)
        except ValueProblem as e:
            # Unable to say whether it holds: carry on, with the trouble recorded.
            step.issues |= {Issue("error", "", (), str(e))}
            if isinstance(lit, Cmp) and lit.op == "=" and isinstance(lit.left, Var):
                step.env.setdefault(lit.left.name, UNKNOWN)
        if failure:
            yield step, failure
        else:
            yield from self._match(body, i + 1, step)

    @staticmethod
    def _show_side(expr, value):
        text = "?" if value is UNKNOWN else show(value)
        return f"{expr.name} {text}" if isinstance(expr, Var) else text

    def candidates(self, pred, patterns, env):
        """The cells that could match: all of them, or fewer where a party, name or date is known."""
        table = self.tables.get(pred, {})
        known = {}
        for i, p in enumerate(patterns):
            v = p.value if isinstance(p, Lit) else env.get(p.name) if isinstance(p, Var) else None
            if isinstance(v, (Symbol, date)):
                known[i] = v
        if not known or len(table) < 8:
            return list(table.items())
        where = (pred, tuple(known))
        if where not in self._indexes:
            index: dict[tuple, list] = {}
            for args, cell in table.items():
                key = tuple(args[i] for i in known)
                # an argument not known yet might turn out to be anything
                index.setdefault(None if UNKNOWN in key or ANY in key else key, []).append((args, cell))
            self._indexes[where] = index
        index = self._indexes[where]
        return index.get(tuple(known.values()), []) + index.get(None, [])

    def _lookup(self, atom: Atom, env):
        now = self._now.get(atom.pred)
        if now is not None:
            decl = self.program.terms[atom.pred]
            at = atom.args[decl.over]
            if not isinstance(at, Wild) and (not isinstance(at, Var) or at.name in env):
                when = self._eval(at, Step(env))
                if when is not UNKNOWN and compare(">=", when, now):
                    raise ValueProblem(f"{atom.pred} at {show(when)} rests on itself at "
                                       f"{show(now)}: only earlier values may be read")
        hits = []
        for args, cell in self.candidates(atom.pred, atom.args, env):
            bound = dict(env)
            if not all(self._unify(p, a, bound) for p, a in zip(atom.args, args)):
                continue
            for inst in cell.holding:
                with_value = dict(bound)
                if self._unify(atom.value, inst.value, with_value):
                    key = tuple(self._eval(p, Step(with_value)) if a is ANY and not isinstance(p, Wild)
                                and (not isinstance(p, Var) or p.name in env) else a
                                for p, a in zip(atom.args, args))
                    hits.append((ANY in args, key, inst, with_value))
        # A row for any value of an argument gives way to one for this value.
        exact = {key for wild, key, _, _ in hits if not wild}
        return [(inst, env) for wild, key, inst, env in hits if not (wild and key in exact)]

    def _missing_row(self, atom: Atom, step):
        """Where a table whose law is not encoded beyond its rows has none for the key: a gap."""
        gloss = self.program.gap_tables.get(atom.pred)
        if gloss is None or any(isinstance(a, Wild) for a in atom.args):
            return None
        try:
            args = tuple(self._eval(a, step) for a in atom.args)
        except (KeyError, ValueProblem):
            return None
        if UNKNOWN in args or self.cell(atom.pred, args) is not None:
            return None
        nxt = step.copy()
        nxt.issues |= {gap(atom.pred, args, gloss)}
        if isinstance(atom.value, Var) and atom.value.name not in nxt.env:
            nxt.env[atom.value.name] = UNKNOWN
        nxt.premises.append(Missing(atom.pred, args))
        return nxt

    def _unify(self, pattern, value, env) -> bool:
        if isinstance(pattern, Wild) or value is ANY:
            return True
        if isinstance(pattern, Var) and pattern.name not in env:
            env[pattern.name] = value
            return True
        wanted = self._eval(pattern, Step(env))
        return wanted is UNKNOWN or value is UNKNOWN or compare("=", wanted, value)

    def _eval(self, e, step: Step):
        if isinstance(e, Lit):
            return e.value
        if isinstance(e, Var):
            return step.env[e.name]
        if isinstance(e, Bin):
            return arith(e.op, self._eval(e.left, step), self._eval(e.right, step))
        if isinstance(e, Call):
            return call(e.fn, [self._eval(a, step) for a in e.args])
        if isinstance(e, Sum):
            return self._sum(e, step)
        raise ValueProblem("_ has no value")

    def _verdicts(self, where, env):
        return [compare(c.op, self._eval(c.left, Step(env)), self._eval(c.right, Step(env)))
                for c in where]

    def _sum(self, e: Sum, step: Step):
        insts, unsure, keys = [], False, []
        for inst, env in self._lookup(e.atom, step.env):
            verdicts = self._verdicts(e.where, env)
            if any(v is False for v in verdicts):
                continue
            insts.append(inst)
            if inst.final == UNDECIDED or any(v is UNKNOWN for v in verdicts):
                unsure = True
                step.issues |= inst.issues
            if e.kind == "latest":
                keys.append(self._eval(e.by, Step(env)))
        total = None                    # if there is nothing to take the min, max or latest of
        try:
            total = UNKNOWN if unsure else aggregate(e.kind, [i.value for i in insts], keys, e.atom.pred)
        finally:
            step.premises.append(Total(e.atom.pred, insts, total, e.kind))
        return total

    # ---- deciding between rules that speak about the same key

    def _settle(self, pred, args, instances) -> Cell:
        def decide(inst: Instance) -> str:
            if inst.final:
                return inst.final
            if inst.status == OUT:
                inst.final = OUT
                return OUT
            maybe = False
            if inst.rule is not None:
                for j in instances:
                    if j.rule is None or inst.rule.label not in j.rule.targets:
                        continue
                    verdict = decide(j)
                    if verdict == IN:
                        inst.final, inst.defeated_by = DEFEATED, j
                        return DEFEATED
                    if verdict == UNDECIDED:
                        maybe = True
                        inst.issues |= j.issues
            inst.final = UNDECIDED if maybe or inst.status == UNDECIDED else IN
            return inst.final

        for inst in instances:
            decide(inst)
        sure = [i for i in instances if i.final == IN and i.value is not None]
        perhaps = [i for i in instances if i.final == UNDECIDED and i.value is not None]
        values = []
        for i in sure:
            if not any(compare("=", v, i.value) for v in values):
                values.append(i.value)
        if len(values) > 1:
            kind = "disputed" if all(i.rule is None for i in sure) else "conflict"
            says = "; ".join(f"{show(i.value)} {self._said_by(i)}" for i in sure)
            issue = Issue(kind, pred, args, f"{show_key(pred, args)}: {says}")
            # No judgment can cure a conflict, so the conflict is all there is to report.
            for i in sure + perhaps:
                i.final, i.issues = UNDECIDED, frozenset({issue})
            return Cell(instances, sure + perhaps)
        if sure:
            rivals = [i for i in perhaps
                      if i.value is UNKNOWN or not compare("=", i.value, values[0])]
            if not rivals:
                return Cell(instances, sure[:1])
            perhaps = sure + rivals
        # Whether any one candidate stands turns on its rivals too, so all share the issues.
        issues = frozenset().union(*(i.issues for i in perhaps))
        for i in perhaps:
            i.final, i.issues = UNDECIDED, issues
        return Cell(instances, perhaps)

    @staticmethod
    def _said_by(inst):
        if inst.rule is not None:
            return f"by {inst.rule.label}"
        return "according to " + ", ".join(
            f"{show(w)} ({how})" if how else show(w) for w, how in inst.event.attested)

    # ---- the state of the system

    def obligations(self) -> list[tuple[tuple, Cell]]:
        out = [(k, c) for k, c in self.cells("owes").items() if c.holding]
        return sorted(out, key=lambda kc: tuple(show(a) for a in kc[0]))

    def all_issues(self) -> set:
        """What anything at all that is undecided turns on, whether or not it is owed."""
        return set().union(*(c.issues for t in self.tables.values() for c in t.values()
                             if c.undecided))

    def open_issues(self) -> list[Issue]:
        """What has to be answered before every obligation is settled."""
        found = set()
        for pred in ("owes", "outstanding"):
            for cell in self.cells(pred).values():
                if cell.undecided:
                    found |= cell.issues
        return sorted(found, key=lambda i: (i.kind, i.pred, tuple(map(show, i.args)), i.text))
