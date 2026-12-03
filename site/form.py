"""The interview beside the title: the tax section 1 imposes, asked for from the top of the rules down.

The page sends the year and every answer so far; this says what is still to be asked, from
`bracton.interview`, or, when nothing is, the tax and how it follows. Each question is a fact the
rules still need, with what is known of it filled in and the rest left to the answer: a name for an
argument the rules have not settled, a value, or yes, or no (none).

Runs wherever the interpreter does: in the browser, under Pyodide, from the files build.py packs
(this file, the `bracton` package, rules/title26 and bracton.toml), or here, for the tests.

    ask('{"year": 2018, "facts": [], "denied": []}')
"""
import json
from decimal import Decimal, InvalidOperation
from fractions import Fraction
from pathlib import Path

from bracton import lang, names
from bracton.engine import Model
from bracton.interview import Interview
from bracton.proof import render
from bracton.values import Symbol, show

HERE = Path(__file__).resolve().parent
ROOT = HERE if (HERE / "bracton.toml").exists() else HERE.parent     # in the archive, or in the repository
GOAL = "tax_imposed"
WHO = "you"


def kind(typ) -> str:
    return "name" if typ is None or typ.kind in ("party", "symbol") else typ.kind


def read(text, typ) -> str:
    """What was typed, as the ledger writes a value of that type; ValueError if it is not one."""
    text = str(text or "").strip()
    if not text:
        raise ValueError("nothing was entered")
    k = kind(typ)
    if k == "name":
        name = names.normal("_".join(text.lower().split()))
        if not names.starts_name(name[:1]) or names.scan_name(name, 0) != len(name):
            raise ValueError(f"not a name: {text}")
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


def question(program, q, why=None) -> dict:
    decl = asked(program, q.pred)
    params = [getattr(a, "name", "_") for a in decl.atom.args]
    args = []
    for name, typ, v in zip(params, decl.types or [None] * len(params), q.pattern):
        args.append({"name": name, "kind": kind(typ), "describe": typ.describe() if typ else "a name",
                     "value": None if v is None else show(v)})
    valued = isinstance(decl.atom.value, lang.Var)
    return {
        "pred": q.pred, "gloss": decl.gloss, "args": args,
        "value": {"name": decl.atom.value.name, "kind": kind(decl.value_type),
                  "describe": decl.value_type.describe() if decl.value_type else "a value"} if valued else None,
        "key": f"{q.pred}({', '.join(a['value'] or '?' for a in args)})",
        "declared": declared(program, q.pred),
        "stub": stub(program, q.pred),
        "needed_by": dict(label=why.label, **where(why)) if why is not None else None,
    }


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
    except (ValueError, lang.LangError) as e:
        return json.dumps({"problem": str(e)})
    text = ledger(year, facts)
    model = Model(lang.load(path, {path: text}))
    goal = (Symbol(WHO), Fraction(year))
    interview = Interview(model, denied)
    asked = interview.questions(GOAL, goal)
    out = {"ledger": text, "facts": facts, "goal": f"{GOAL}({WHO}, {year})",
           "questions": [question(model.program, q, interview.why.get(q)) for q in asked]}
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
