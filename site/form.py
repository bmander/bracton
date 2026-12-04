"""The interview beside the title: the tax section 1 imposes, asked for from the top of the rules down.

The page sends the year and every answer so far; this says what is still to be asked, from
`bracton.interview`, or, when nothing is, the tax and how it follows. Each question is a fact the
rules still need, with what is known of it filled in and the rest left to the answer: a name for an
argument the rules have not settled, a choice, a value, or yes, or no (none). It is worded as the
declaration's `asks` has it, where it says, with its gloss as the rules have it beside. Where every
one counts, as of the items a sum is taken of, it is asked again, with what is answered so far,
until the answer is that there are no more.

Runs wherever the interpreter does: in the browser, under Pyodide, from the files build.py packs
(this file, the `bracton` package, rules/title26 and bracton.toml), or here, for the tests.

    ask('{"year": 2018, "facts": [], "denied": []}')
"""
import csv
import json
import re
from decimal import Decimal, InvalidOperation
from fractions import Fraction
from pathlib import Path

from bracton import lang, names
from bracton.engine import Model
from bracton.interview import Interview, none_wording, wording
from bracton.proof import render
from bracton.values import Symbol, show

HERE = Path(__file__).resolve().parent
ROOT = HERE if (HERE / "bracton.toml").exists() else HERE.parent     # in the archive, or in the repository
GOAL = "tax_imposed"
WHO = "you"


def kind(typ) -> str:
    return "name" if typ is None or typ.kind in ("party", "symbol") else "choice" if typ.kind == "one_of" else typ.kind


def describe(typ) -> str:
    """What to enter, in words: as the declaration notes it, or as its type is."""
    if typ is not None and typ.note:
        return typ.note
    if typ is None or typ.kind == "symbol":
        return "a name you choose for it, to tell it apart"
    if typ.kind == "party":
        return "a name"
    if typ.kind == "one_of":
        return ""                                   # the list says: choose one
    return typ.describe()


def to_name(text: str) -> str:
    """What was typed, as a name: lower case, and each run of anything else, spaces and
    punctuation, written as _. Acme Corp. is acme_corp."""
    words = re.findall(r"[^\W_]+", names.normal(text).lower())
    name = "_".join(words)
    if not name or not names.starts_name(name[0]) or names.scan_name(name, 0) != len(name):
        raise ValueError(f"a name starts with a letter, as acme does, not {text!r}")
    if name in lang.RESERVED:
        raise ValueError(f"{name} is a word the rules use; choose another name")
    return name


def read(text, typ) -> str:
    """What was typed, as the ledger writes a value of that type; ValueError if it is not one."""
    text = str(text or "").strip()
    if not text:
        raise ValueError("nothing was entered")
    k = kind(typ)
    if k == "name":
        return to_name(text)
    if k == "choice":
        name = text.removeprefix(":")
        if Symbol(name) not in typ.choices:
            raise ValueError(f"not one of the choices: {text}")
        return name
    if k in ("amount", "unit"):
        try:
            n = Decimal(text.replace(",", "").replace("$", ""))
        except InvalidOperation:
            raise ValueError(f"not an amount: {text}")
        return f"${n:,.2f}"
    if k == "number":
        try:
            n = Decimal(text.replace(",", ""))
        except InvalidOperation:
            raise ValueError(f"not a number: {text}")
        return f"{n.normalize():f}"
    return text                                     # a date or a period, as written


def value(text: str):
    """A value written as the ledger writes it."""
    return lang.ground_term(lang.parse_expr(lang.Tokens(text, "form", ground=True)), "form")


def ledger(year: int, facts) -> str:
    on = f"{year + 1}-04-15"
    lines = []
    for f in facts:
        atom = f"{f['pred']}({', '.join(f['args'])})" + (f" = {f['value']}" if f.get("value") else "")
        if f.get("stub"):                           # law not encoded: what the person said, assumed
            lines.append(f'assume {atom} because "the interview was told so"\n')
        else:
            lines.append(f"event {atom} on {on} attested by {f['by']}\n")
    return 'ledger form "what the interview was told"\n\nuse rules.title26.sec1\n\n' + "".join(lines)


PUBLISHED = ROOT / "cases" / "title26"


