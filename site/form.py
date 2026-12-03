"""The tax form beside section 1: what it says, as a ledger; the tax section 1 imposes on it, and why.

Runs wherever the interpreter does: in the browser, under Pyodide, from the archive build.py makes
(this file, the `bracton` package, rules/title26 and bracton.toml), or here, for the tests.

    ask('{"year": 2018, "status": "single", "income": "50000"}')
"""
import json
from decimal import Decimal, InvalidOperation
from pathlib import Path

from bracton import lang
from bracton.engine import Model
from bracton.proof import render
from bracton.values import Symbol, show

HERE = Path(__file__).resolve().parent
ROOT = HERE if (HERE / "bracton.toml").exists() else HERE.parent     # in the archive, or in the repository
WHO = "you"

# What each filing status is, in the facts sections 1 and 2 ask about. A head of a household and a
# surviving spouse keep a home for a child: section 2 decides the status from that, not the form.
HOME = ['household_cost({who}, home, {y}) = $20,000', 'cost_furnished({who}, home, {y}) = $20,000',
        'own_home({who}, home, {y})']
STATUSES = {
    "single": ['individual({who})'],
    "joint": ['individual({who})', 'married({who}, {y})', 'spouse_at_close({who}, {y})', 'joint_return({who}, {y})'],
    "separate": ['individual({who})', 'married({who}, {y})', 'spouse_at_close({who}, {y})'],
    "head": ['individual({who})', *HOME, 'abode_over_half({who}, home, child, {y})', 'qualifying_child({who}, child, {y})'],
    "surviving": ['individual({who})', 'spouse_died_during({who}, {before})', 'joint_return_possible({who}, {before})',
                  *HOME, 'abode_for_year({who}, home, child, {y})', 'child_dependent({who}, child, {y})',
                  'deduction_151({who}, child, {y})'],
    "estate": ['estate({who})'],
    "trust": ['trust({who})'],
}
AMOUNTS = {"income": "taxable_income", "gain": "net_capital_gain_1222", "dividends": "qualified_dividend_income"}


def dollars(text) -> str | None:
    """An amount as typed, written as Bracton writes one; None if there is none."""
    text = str(text or "").replace(",", "").replace("$", "").strip()
    if not text:
        return None
    try:
        n = Decimal(text)
    except InvalidOperation:
        raise ValueError(f"not an amount: {text}")
    if n < 0:
        raise ValueError(f"not an amount: {text}")
    whole, _, cents = f"{n:.2f}".partition(".")
    return f"${int(whole):,}" + (f".{cents}" if cents != "00" else "")


def ledger(form: dict) -> str:
    """The form as a ledger: one event for each thing it says, attested by the taxpayer."""
    y = int(form["year"])
    if form.get("status") not in STATUSES:
        raise ValueError("choose a filing status")
    said = [s.format(who=WHO, y=y, before=y - 1) for s in STATUSES[form["status"]]]
    for field, pred in AMOUNTS.items():
        amount = dollars(form.get(field))
        if amount is None and field == "income":
            raise ValueError("enter taxable income")
        if amount is not None:
            said.append(f"{pred}({WHO}, {y}) = {amount}")
    on = f"{y + 1}-04-15"
    return (f'ledger form "what the form says"\n\nuse rules.title26.sec1\n\n'
            + "".join(f"event {s} on {on} attested by {WHO}\n" for s in said))


def where(rule) -> dict:
    """The file under the project root and the line a rule is written on."""
    _, _, line = rule.where.rpartition(":")
    return {"path": str(rule.ruleset.path.resolve().relative_to(ROOT)), "line": int(line)}


def steps(model, inst) -> list:
    out = []
    for line, rule in render(model, inst, with_rules=True):
        body = line.lstrip(" ")
        item = {"depth": (len(line) - len(body)) // 2, "text": body,
                "kind": "gloss" if body.startswith("“") else "fact" if "[attested by" in body else "line"}
        if rule is not None and rule.label in body:
            item.update(label=rule.label, at=body.index(rule.label), **where(rule))
        out.append(item)
    return out


def ask(request: str) -> str:
    form = json.loads(request)
    try:
        text = ledger(form)
    except ValueError as e:
        return json.dumps({"problem": str(e)})
    path = ROOT / "form.brac"                       # never written: the text is handed to the loader
    model = Model(lang.load(path, {path: text}))
    cell = model.cell("tax_imposed", (Symbol(WHO), int(form["year"])))
    if cell is None:
        return json.dumps({"ledger": text, "decided": False, "amount": None, "issues": [],
                           "proof": [], "problem": "nothing in section 1 speaks to what the form says"})
    return json.dumps({
        "ledger": text,
        "decided": cell.winner is not None,
        "amount": show(cell.winner.value) if cell.winner else None,
        "issues": sorted({i.text for i in cell.issues}),
        "proof": [s for inst in cell.holding for s in steps(model, inst)],
    })
