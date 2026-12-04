"""What stands between a goal and its answer: the facts still to be asked.

A walk down the rules from the goal. Each rule that could conclude it is read premise by premise, as
far as what is known allows: a premise that is known to fail ends the rule, one that holds binds its
variables and the walk goes on, and a fact nobody has been asked about yet is a question, and ends
the walk down that rule until it is answered. A fact is asked of the person it is about (one attested
by one of its own arguments); what an authority attests is taken as the record has it.

Asked again after each answer, the questions move down the rules, until there are none: the goal is
then decided by what is known, as far as the rules are written. What a contradiction rules out, given
what is known, is not asked about: an individual is not asked whether it is also a trust.

What the rules take every one of, as `sum of` does, is asked for until the person says there is no
more: one employer's wages are not all of the wages. Each answer is a fact; "no more" is a denial of
the question, as "none" was before any answer. What is counted is followed down the rules: where a
sum is of item_included(T, Y, K, _), and item_included(T, Y, K, S) rests on income_item(T, Y, K, S),
every income item counts; and so where a premise is what a sum in the same rule is taken of, as
`alimony_included(T, Y, _) = _` says there is something to take `sum of alimony_included(T, Y, _)`
of. A premise whose open arguments are not what is counted is asked once: a rule that needs a home
needs only one, whatever is summed above it."""

from __future__ import annotations

import re
from dataclasses import dataclass

from .engine import IN, UNDECIDED, Model, Nothing, Step
from .lang import Atom, Both, Cmp, Either, Judged, Lit, Lookup, Not, Sum, Var, Wild, inside
from .values import UNKNOWN, Symbol, ValueProblem, compare, show

BRANCHES = 12           # ways a premise may hold that are followed further, for each


@dataclass(frozen=True)
class Question:
    pred: str
    pattern: tuple      # each argument's value, or None where the answer names it
    more: bool = False  # some are answered, and every one counts: are there more?


def reads(x):
    """Each (atom, aggregated) an expression or condition reads: what it aggregates, every one of
    which counts, and the terms whose values it takes."""
    for y in inside(x):
        if isinstance(y, Sum):
            yield y.atom, True
        elif isinstance(y, Lookup):
            yield Atom(y.pred, y.args, Wild()), False


def wording(program, pred, pattern) -> str:
    """The question in words, for these arguments: the declaration's `asks`, with each argument
    known put in its place, a choice as what it means; or, where it has none, its gloss."""
    decl = program.facts.get(pred) or program.terms.get(pred)
    if decl is None:
        return pred
    return fill(decl, pattern, decl.asks) if decl.asks else decl.gloss or pred


def none_wording(program, pred, pattern) -> str:
    """What answering none means, in words, where the declaration says: "" where it does not."""
    decl = program.facts.get(pred) or program.terms.get(pred)
    return fill(decl, pattern, decl.asks_none) if decl is not None and decl.asks_none else ""


def fill(decl, pattern, template) -> str:
    """The words, with each {Arg} as the value known, and {Arg's} as whose: your, for you."""
    types = decl.types or (None,) * len(decl.atom.args)
    filled = {}
    for a, typ, v in zip(decl.atom.args, types, pattern):
        name = getattr(a, "name", None)
        if v is None:
            filled[name] = (typ.note if typ is not None and typ.note else name.replace("_", " ").lower())
        elif typ is not None and typ.kind == "one_of":
            filled[name] = typ.label(v)
        elif isinstance(v, Symbol):
            filled[name] = v.name.replace("_", " ")     # acme_corp, as words
        else:
            filled[name] = show(v)
    if isinstance(decl.atom.value, Var):
        filled[decl.atom.value.name] = decl.atom.value.name.replace("_", " ").lower()

    def put(m):
        name, whose = m.group(1).removesuffix("'s"), m.group(1).endswith("'s")
        if name not in filled:
            return m.group()
        if whose:
            return "your" if filled[name] == "you" else filled[name] + "'s"
        return filled[name]
    return re.sub(r"\{([^{}]*)\}", put, template)