def published(year: int) -> tuple[str, str]:
    """What the Secretary and the Bureau of Labor Statistics published that the year's tax rests on,
    as ledgers in cases/title26 record it: the uses and the events to add to the form's ledger, which
    the page does not show. The price indexes are only those the year's adjustments read, so the
    interpreter is not set to work out every other year's: the CPI, all of it (it is short); and of
    the chained CPI, the twelve months ending with each August a base year or the year before ends
    on, as they stood when the August before the year was first published (section 1(f)(6)(A)).
    The Tax Table, for a year one is on record for."""
    uses = "use cases.title26.tax_tables\n" if (PUBLISHED / "tax_tables" / f"{year}.csv").exists() else ""
    indexes = PUBLISHED / "price_indexes"
    if not indexes.exists():
        return uses, ""
    with open(indexes / "cpi-u.csv", newline="") as f:
        events = [f"event consumer_price_index({r['Month']}) = {r['Index']} on 2016-12-31 attested by department_of_labor\n"
                  for r in csv.DictReader(f)]
    with open(indexes / "c-cpi-u.csv", newline="") as f:
        rows = list(csv.DictReader(f))
    august = f"{year - 1}-08"
    first = [r["Published"] for r in rows if r["Month"] == august]
    if not first:
        return uses, "".join(events)
    day, ending = min(first), base_years() | {year - 1}
    latest = {}
    for r in rows:
        y, m = int(r["Month"][:4]), int(r["Month"][5:])
        if r["Month"] <= august and r["Published"] <= day and (y if m <= 8 else y + 1) in ending:
            if r["Month"] not in latest or r["Published"] > latest[r["Month"]]["Published"]:
                latest[r["Month"]] = r
    events += [f"event chained_consumer_price_index({m}, {r['Published']}) = {r['Index']} on {r['Published']} "
               "attested by bureau_of_labor_statistics\n" for m, r in sorted(latest.items())]
    return uses, "".join(events)


def base_years() -> set:
    """The years whose chained CPI an adjustment is taken over: 2016, and each later base year the
    rules name."""
    years = {2016}
    for f in (ROOT / "rules" / "title26").glob("*.brac"):
        years |= {int(y) for y in re.findall(r"cost_of_living_adjustment\(\w+, (\d{4})\)", f.read_text()) if int(y) > 2016}
    return years


def loaded(year: int, text: str) -> str:
    """The form's ledger, with what was published added."""
    uses, events = published(year)
    return text.replace("use rules.title26.sec1\n", "use rules.title26.sec1\n" + uses, 1) + events


def attester(decl, args) -> str:
    """Who attests a fact: the argument its declaration names as competent to."""
    own = [getattr(a, "name", None) for a in decl.atom.args]
    for p in decl.attesters:
        if getattr(p, "name", None) in own:
            return args[own.index(p.name)]
    return WHO


def declared(program, pred) -> dict | None:
    """The file under the project root and the line a predicate is declared on, if it is."""
    decl = program.facts.get(pred) or program.terms.get(pred) or program.judgments.get(pred)
    if decl is None:
        return None
    name, _, line = decl.where.rpartition(":")
    for source in program.sources:
        path = source.path.resolve()
        if path.name == name and path.is_relative_to(ROOT):
            return {"path": str(path.relative_to(ROOT)), "line": int(line)}
    return None


def stub(program, pred) -> bool:
    decl = program.terms.get(pred)
    return decl is not None and decl.stub


def asked(program, pred):
    """The declaration of what the interview asks: a fact, or a stub."""
    decl = program.facts.get(pred) or (program.terms[pred] if stub(program, pred) else None)
    if decl is None:
        raise ValueError(f"no fact {pred}")
    return decl


def field(name, typ, v=None) -> dict:
    out = {"name": name.replace("_", " "), "kind": kind(typ), "describe": describe(typ),
           "value": None if v is None else show(v)}
    if typ is not None and typ.kind == "one_of" and v is None:
        out["choices"] = [{"value": c.name, "label": typ.label(c)} for c in typ.choices]
    return out


