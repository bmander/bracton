"""python3 -m bracton: the views of the system."""

from __future__ import annotations

import argparse
import sys
from datetime import date
from pathlib import Path

from .names import normal
from . import lang
from .engine import Model, show_key
from .proof import (BadProof, compare_models, decisions_in, describe_answer, describe_event,
                    facts_in, render, verify)
from .values import UNKNOWN, Quantity, arith, compare, show


def amount(v) -> str:
    return "?" if v is UNKNOWN else show(v)


def headline(key, cell) -> str:
    debtor, creditor, kind, period = key
    inst = cell.winner
    what = f"{show(kind)}, {show(period)}"
    if inst is None:
        return f"{show(debtor)} owes {show(creditor)} ? for {what}: undecided"
    return (f"{show(debtor)} owes {show(creditor)} {show(inst.value)} for {what}, "
            f"due {show(inst.due)}")


def obligation_text(key) -> str:
    debtor, creditor, kind, period = map(show, key)
    return f"{debtor} owes {creditor} for {kind}, {period}"


def wanted(model, about):
    for key, cell in model.obligations():
        if not about or all(any(normal(a.removeprefix(":")) == show(part) for part in key)
                            for a in about):
            yield key, cell


def outstanding(model, key):
    cell = model.cell("outstanding", key)
    if cell is None or not cell.holding:
        return None
    return cell.winner.value if cell.winner else UNKNOWN


def print_warnings(model):
    for w in model.warnings:
        print(f"warning: {w}")


def what_if(model, issue_key) -> list[str]:
    """The obligations that come out differently with each answer to a judgment."""
    decl = model.program.judgments[issue_key[0]]
    if decl.asks_value:
        turns = sorted({obligation_text(k) for k, c in model.obligations() if c.undecided
                        and any((i.pred, i.args) == issue_key for i in c.issues)})
        what = decl.value_type.describe() if decl.value_type else "a value"
        return [f"answered with {what}; on it turns: {t}" for t in turns] or \
            [f"answered with {what}"]
    by_answer = {}
    for answer in (True, False):
        m = Model(model.program, model.as_of, {**model.suppose, issue_key: answer})
        by_answer[answer] = {
            k: (amount(c.winner.value) if c.winner else "undecided")
            for k, c in m.obligations()}
    lines = []
    for key in sorted({**by_answer[True], **by_answer[False]}, key=lambda k: list(map(show, k))):
        yes, no = (by_answer[a].get(key, "nothing") for a in (True, False))
        if yes != no:
            lines.append(f"{obligation_text(key)}:  if yes {yes}, if no {no}")
    return lines


# ---------------------------------------------------------------- commands

def cmd_state(args):
    """The obligations, and what is left of each."""
    model = Model(lang.load(args.file), args.as_of)
    print_warnings(model)
    for key, cell in wanted(model, args.about):
        left = outstanding(model, key)
        tail = ""
        if cell.winner is not None and left is not None:
            if left is UNKNOWN:
                tail = "; what is left is undecided"
            elif left.amount < 0:
                tail = f"; overpaid by {show(Quantity(-left.amount, left.units))}"
            elif left == 0 or left.amount == 0:
                tail = "; discharged"
            else:
                tail = f"; {show(left)} outstanding"
                if args.as_of and cell.winner.due < args.as_of:
                    tail += f", overdue on {args.as_of}"
            if any((d.pred, d.args) in model.contested for d in decisions_in(model, cell.winner)):
                tail += "; contested"
        print(headline(key, cell) + tail)
        for issue in sorted(cell.issues, key=lambda i: i.text):
            print(f"    {issue.kind}: {issue.text}")
    return 0


