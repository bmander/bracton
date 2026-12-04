"""What can be done with a proof: show it, check it, and compare two of them."""

from __future__ import annotations

from contextlib import contextmanager
from dataclasses import dataclass
from fractions import Fraction

from .engine import (IN, OUT, Absent, Cell, Decision, Instance, Missing, Model, Nothing, Read, Test, Total,
                     Violation, aggregate, show_key)
from .lang import IMPLICIT, Atom, Bin, Both, Call, Cmp, Either, Judged, Lit, Lookup, Not, Sum, Var, Wild, show_expr, variables
from .values import ANY, UNKNOWN, ValueProblem, arith, call, compare, show


def describe_event(e) -> str:
    if not e.attested:
        return "assumed: its law is not encoded" + (f", because {e.because}" if getattr(e, "because", "") else "")
    who = ", ".join(f"{show(w)} ({how})" if how else show(w) for w, how in e.attested)
    return f"attested by {who}, {e.on}"


def describe_answer(model: Model, d: Decision) -> str:
    if d.answer is None:
        got, _ = model.answer_to(d.pred, d.args)
        return f"supposed {show(got)}" if got is not None else "OPEN"
    a = d.answer
    text = f"{show(a.answer)}: judged by {show(a.by)} for {show(a.for_)}, {a.on}"
    for c in model.contested.get((d.pred, d.args), []):
        text += f"; CHALLENGED by {show(c.by)}, {c.on}"
    return text


# ---------------------------------------------------------------- showing

def render(model: Model, inst: Instance | Violation, with_rules=False) -> list:
    """The proof, a line for each step. With with_rules, (line, rule) pairs: the rule a line
    names, if it names one, so that a view can link it to the text it encodes. Of a violation:
    the contradiction, and the proof of each premise it found so."""
    lines: list[str] = []
    rules: list = []

    def say(text, rule=None):
        lines.append(text)
        rules.append(rule)
    seen: set[int] = set()

    def node(inst: Instance, depth: int):
        pad = "  " * depth
        if inst.rule is None:
            say(f"{pad}{inst}    [{describe_event(inst.event)}]")
            return
        say(f"{pad}{inst}    {inst.rule.label}", inst.rule)
        if id(inst) in seen:
            lines[-1] += "  (as above)"
            return
        seen.add(id(inst))
        if inst.rule.gloss:
            say(f"{pad}    “{inst.rule.gloss}”")
        for p in inst.premises:
            premise(p, depth + 1)
        cell = model.cell(inst.pred, inst.args)
        for other in cell.instances:
            if other is inst or other.rule is None:
                continue
            if inst.rule.label in other.rule.targets:
                exception(inst, other, depth + 1)
            elif other.defeated_by is inst:
                say(f"{pad}  prevails over {other.rule.label}"
                             + (f", under which {show(other.value)}"
                                if other.value not in (None, True) else ""), other.rule)

    def exception(inst, other, depth):
        pad = "  " * depth
        if other.final == OUT:
            if other.reason == "not in force on that date":
                return
            say(f"{pad}except under {other.rule.label}?  no: {other.reason}", other.rule)
            for p in other.premises:
                if isinstance(p, Decision):
                    premise(p, depth + 1)
        elif other.defeated_by is not None:
            say(f"{pad}except under {other.rule.label}?  "
                f"no: that is set aside by {other.defeated_by.rule.label}", other.defeated_by.rule)
            g = other.defeated_by.rule.gloss
            if g:
                say(f"{pad}    “{g}”")
            for p in other.defeated_by.premises:
                premise(p, depth + 1)
        else:
            say(f"{pad}except under {other.rule.label}?  OPEN", other.rule)
            for p in other.premises:
                if isinstance(p, Decision):
                    premise(p, depth + 1)

    def premise(p, depth):
        pad = "  " * depth
        if isinstance(p, Read):
            node(p.inst, depth)
        elif isinstance(p, Decision):
            say(f"{pad}{show_key(p.pred, p.args)}?  {describe_answer(model, p)}")
        elif isinstance(p, Absent):
            args = ", ".join("_" if a is None else show(a) for a in p.pattern)
            say(f"{pad}no {p.pred}({args})" + (f" where {p.where}" if p.where else ""))
        elif isinstance(p, Test):
            say(f"{pad}{p.text}")
        elif isinstance(p, Missing):
            say(f"{pad}no row for {show_key(p.pred, p.args)}: not encoded")
        elif isinstance(p, Total):
            if not p.insts:
                say(f"{pad}no {p.pred} to " + ("add up" if p.kind == "sum" else f"take the {p.kind} of"))
            for i in p.insts:
                node(i, depth)

    if isinstance(inst, Violation):
        c = inst.contradiction
        say(f"contradiction {c.label}" + ("" if inst.certain else ", if what is open goes so"), c)
        if c.gloss:
            say(f"    “{c.gloss}”")
        for p in inst.premises:
            premise(p, 1)
    else:
        node(inst, 0)
    return list(zip(lines, rules)) if with_rules else lines