def covers(pattern, args) -> bool:
    return len(pattern) == len(args) and all(p is None or p == a for p, a in zip(pattern, args))


class Interview:
    def __init__(self, model: Model, denied=()):
        """`denied`: (pred, pattern) for each question answered "no" or "none"."""
        self.model, self.program = model, model.program
        self.denied = list(denied)
        self.rules: dict[str, list] = {}
        for r in self.program.rules:
            if r.head is not None:
                self.rules.setdefault(r.key.pred, []).append(r)
        self.memo: dict[tuple, list] = {}            # (pred, pattern, every): the questions
        self.why: dict[Question, object] = {}           # the rule each question was first asked for
        self.sums: dict[int, list] = {}                 # id of a rule: the atoms it aggregates

    def is_stub(self, pred) -> bool:
        """A word whose law is not encoded: what it comes to is asked, and assumed."""
        decl = self.program.terms.get(pred)
        return decl is not None and decl.stub

    def asked_of_person(self, pred) -> bool:
        """A fact the person it is about attests: one attested by one of its own arguments. Or a
        stub, which only the person can fill in until its law is encoded."""
        if self.is_stub(pred):
            return True
        decl = self.program.facts.get(pred)
        if decl is None:
            return False
        own = {a.name for a in decl.atom.args if isinstance(a, Var)}
        return any(isinstance(p, Var) and p.name in own for p in decl.attesters)

    def questions(self, pred, args) -> list[Question]:
        """The questions still to be asked for pred(args), in the order the rules come to them."""
        out: list[Question] = []
        for q in self._need(pred, tuple(args), set()):
            if q not in out:
                out.append(q)
        return out

    # ---- the walk

    def _need(self, pred, pattern, visiting, every=False) -> list[Question]:
        """`every`: each way pred(pattern) holds counts, as in what a sum is taken of."""
        key = (pred, pattern, every)
        if key in self.memo:
            return self.memo[key]
        if key in visiting:
            return []
        if None not in pattern and self.model.ruled_out(pred, pattern):
            self.memo[key] = []                         # it cannot be so: nothing to ask
            return []
        if pred in self.program.facts or self.is_stub(pred):
            self.memo[key] = found = self._fact(pred, pattern, every)
            return found
        visiting = visiting | {key}
        found: list[Question] = []
        for rule in self.rules.get(pred, []):
            env = self._bind(rule.key.args, pattern)
            if env is not None:
                # what is counted, in this rule: the variables of its conclusion left open
                counted = frozenset(p.name for p, v in zip(rule.key.args, pattern)
                                    if every and v is None and isinstance(p, Var))
                self._walk(rule.body, 0, env, found, visiting, rule, counted)
        self.memo[key] = found
        return found

    def _fact(self, pred, pattern, every=False) -> list[Question]:
        if not self.asked_of_person(pred):
            return []                                   # as the record has it
        if any(p == pred and covers(d, pattern) for p, d in self.denied):
            return []                                   # none, or no more
        atom = Atom(pred, tuple(Wild() if v is None else Lit(v) for v in pattern), Wild())
        if self.model._lookup(atom, {}):
            # answered; but where every one counts and the answer names some, there may be more
            return [Question(pred, pattern, more=True)] if every and None in pattern else []
        return [Question(pred, pattern)]

    def _bind(self, params, pattern):
        env = {}
        for p, v in zip(params, pattern):
            if v is None or isinstance(p, Wild):
                continue
            if isinstance(p, Var):
                if p.name in env and env[p.name] != v:
                    return None
                env[p.name] = v
            elif isinstance(p, Lit):
                if compare("=", p.value, v) is False:
                    return None
        return env

    def _pattern(self, args, env) -> tuple:
        out = []
        for a in args:
            try:
                v = None if isinstance(a, Wild) else self.model._eval(a, Step(env))
            except (KeyError, ValueProblem, Nothing):
                v = None
            out.append(None if v is UNKNOWN else v)
        return tuple(out)

    def _needs(self, atom, env, visiting, counted, aggregated=False) -> list[Question]:
        """What a premise needs: every way it holds, where it is aggregated or where an argument
        it leaves open is one that is counted."""
        pattern = self._pattern(atom.args, env)
        every = aggregated or any(isinstance(a, Var) and a.name in counted and v is None
                                  for a, v in zip(atom.args, pattern))
        return self._need(atom.pred, pattern, visiting, every)

    def _summed(self, rule, atom) -> bool:
        """Whether the rule aggregates the atom, as well as requiring it: a sum's guard."""
        if id(rule) not in self.sums:
            exprs = [*rule.body] + ([rule.head.value] if rule.head is not None else [])
            self.sums[id(rule)] = [a for x in exprs if not isinstance(x, (Atom, Not, Judged))
                                   for a, aggregated in reads(x) if aggregated]
        return any(a.pred == atom.pred and a.args == atom.args for a in self.sums[id(rule)])

    def _ask(self, asked, found, rule) -> bool:
        """Whether the walk down the rule waits for an answer: it does not wait on "are there
        more?", but goes on with what is known, so that what turns on each answer is asked too."""
        for q in asked:
            self.why.setdefault(q, rule)
        found.extend(asked)
        return any(not q.more for q in asked)

    def _walk(self, body, i, env, found, visiting, rule, counted=frozenset()):
        if i == len(body):
            # the terms its value reads, as `A * factor(2020, Y)` does
            if rule.head is not None:
                for atom, aggregated in reads(rule.head.value):
                    self._ask(self._needs(atom, env, visiting, counted, aggregated), found, rule)
            return
        lit = body[i]
        walk = lambda j, e: self._walk(body, j, e, found, visiting, rule, counted)
        if isinstance(lit, Atom):
            if self._ask(self._needs(lit, env, visiting, counted, self._summed(rule, lit)), found, rule):
                return
            try:
                hits = self.model._lookup(lit, env)
            except ValueProblem:
                return
            for inst, nxt in [h for h in hits if h[0].final in (IN, UNDECIDED)][:BRANCHES]:
                walk(i + 1, nxt)
            return
        if isinstance(lit, Not):
            if self._ask(self._need(lit.atom.pred, self._pattern(lit.atom.args, env), visiting), found, rule):
                return
            try:
                for inst, nxt in self.model._lookup(lit.atom, env):
                    if inst.final == IN and not any(v is False for v in self.model._verdicts(lit.where, nxt)):
                        return                          # it is so: the rule cannot hold
            except (KeyError, ValueProblem, Nothing):
                pass
            walk(i + 1, env)
            return
        if isinstance(lit, Judged):
            walk(i + 1, env)
            return
        if isinstance(lit, (Cmp, Either, Both)):
            # what it aggregates, and the terms whose values it reads, come first
            for atom, aggregated in reads(lit):
                if self._ask(self._needs(atom, env, visiting, counted, aggregated), found, rule):
                    return
        if isinstance(lit, (Either, Both)):
            try:
                if self.model._condition(lit, Step(dict(env))) is False:
                    return
            except (KeyError, ValueProblem, Nothing, TypeError):
                pass                                    # cannot tell yet: go on as if it holds
            walk(i + 1, env)
            return
        if isinstance(lit, Cmp):
            try:
                right = self.model._eval(lit.right, Step(dict(env)))
                if lit.op == "=" and isinstance(lit.left, Var) and lit.left.name not in env:
                    walk(i + 1, {**env, lit.left.name: right})
                    return
                if compare(lit.op, self.model._eval(lit.left, Step(dict(env))), right) is False:
                    return
            except (KeyError, ValueProblem, Nothing, TypeError):
                pass                                    # cannot tell yet: go on as if it holds
            walk(i + 1, env)