def cmd_explain(args):
    """Each obligation with its proof."""
    model = Model(lang.load(args.file), args.as_of)
    print_warnings(model)
    first = True
    for key, cell in wanted(model, args.about):
        if not first:
            print()
        first = False
        print(headline(key, cell))
        for inst in cell.holding:
            for line, rule in render(model, inst, with_rules=True):
                print("  " + line)
                if args.links and rule is not None and rule.url:
                    print("  " + " " * (len(line) - len(line.lstrip())) + "  " + rule.url)
        for issue in sorted(cell.issues, key=lambda i: i.text):
            print(f"  {issue.kind}: {issue.text}")
    return 0


def cmd_ask(args):
    """The questions only a person can answer, and what turns on each."""
    model = Model(lang.load(args.file), args.as_of)
    print_warnings(model)
    issues = model.open_issues()
    for issue in issues:
        print(f"{issue.kind}: {issue.text}")
        if issue.kind == "judgment":
            decl = model.program.judgments[issue.pred]
            for label, pattern in (("to be answered by", decl.answered_by),
                                   ("open to challenge by", decl.open_to),
                                   ("settled by", decl.settled_by)):
                print(f"    {label} {show(model._resolve_party(pattern, decl, issue.args))}")
            for line in what_if(model, (issue.pred, issue.args)):
                print(f"    {line}")
    for key, challenges in model.contested.items():
        print(f"contested: {model.question(*key)}")
        a = model.answers[key]
        print(f"    answered {show(a.answer)} by {show(a.by)} for {show(a.for_)}: {a.because}")
        for c in challenges:
            print(f"    challenged by {show(c.by)}, {c.on}: {c.because}")
        for line in what_if(model, key):
            print(f"    {line}")
    moot = [i for i in model.asked if i not in issues]
    for issue in sorted(moot, key=lambda i: i.text):
        print(f"not needed: {issue.text}")
        print("    nothing owed turns on the answer")
    if not issues and not model.contested:
        print("Nothing is waiting on an answer.")
    return 0


def cmd_reconcile(args):
    """Two ledgers: what each derives, and the step at which they part."""
    ours, theirs = (Model(lang.load(f), args.as_of) for f in (args.ours, args.theirs))
    names = ours.program.main.name, theirs.program.main.name
    keys = {k: None for m in (ours, theirs) for k, _ in wanted(m, args.about)}
    differences = 0
    told = []
    for key in keys:
        a, b = (m.cell("owes", key) for m in (ours, theirs))
        va, vb = (("nothing" if not c or not c.holding else
                   amount(c.winner.value) if c.winner else "undecided") for c in (a, b))
        title = obligation_text(key)
        if va == vb:
            print(f"{title}: {va}, agreed")
            continue
        differences += 1
        print(f"{title}: {names[0]} has {va}, {names[1]} has {vb}")
        for d in compare_models(ours, theirs, "owes", key):
            if d in told:
                print(f"    the same {d.kind}: {d.what}")
                continue
            told.append(d)
            print(f"    they part on a {d.kind}: {d.what}")
            print(f"        {names[0]}: {d.ours}")
            print(f"        {names[1]}: {d.theirs}")
    return 1 if differences else 0


def cmd_audit(args):
    """Check every proof, and say how each fact and judgment under it is attested."""
    model = Model(lang.load(args.file), args.as_of)
    print_warnings(model)
    bad = 0
    for key, cell in wanted(model, args.about):
        print(headline(key, cell))
        if cell.winner is None:
            print("    no proof: undecided")
            continue
        try:
            verify(model, cell.winner)
            print("    proof checked")
        except BadProof as e:
            bad += 1
            print(f"    PROOF FAILS: {e}")
        for fact in facts_in(cell.winner):
            attesters = {w for w, _ in fact.event.attested}
            mark = "one side only" if len(attesters) < 2 else f"{len(attesters)} parties"
            print(f"    {mark:13}  {fact}    [{describe_event(fact.event)}]")
        for d in decisions_in(model, cell.winner):
            print(f"    judgment       {show_key(d.pred, d.args)}?  {describe_answer(model, d)}")
    return 1 if bad else 0


