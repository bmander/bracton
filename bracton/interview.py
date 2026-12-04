"""What stands between a goal and its answer: the facts still to be asked.

A walk down the rules from the goal. Each rule that could conclude it is read premise by premise, as
far as what is known allows: a premise that is known to fail ends the rule, one that holds binds its
variables and the walk goes on, and a fact nobody has been asked about yet is a question, and ends
the walk down that rule until it is answered. A fact is asked of the person it is about (one attested
by one of its own arguments); what an authority attests is taken as the record has it.

Asked again after each answer, the questions move down the rules, until there are none: the goal is
then decided by what is known, as far as the rules are written. What a contradiction rules out, given
what is known, is not asked about: an individual is not asked whether it is also a trust."""

from __future__ import annotations

from dataclasses import dataclass

from .engine import IN, UNDECIDED, Model, Nothing, Step
from .lang import Atom, Bin, Both, Call, Cmp, Either, Judged, Lit, Not, Sum, Var, Wild, expr_atoms
from .values import UNKNOWN, ValueProblem, compare

BRANCHES = 12           # ways a premise may hold that are followed further, for each


@dataclass(frozen=True)
class Question:
    pred: str
    pattern: tuple      # each argument's value, or None where the answer names it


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
        self.memo: dict[tuple, list] = {}
        self.why: dict[Question, object] = {}           # the rule each question was first asked for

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

    def _need(self, pred, pattern, visiting) -> list[Question]:
        key = (pred, pattern)
        if key in self.memo:
            return self.memo[key]
        if key in visiting:
            return []
        if None not in pattern and self.model.ruled_out(pred, pattern):
            self.memo[key] = []                         # it cannot be so: nothing to ask
            return []
        if pred in self.program.facts or self.is_stub(pred):
            self.memo[key] = found = self._fact(pred, pattern)
            return found
        visiting = visiting | {key}
        found: list[Question] = []
        for rule in self.rules.get(pred, []):
            env = self._bind(rule.key.args, pattern)
            if env is not None:
                self._walk(rule.body, 0, env, found, visiting, rule)
        self.memo[key] = found
        return found

    def _fact(self, pred, pattern) -> list[Question]:
        if not self.asked_of_person(pred):
            return []                                   # as the record has it
        atom = Atom(pred, tuple(Wild() if v is None else Lit(v) for v in pattern), Wild())
        if self.model._lookup(atom, {}):
            return []
        if any(p == pred and covers(d, pattern) for p, d in self.denied):
            return []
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

    def _ask(self, asked, found, rule) -> bool:
        for q in asked:
            self.why.setdefault(q, rule)
        found.extend(asked)
        return bool(asked)

    def _walk(self, body, i, env, found, visiting, rule):
        if i == len(body):
            # the terms its value reads, as `A * factor(2020, Y)` does
            if rule.head is not None:
                for atom, _ in expr_atoms(rule.head.value):
                    self._ask(self._need(atom.pred, self._pattern(atom.args, env), visiting), found, rule)
            return
        lit = body[i]
        walk = lambda j, e: self._walk(body, j, e, found, visiting, rule)
        if isinstance(lit, Atom):
            if self._ask(self._need(lit.pred, self._pattern(lit.args, env), visiting), found, rule):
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
            for atom, _ in expr_atoms(lit):
                if self._ask(self._need(atom.pred, self._pattern(atom.args, env), visiting), found, rule):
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