def decisions_in(model: Model, inst: Instance) -> list[Decision]:
    """Every human judgment a conclusion rests on, including those that ruled an exception out."""
    out, seen = [], set()

    def visit(inst):
        if id(inst) in seen:
            return
        seen.add(id(inst))
        for p in inst.premises:
            if isinstance(p, Decision):
                if not any((d.pred, d.args) == (p.pred, p.args) for d in out):
                    out.append(p)
            elif isinstance(p, Read):
                visit(p.inst)
            elif isinstance(p, Total):
                for i in p.insts:
                    visit(i)
        if inst.rule is None:
            return
        cell = model.cell(inst.pred, inst.args)
        for other in cell.instances if cell else []:
            # An exception set aside by another rule does not matter, whatever was judged.
            if other.rule and inst.rule.label in other.rule.targets and other.defeated_by is None:
                visit(other)

    visit(inst)
    return out


def facts_in(inst: Instance) -> list[Instance]:
    out, seen = [], set()

    def visit(inst):
        if id(inst) in seen:
            return
        seen.add(id(inst))
        if inst.rule is None:
            out.append(inst)
        for p in inst.premises:
            if isinstance(p, Read):
                visit(p.inst)
            elif isinstance(p, Total):
                for i in p.insts:
                    visit(i)

    visit(inst)
    return out


# ---------------------------------------------------------------- checking

class NoValue(Exception):
    """A term read in a condition has no value there, so that comparison does not hold."""


class BadProof(Exception):
    pass


