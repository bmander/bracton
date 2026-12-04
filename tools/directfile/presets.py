"""The tax form's presets: each of Direct File's scenarios, as cases/title26/directfile has it, as the
answers the form on the site would be given, and the answer no to all it asks besides.

    python3 tools/directfile/presets.py > site/presets.json

A case's events and assumptions are its answers, the filer named `you` (a couple on a joint return
is one taxpayer, as in section 1, and the spouses keep their names). What the form does not ask
about, as the earned income credit's facts, is left out. Then the form is run as the page runs it:
each question still asked is answered no (none, or no more), until none is left. A scenario is kept
only where the tax the form then works out is the one Direct File works out, as the case expects it.
"""

import json
import os
import re
import sys
from concurrent.futures import ProcessPoolExecutor
from decimal import Decimal
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT), str(ROOT / "site")]

import form  # noqa: E402
from bracton import lang  # noqa: E402

CASES = ROOT / "cases" / "title26" / "directfile"
YEAR = 2024
LINE = re.compile(r"^(event|assume) (\w+)\((.*?)\)(?: = (.+?))?(?: on \S+ attested by \S+(?: via .*)?| because .*)?$")
TAX = re.compile(r"^expect tax_imposed\(\w+, 2024\) = (-?\$[\d,.]+)( within \$0\.50)?$", re.M)
STATUS = {"single": "single", "marriedFilingJointly": "married filing jointly",
          "marriedFilingSeparately": "married filing separately", "headOfHousehold": "head of household",
          "qualifiedSurvivingSpouse": "surviving spouse"}


def amount(text: str) -> Decimal:
    return Decimal(text.replace("$", "").replace(",", ""))


def answers(text: str) -> list[dict]:
    """The case's events and assumptions, as the page sends answers."""
    who = "couple" if "event joint_return(couple" in text else "primary"
    program = lang.load(ROOT / "form.brac", {ROOT / "form.brac": form.ledger(YEAR, [])})
    out = []
    for line in text.splitlines():
        m = LINE.match(line)
        if not m:
            continue
        kind, pred, args, value = m.groups()
        if pred not in program.facts and not form.stub(program, pred):
            continue                                # not what the form asks about
        args = ["you" if a == who else a for a in args.split(", ")]
        out.append({"pred": pred, "args": args, "value": value, "stub": kind == "assume",
                    "shown": f"{pred}({', '.join(args)})"})
    return out


def preset(path: Path) -> dict | None:
    text = path.read_text()
    expected = TAX.search(text)
    if not expected:
        return None
    facts, denied = answers(text), []
    for _ in range(60):
        r = json.loads(form.ask(json.dumps({"year": YEAR, "facts": facts, "denied": denied})))
        if r.get("problem"):
            print(f"{path.stem}: {r['problem']}", file=sys.stderr)
            return None
        if not r["questions"]:
            break
        denied += [{"pred": q["pred"], "pattern": [a["value"] for a in q["args"]], "shown": q["key"], "said": q["none"]}
                   for q in r["questions"]]
    else:
        print(f"{path.stem}: still asking", file=sys.stderr)
        return None
    want, close = amount(expected.group(1)), bool(expected.group(2))
    got = amount(r["amount"]) if r.get("decided") else None
    if got is None or (abs(got - want) > Decimal("0.50") if close else got != want):
        print(f"{path.stem}: the form works out {r.get('amount')}, Direct File {expected.group(1)}", file=sys.stderr)
        return None
    status = re.search(r"^# filing status: (\w+)", text, re.M).group(1)
    return {"name": path.stem, "status": STATUS[status], "tax": expected.group(1),
            "facts": facts, "denied": denied}


def main():
    paths = sorted(CASES.glob("*.brac"), key=lambda p: p.stem.lower())
    with ProcessPoolExecutor(os.cpu_count() or 1) as pool:
        presets = [p for p in pool.map(preset, paths) if p]
    print(f"{len(presets)} of {len(paths)} scenarios kept", file=sys.stderr)
    json.dump(presets, sys.stdout, separators=(",", ":"))


if __name__ == "__main__":
    main()