def question(program, q, why=None, facts=()) -> dict:
    """A question as the page shows it. `facts`: the answers so far, of which those it covers are
    shown with it when it asks for more."""
    decl = asked(program, q.pred)
    params = [getattr(a, "name", "_") for a in decl.atom.args]
    args = [field(name, typ, v) for name, typ, v in zip(params, decl.types or [None] * len(params), q.pattern)]
    valued = isinstance(decl.atom.value, lang.Var)
    pattern = [a["value"] for a in args]
    given = [{"args": [x for x, p in zip(f["args"], pattern) if p is None], "value": f["value"]}
             for f in facts if f["pred"] == q.pred and all(p is None or p == x for p, x in zip(pattern, f["args"]))]
    return {
        "pred": q.pred, "text": wording(program, q.pred, q.pattern), "gloss": decl.gloss, "args": args,
        "none": none_wording(program, q.pred, q.pattern) or None,     # what "none" means, if anything
        "value": field(decl.atom.value.name, decl.value_type) if valued else None,
        "key": f"{q.pred}({', '.join(a['value'] or '?' for a in args)})",
        "more": q.more, "given": given if q.more else [],
        "declared": declared(program, q.pred),
        "stub": stub(program, q.pred),
        "needed_by": dict(label=why.label, **where(why)) if why is not None else None,
    }


def used_names(program, facts) -> list:
    """The names the answers have given so far, other than the person's own: to suggest again,
    as the employer named for wages is the one named for what was withheld."""
    out = set()
    for f in facts:
        decl = asked(program, f["pred"])
        for typ, x in zip(decl.types or [None] * len(f["args"]), f["args"]):
            if kind(typ) == "name" and x != WHO:
                out.add(x)
    return sorted(out)


def where(rule) -> dict:
    """The file under the project root and the line a rule is written on."""
    _, _, line = rule.where.rpartition(":")
    return {"path": str(rule.ruleset.path.resolve().relative_to(ROOT)), "line": int(line)}


def steps(model, inst) -> list:
    out = []
    for line, rule in render(model, inst, with_rules=True):
        body = line.lstrip(" ")
        item = {"depth": (len(line) - len(body)) // 2, "text": body,
                "kind": "gloss" if body.startswith("“") else "fact" if "[attested by" in body
                else "stub" if "[assumed: its law is not encoded" in body else "line"}
        if rule is not None and rule.label in body:
            item.update(label=rule.label, at=body.index(rule.label), **where(rule))
        elif item["kind"] in ("fact", "stub"):          # an answer: its name leads to its declaration
            pred = body.split("(", 1)[0]
            d = declared(model.program, pred)
            if d:
                item.update(label=pred, at=0, **d)
        out.append(item)
    return out


def answered(program, a) -> dict:
    """An answer as the page sent it, checked and written as the ledger writes it."""
    decl = asked(program, a["pred"])
    types = decl.types or [None] * len(decl.atom.args)
    args = [read(text, typ) for text, typ in zip(a["args"], types)]
    v = a.get("value")
    out = {"pred": a["pred"], "args": args, "value": None if v in (None, "") else read(v, decl.value_type)}
    if stub(program, a["pred"]):
        out["stub"] = True
    else:
        out["by"] = attester(decl, args)
    return out


def ask(request: str) -> str:
    req = json.loads(request)
    year = int(req["year"])
    path = ROOT / "form.brac"                       # never written: the text is handed to the loader
    base = lang.load(path, {path: ledger(year, [])})
    try:
        facts = [answered(base, a) for a in req.get("facts", [])]
        denied = [(d["pred"], tuple(None if a is None else value(a) for a in d["pattern"]))
                  for d in req.get("denied", [])]
        seen = set()
        for f in facts:
            key = f"{f['pred']}({', '.join(f['args'])})"
            if key in seen:
                raise ValueError(f"{key} is answered twice: take one back, or give the other a name of its own")
            seen.add(key)
    except (ValueError, lang.LangError) as e:
        return json.dumps({"problem": str(e)})
    text = ledger(year, facts)
    model = Model(lang.load(path, {path: loaded(year, text)}))
    goal = (Symbol(WHO), Fraction(year))
    interview = Interview(model, denied)
    asked = interview.questions(GOAL, goal)
    out = {"ledger": text, "facts": facts, "goal": f"{GOAL}({WHO}, {year})",
           "names": used_names(model.program, facts),
           "questions": [question(model.program, q, interview.why.get(q), facts) for q in asked]}
    if not asked:
        cell = model.cell(GOAL, goal)
        proof = [s for inst in cell.holding for s in steps(model, inst)] if cell else []
        out.update(decided=bool(cell and cell.winner),
                   amount=show(cell.winner.value) if cell and cell.winner else None,
                   issues=sorted({i.text for i in cell.issues}) if cell else [],
                   proof=proof,
                   # what it rests on that is assumed, because the law that would work it out is not encoded
                   assumed=list(dict.fromkeys(s["text"].split("    [")[0] for s in proof if s["kind"] == "stub")))
    return json.dumps(out)