def verify(model: Model, inst: Instance):
    """Check each step of a proof against the text of the rule it cites.

    This is separate from the search that found the proof, and does none. It checks every
    step that is there. What it cannot check from the proof alone is that something is
    missing: that a sum left nothing out, that no other exception applied. For absences it
    looks in the model's tables, and so trusts them to be complete.
    """
    done: set[int] = set()
    ledger = {(e.atom.pred, tuple(a.value for a in e.atom.args), e.atom.value.value)
              for e in (*model.program.events, *model.program.assumptions)}

    def step(inst: Instance):
        if id(inst) in done:
            return
        done.add(id(inst))
        if inst.final != IN:
            raise BadProof(f"{inst} is not established")
        if inst.rule is None:
            if (inst.pred, inst.args, inst.value) not in ledger:
                raise BadProof(f"{inst}: no such event or assumption in the ledger")
            return
        rule, env, premises = inst.rule, inst.env, list(inst.premises)
        bound: set[str] = set()     # what the body has given a value to so far
        term = model.program.terms.get(rule.key.pred)
        if term is not None and term.given:     # worked out for the arguments it was read with
            bound = set().union(*map(variables, rule.key.args))

        def take(kind):
            if not premises or not isinstance(premises[0], kind):
                raise BadProof(f"{inst}: {rule.label} needs a {kind.__name__} here")
            return premises.pop(0)

        def value_of(e, direct=False):
            """What an expression comes to, each term it reads taken from the premises in turn;
            or, where nothing was recorded (in an aggregate's or a negation's conditions), from
            the model directly."""
            if isinstance(e, Lit):
                return e.value
            if isinstance(e, Var):
                return env[e.name]
            if isinstance(e, Bin):
                left = value_of(e.left, direct)
                return arith(e.op, left, value_of(e.right, direct))
            if isinstance(e, Call):
                return call(e.fn, [value_of(a, direct) for a in e.args])
            if isinstance(e, Lookup):
                args = tuple(value_of(a, direct) for a in e.args)
                if direct:
                    hits = [i for i, _ in model._lookup(Atom(e.pred, tuple(Lit(a) for a in args), Wild()), {})
                            if i.final == IN]
                    if not hits:
                        raise NoValue
                    return hits[0].value
                if not (premises and isinstance(premises[0], Read) and premises[0].inst.pred == e.pred
                        and all(v is ANY or compare("=", v, a) is True
                                for v, a in zip(premises[0].inst.args, args))):
                    raise NoValue
                got = take(Read).inst
                step(got)
                return got.value
            if isinstance(e, Sum):
                part = take(Total)
                keys = []
                for i in part.insts:
                    if i.pred != e.atom.pred or not agrees((*e.atom.args, e.atom.value),
                                                           (*i.args, i.value), local=True):
                        raise BadProof(f"{inst}: {i} does not belong in the {e.kind}")
                    step(i)
                    if e.kind == "latest":
                        with own_values(e.atom.args, i.args):
                            keys.append(value_of(e.by, direct=True))
                if len({id(i) for i in part.insts}) != len(part.insts):
                    raise BadProof(f"{inst}: something is counted twice")
                return aggregate(e.kind, [i.value for i in part.insts], keys)
            raise BadProof(f"{inst}: cannot evaluate {e}")

        def agrees(patterns, values, local=False):
            for p, v in zip(patterns, values, strict=True):
                if isinstance(p, Wild) or v is ANY or (local and isinstance(p, Var) and p.name not in bound):
                    continue
                if compare("=", value_of(p), v) is not True:
                    return False
            return True

        @contextmanager
        def own_values(patterns, values):
            """A negation's or an aggregate's own variables, taking these values for a while."""
            own = {p.name: v for p, v in zip(patterns, values)
                   if isinstance(p, Var) and p.name not in bound}
            before = {n: env[n] for n in own if n in env}
            env.update(own)
            try:
                yield
            finally:
                for n in own:
                    del env[n]
                env.update(before)

        def holds(c, direct=False):
            """Whether a condition holds: True, False, or UNKNOWN, as the engine decides it."""
            if isinstance(c, Either):
                verdicts = [holds(o, direct) for o in c.options]
                return True if any(v is True for v in verdicts) else \
                    UNKNOWN if any(v is UNKNOWN for v in verdicts) else False
            if isinstance(c, Both):
                verdicts = [holds(p, direct) for p in c.parts]
                return False if any(v is False for v in verdicts) else \
                    UNKNOWN if any(v is UNKNOWN for v in verdicts) else True
            try:
                right = value_of(c.right, direct)
                left = value_of(c.left, direct)
            except NoValue:
                return False
            return compare(c.op, left, right)

        def meets(where, patterns, values):
            """Whether conditions on a negation hold, its own variables taking these values."""
            with own_values(patterns, values):
                return all(holds(c, direct=True) is not False for c in where)

        for lit in rule.body:
            if isinstance(lit, Atom):
                got = take(Read).inst
                if got.pred != lit.pred or not agrees((*lit.args, lit.value),
                                                      (*got.args, got.value)):
                    raise BadProof(f"{inst}: {got} is not what {rule.label} asks for")
                bound |= variables(lit)
                step(got)
            elif isinstance(lit, Not):
                take(Absent)
                patterns = (*lit.atom.args, lit.atom.value)
                known = {n: v for n, v in env.items() if n in bound}
                for args, cell in model.candidates(lit.atom.pred, lit.atom.args, known):
                    if any(agrees(patterns, (*args, i.value), local=True)
                           and meets(lit.where, patterns, (*args, i.value))
                           for i in cell.holding):
                        raise BadProof(f"{inst}: {rule.label} needs there to be no "
                                       f"{show_key(lit.atom.pred, args)}")
            elif isinstance(lit, (Either, Both)):
                verdict = holds(lit)
                take(Test)
                if verdict is not True:
                    raise BadProof(f"{inst}: {show_expr(lit, env)} does not hold")
            elif isinstance(lit, Judged):
                d = take(Decision)
                args = tuple(value_of(a) for a in lit.atom.args)
                got = model.answer_to(d.pred, d.args)[0]
                if lit.atom.value is not IMPLICIT:          # answered with a value
                    if isinstance(lit.atom.value, Var):
                        bound.add(lit.atom.value.name)
                    so = got is not None and compare("=", value_of(lit.atom.value), got) is True
                else:
                    so = got == lit.wanted
                if (d.pred, d.args) != (lit.atom.pred, args) or not so:
                    raise BadProof(f"{inst}: {show_key(lit.atom.pred, args)} was not so judged")
            else:
                right = value_of(lit.right)
                left = value_of(lit.left)
                if lit.op == "=" and isinstance(lit.left, Var) and lit.left.name not in bound:
                    bound.add(lit.left.name)
                else:
                    take(Test)
                if compare(lit.op, left, right) is not True:
                    raise BadProof(f"{inst}: {show(left)} {lit.op} {show(right)} is false")
        if rule.periods:
            at = value_of(rule.at)
            if not any((s is None or s <= at) and (u is None or at <= u)
                       for s, u in rule.periods):
                raise BadProof(f"{inst}: {rule.label} was not in force on {at}")
        if not agrees(rule.head.args, inst.args) or \
                compare("=", value_of(rule.head.value), inst.value) is not True:
            raise BadProof(f"{inst} does not follow from {rule.label}")
        if rule.due is not None and compare("=", value_of(rule.due), inst.due) is not True:
            raise BadProof(f"{inst}: not due when {rule.label} says")
        if premises:
            raise BadProof(f"{inst}: more premises than {rule.label} has")
        for other in model.cell(inst.pred, inst.args).instances:
            if other.rule and rule.label in other.rule.targets and other.final == IN:
                raise BadProof(f"{inst}: {other.rule.label} prevails over {rule.label}")

    try:
        step(inst)
    except NoValue:
        raise BadProof(f"{inst}: a term it reads has no value") from None
    except (KeyError, ValueProblem, ValueError, Nothing) as e:
        raise BadProof(f"{inst}: {e}") from None