def run_case(path) -> list[str]:
    """What is wrong with how a settled case came out: nothing, it is hoped."""
    model = Model(lang.load(path))
    wrong = list(model.warnings)
    if not model.program.expects:
        wrong.append("the case expects nothing")
    for e in model.program.expects:
        args = tuple(a.value for a in e.atom.args)
        what = show_key(e.atom.pred, args)
        if e.kind == "asks":
            if not any((i.pred, i.args) == (e.atom.pred, args) for i in model.all_issues()):
                wrong.append(f"{what}: was not asked")
            continue
        cell = model.cell(e.atom.pred, args)
        if e.kind == "none":
            if cell and cell.holding:
                got = amount(cell.winner.value) if cell.winner else "undecided: " + "; ".join(
                    sorted(i.text for i in cell.issues))
                wrong.append(f"{what}: expected nothing, derived {got}")
            continue
        want = e.atom.value.value
        if not cell or not cell.holding:
            wrong.append(f"{what}: settled at {show(want)}, derived nothing")
        elif cell.winner is None:
            wrong.append(f"{what}: settled at {show(want)}, but undecided: "
                         + "; ".join(sorted(i.text for i in cell.issues)))
        elif not (compare("=", cell.winner.value, want) or e.within is not None and compare(
                "<=", max(arith("-", cell.winner.value, want), arith("-", want, cell.winner.value)),
                e.within)):
            wrong.append(f"{what}: settled at {show(want)}, derived {show(cell.winner.value)}")
        else:
            try:
                verify(model, cell.winner)
            except BadProof as problem:
                wrong.append(f"{what}: right, but the proof fails: {problem}")
    return wrong


def cmd_cases(args):
    """Run settled cases and compare."""
    paths = []
    for f in args.files:
        paths += sorted(Path(f).rglob("*.brac")) if Path(f).is_dir() else [Path(f)]
    ran = failed = 0
    for path in paths:
        if lang.read_blocks(path)[0][0].text.split()[0] != "case":
            continue
        ran += 1
        wrong = run_case(path)
        failed += bool(wrong)
        print(f"{'DIFFERS' if wrong else 'agrees ':8} {path.stem}: "
              f"{lang.load(path).main.title}")
        for w in wrong:
            print(f"    {w}")
    print(f"{ran - failed} of {ran} settled cases come out as they were settled")
    return 1 if failed or not ran else 0


def cmd_serve(args):
    """An interface in the browser, built from the declarations: what is owed and why, the
    open questions, and forms that record events and answers in the ledger."""
    from .serve import serve
    serve(args.file, args.port, args.open)
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(prog="bracton", description="Who owes whom what, and why.")
    commands = parser.add_subparsers(dest="command", required=True)

    def add(name, fn, *positional, about=True):
        p = commands.add_parser(name, help=fn.__doc__)
        for arg in positional:
            p.add_argument(arg)
        if about:
            p.add_argument("--about", action="append", default=[], metavar="WORD",
                           help="only obligations naming this party, kind or period; repeatable")
            p.add_argument("--as-of", type=date.fromisoformat, metavar="DATE",
                           help="only what had happened by then")
        p.set_defaults(fn=fn)
        return p

    add("state", cmd_state, "file")
    add("explain", cmd_explain, "file").add_argument(
        "--links", action="store_true", help="under each rule, where its text is published")
    add("ask", cmd_ask, "file")
    add("audit", cmd_audit, "file")
    add("reconcile", cmd_reconcile, "ours", "theirs")
    add("cases", cmd_cases, about=False).add_argument("files", nargs="+")
    p = add("serve", cmd_serve, "file", about=False)
    p.add_argument("--port", type=int, default=8765)
    p.add_argument("--open", action="store_true", help="open it in the browser")
    args = parser.parse_args(argv)
    try:
        return args.fn(args)
    except (lang.LangError, OSError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