# ---------------------------------------------------------------- settled cases

def unmet(model: Model):
    """(where, what is wrong) for each expectation of a case that its outcome does not meet."""
    if not model.program.expects:
        yield None, "the case expects nothing"
    for e in model.program.expects:
        args = tuple(a.value for a in e.atom.args)
        wrong = _shortfall(model, e, args)
        if wrong:
            yield e.where, f"{show_key(e.atom.pred, args)}: {wrong}"


def _shortfall(model: Model, e, args) -> str | None:
    if e.kind == "asks":
        asked = any((i.pred, i.args) == (e.atom.pred, args) for i in model.all_issues())
        return None if asked else "was not asked"
    cell = model.cell(e.atom.pred, args)
    held = cell is not None and cell.holding
    undecided = "undecided: " + "; ".join(sorted(i.text for i in cell.issues)) if held and not cell.winner else ""
    if e.kind == "undecided":
        if not held:
            return "expected it undecided, derived nothing"
        if not undecided:
            return f"expected it undecided, derived {show(cell.winner.value)}"
        if e.words and not any(e.words in " ".join(i.text.split()) for i in cell.issues):
            return f"undecided, but not on {e.words!r}: " + "; ".join(sorted(i.text for i in cell.issues))
        return None
    if e.kind == "none":
        return f"expected nothing, derived {undecided or show(cell.winner.value)}" if held else None
    want = e.atom.value.value
    if not held:
        return f"settled at {show(want)}, derived nothing"
    if undecided:
        return f"settled at {show(want)}, but {undecided}"
    got = cell.winner.value
    if not (compare("=", got, want) or e.within is not None
            and compare("<=", max(arith("-", got, want), arith("-", want, got)), e.within)):
        return f"settled at {show(want)}, derived {show(got)}"
    try:
        verify(model, cell.winner)
    except BadProof as problem:
        return f"right, but the proof fails: {problem}"
    return None


# ---------------------------------------------------------------- comparing

@dataclass
class Divergence:
    kind: str                   # fact | judgment | rule
    what: str
    ours: str
    theirs: str


def compare_models(ours: Model, theirs: Model, pred, args) -> list[Divergence]:
    """Where two derivations of the same obligation part company."""
    found: list[Divergence] = []
    seen = set()

    def standing(model, pred, args):
        cell = model.cell(pred, args)
        if cell is None or not cell.holding:
            return "nothing"
        return cell.winner.value if cell.winner else UNKNOWN

    def same(a, b):
        if isinstance(a, str) or isinstance(b, str) or a is UNKNOWN or b is UNKNOWN:
            return a is b or a == b
        return compare("=", a, b)

    def evidence(cell: Cell | None):
        keys, judged = {}, {}
        for inst in cell.instances if cell else []:
            for p in inst.premises:
                if isinstance(p, Read):
                    keys[p.inst.pred, p.inst.args] = True
                elif isinstance(p, Total):
                    for i in p.insts:
                        keys[i.pred, i.args] = True
                elif isinstance(p, Decision):
                    judged[p.pred, p.args] = p
        return keys, judged

    def visit(pred, args) -> bool:
        """Look below one key on which the two differ; say whether a cause was found."""
        if (pred, args) in seen:
            return True
        seen.add((pred, args))
        what = show_key(pred, args)
        if pred in ours.program.facts or pred in theirs.program.facts:
            found.append(Divergence("fact", what, fact_text(ours, pred, args),
                                    fact_text(theirs, pred, args)))
            return True
        a, b = ours.cell(pred, args), theirs.cell(pred, args)
        keys_a, judged_a = evidence(a)
        keys_b, judged_b = evidence(b)
        cause = False
        for key in {**judged_a, **judged_b}:
            if ours.answer_to(*key)[0] != theirs.answer_to(*key)[0]:
                cause = True
                if key not in seen:
                    seen.add(key)
                    found.append(Divergence("judgment", show_key(*key),
                                            judgment_text(ours, key), judgment_text(theirs, key)))
        for key in {**keys_a, **keys_b}:
            if not same(standing(ours, *key), standing(theirs, *key)):
                cause |= visit(*key)
        if not cause:
            found.append(Divergence("rule", what, rule_text(a), rule_text(b)))
        return True

    def fact_text(model, pred, args):
        cell = model.cell(pred, args)
        if cell is None or not cell.holding:
            return "not recorded"
        return "; ".join(f"{show(i.value)}, {describe_event(i.event)}" for i in cell.holding)

    def judgment_text(model, key):
        got, answer = model.answer_to(*key)
        if answer is None:
            return "not answered"
        return f"{show(got)}, by {show(answer.by)} for {show(answer.for_)}: {answer.because}"

    def rule_text(cell):
        if cell is None or not cell.holding:
            return "nothing follows"
        return "; ".join(f"{'?' if i.value is UNKNOWN else show(i.value)} by {i.rule.label}"
                         for i in cell.holding)

    if not same(standing(ours, pred, args), standing(theirs, pred, args)):
        visit(pred, args)
    return found
