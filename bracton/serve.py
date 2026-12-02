"""A generic interface, built from the declarations alone.

    python3 -m bracton serve LEDGER [--port 8765]

Serves one page on this machine only. It shows what is owed and why, asks the open questions,
and records events, answers and challenges by appending them to LEDGER. Every change is checked
by reading the program again, and taken back if it does not load.

The page and its data come from the rules: each declared fact is a form, its types choose the
fields, who may attest it chooses the attesters, and each judgment's question is asked of the
party it names.
"""

from __future__ import annotations

import json
import re
import secrets
import threading
from datetime import date
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

from . import lang
from .cli import headline, outstanding, what_if
from .engine import Model
from .proof import decisions_in, describe_event, render
from .types import Type
from .values import UNKNOWN, Quantity, Symbol, show

PAGE = Path(__file__).resolve().parent / "ui.html"


# ---------------------------------------------------------------- what the page is told

def type_info(typ: Type | None, program) -> dict:
    if typ is None:
        return {"kind": "any"}
    info = {"kind": typ.kind, "text": str(typ)}
    if typ.kind == "one_of":
        info["choices"] = [c.name for c in typ.choices]
    if typ.kind == "unit" and len(typ.units) == 1 and typ.units[0][1] == 1:
        unit = typ.units[0][0]
        info.update(unit=unit.name, sign=unit.written)
    return info


def party_of(pattern, decl) -> dict:
    """Who a clause names: an argument of the declaration, or a fixed party."""
    if isinstance(pattern, lang.Var) and pattern in decl.atom.args:
        return {"arg": decl.atom.args.index(pattern)}
    if isinstance(pattern, lang.Lit):
        return {"party": show(pattern.value)}
    return {}


def suggestions(program) -> dict:
    """For each (predicate, position), the symbols already used there: in the ledger and in
    the rules. A field offers them, without insisting."""
    found: dict = {}

    def add(pred, i, v):
        if isinstance(v, Symbol):
            found.setdefault(f"{pred}/{i}", set()).add(v.name)

    for e in program.events:
        for i, a in enumerate((*e.atom.args, e.atom.value)):
            add(e.atom.pred, i, a.value)
    for a in (*program.answers, *program.challenges):
        for i, x in enumerate(a.atom.args):
            add(a.atom.pred, i, x.value)
    for r in program.rules:
        for atom, _ in lang.body_atoms(r):
            for i, x in enumerate((*atom.args, atom.value)):
                if isinstance(x, lang.Lit):
                    add(atom.pred, i, x.value)
    return {k: sorted(v) for k, v in found.items()}


def parties(program) -> list:
    out = set()
    for e in program.events:
        out.update(who.name for who, _ in e.attested)
        decl = program.facts.get(e.atom.pred)
        for a, t in zip(e.atom.args, decl.types if decl else ()):
            if t is not None and t.kind == "party":
                out.add(show(a.value))
    for a in program.answers:
        out.update((show(a.by), show(a.for_)))
    for s in program.sources:
        out.update(show(p) for p in s.parties)
    return sorted(out)


def declarations(program) -> dict:
    def args(decl):
        types = decl.types or (None,) * len(decl.atom.args)
        return [{"name": a.name, "type": type_info(t, program)} for a, t in zip(decl.atom.args, types)]

    def value(decl):
        if not isinstance(decl.atom.value, lang.Var):
            return None
        return {"name": decl.atom.value.name, "type": type_info(decl.value_type, program)}

    facts = []
    for pred, d in sorted(program.facts.items()):
        facts.append({
            "pred": pred, "gloss": d.gloss, "where": d.where, "args": args(d),
            "value": value(d),
            "attesters": [party_of(p, d) for p in d.attesters]})
    judgments = []
    for pred, d in sorted(program.judgments.items()):
        judgments.append({
            "pred": pred, "question": d.question, "where": d.where, "args": args(d),
            "value": value(d),
            "answered_by": party_of(d.answered_by, d), "open_to": party_of(d.open_to, d),
            "settled_by": party_of(d.settled_by, d)})
    return {"facts": facts, "judgments": judgments}


def proof_lines(model, inst) -> list:
    out = []
    for line, rule in render(model, inst, with_rules=True):
        body = line.lstrip(" ")
        depth = (len(line) - len(body)) // 2
        kind = "gloss" if body.startswith("“") else "fact" if "[attested by" in body else \
            "judgment" if "?  " in body else "line"
        item = {"depth": depth, "text": body, "kind": kind}
        if rule is not None and rule.label in body:
            item.update(label=rule.label, url=rule.url)
        out.append(item)
    return out


def obligation(model, key, cell, as_of) -> dict:
    left = outstanding(model, key)
    view = {"key": [show(k) for k in key], "headline": headline(key, cell),
            "debtor": show(key[0]), "creditor": show(key[1]), "kind": show(key[2]),
            "period": show(key[3]), "decided": cell.winner is not None,
            "amount": show(cell.winner.value) if cell.winner else None,
            "due": show(cell.winner.due) if cell.winner and cell.winner.due else None,
            "issues": [{"kind": i.kind, "text": i.text} for i in sorted(cell.issues, key=lambda i: i.text)],
            "proof": [l for inst in cell.holding for l in proof_lines(model, inst)]}
    state = None
    if cell.winner is not None and left is not None:
        if left is UNKNOWN:
            state = "left undecided"
        elif left.amount < 0:
            state = f"overpaid by {show(Quantity(-left.amount, left.units))}"
        elif left == 0 or left.amount == 0:
            state = "discharged"
        else:
            state = f"{show(left)} outstanding"
            view["overdue"] = bool(as_of and cell.winner.due and cell.winner.due < as_of)
        view["contested"] = any((d.pred, d.args) in model.contested
                                for d in decisions_in(model, cell.winner))
    view["state"] = state
    return view


def questions(model) -> dict:
    issues = model.open_issues()
    open_, contested = [], []
    for issue in issues:
        q = {"kind": issue.kind, "text": issue.text, "pred": issue.pred,
             "args": [show(a) for a in issue.args]}
        if issue.kind == "judgment":
            decl = model.program.judgments[issue.pred]
            for name, pattern in (("answered_by", decl.answered_by), ("open_to", decl.open_to),
                                  ("settled_by", decl.settled_by)):
                q[name] = show(model._resolve_party(pattern, decl, issue.args))
            q["what_if"] = what_if(model, (issue.pred, issue.args))
            if decl.asks_value:
                q["value"] = type_info(decl.value_type, model.program)
        open_.append(q)
    for (pred, args), challenges in model.contested.items():
        a = model.answers[(pred, args)]
        decl = model.program.judgments[pred]
        contested.append({
            "text": model.question(pred, args), "pred": pred, "args": [show(x) for x in args],
            "answer": show(a.answer), "by": show(a.by), "for": show(a.for_), "because": a.because,
            "settled_by": show(model._resolve_party(decl.settled_by, decl, args)),
            "challenges": [{"by": show(c.by), "on": str(c.on), "because": c.because}
                           for c in challenges],
            "what_if": what_if(model, (pred, args))})
    moot = sorted((i.text for i in model.asked if i not in issues))
    return {"open": open_, "contested": contested, "not_needed": moot}


def ledger(program) -> list:
    out = []
    for e in program.events:
        out.append({"where": e.where, "on": str(e.on), "kind": "event",
                    "text": lang_text(e.atom), "by": describe_event(e)})
    for a in program.answers:
        out.append({"where": a.where, "on": str(a.on), "kind": "answer",
                    "text": f"{lang_text(a.atom)}? {show(a.answer)}",
                    "by": f"by {show(a.by)} for {show(a.for_)}: {a.because}"})
    for c in program.challenges:
        out.append({"where": c.where, "on": str(c.on), "kind": "challenge",
                    "text": f"{lang_text(c.atom)}?", "by": f"challenged by {show(c.by)}: {c.because}"})
    return sorted(out, key=lambda x: (x["on"], x["where"]))


def lang_text(atom) -> str:
    text = f"{atom.pred}({', '.join(show(a.value) for a in atom.args)})"
    if isinstance(atom.value, lang.Lit) and atom.value.value is not True:
        text += f" = {show(atom.value.value)}"
    return text


def snapshot(path: Path, as_of: date | None) -> dict:
    try:
        program = lang.load(path)
    except lang.LangError as e:
        return {"error": str(e), "file": path.name}
    model = Model(program, as_of)
    main = program.main
    return {
        "file": path.name, "title": main.title, "kind": main.kind,
        "as_of": str(as_of) if as_of else None, "warnings": model.warnings,
        "obligations": [obligation(model, k, c, as_of) for k, c in model.obligations()],
        "questions": questions(model), "ledger": ledger(program),
        "declarations": declarations(program), "suggestions": suggestions(program),
        "parties": parties(program)}


# ---------------------------------------------------------------- writing to the ledger

class Refused(Exception):
    pass


def literal(text: str, typ: dict | None = None) -> str:
    """One value, as it would be written in a ledger. Refuses anything that is not one value,
    so that nothing typed into a field can add a block of its own."""
    text = str(text).strip()
    if typ and typ.get("kind") == "text":
        if '"' in text or any(not c.isprintable() for c in text):
            raise Refused("text cannot hold a double quote or a control character")
        return f'"{text}"'
    if not text:
        raise Refused("a value is missing")
    if any(not c.isprintable() for c in text) or "#" in text or '"' in text:
        raise Refused(f"{text!r} is not one value")
    t = lang.Tokens(text, "the form", ground=True)
    try:
        lang.ground_term(lang.parse_factor(t), "the form")
        t.end()
    except lang.LangError as e:
        raise Refused(f"{text!r}: {str(e).split(': ', 1)[-1]}") from None
    return text


def reason(text: str) -> str:
    return literal(text, {"kind": "text"})


def day(text: str) -> str:
    try:
        return str(date.fromisoformat(str(text).strip()))
    except ValueError:
        raise Refused(f"{text!r} is not a date") from None


def atom_text(program, table, data) -> str:
    pred = str(data.get("pred", ""))
    decl = table.get(pred)
    if decl is None:
        raise Refused(f"nothing declares {pred!r}")
    given = data.get("args") or []
    if len(given) != len(decl.atom.args):
        raise Refused(f"{pred} takes {len(decl.atom.args)} argument(s)")
    types = decl.types or (None,) * len(given)
    args = [literal(v, type_info(t, program)) for v, t in zip(given, types)]
    text = f"{pred}({', '.join(args)})"
    if data.get("value") is not None and isinstance(decl.atom.value, lang.Var):
        text += f" = {literal(data['value'], type_info(decl.value_type, program))}"
    return text


def entry(program, data) -> str:
    kind = data.get("kind")
    on = day(data.get("on", ""))
    if kind == "event":
        attested = []
        for a in data.get("attested") or []:
            who = literal(a.get("who", ""))
            how = str(a.get("via", "")).strip()
            attested.append(f"{who} via {reason(how)}" if how else who)
        if not attested:
            raise Refused("say who attests it")
        return (f"event {atom_text(program, program.facts, data)} on {on}\n"
                f"    attested by {', '.join(attested)}")
    if kind == "answer":
        decl = program.judgments.get(str(data.get("pred", "")))
        if decl is not None and decl.asks_value:
            yes = literal(data.get("answer", ""), type_info(decl.value_type, program))
        else:
            yes = {"yes": "yes", "no": "no"}.get(str(data.get("answer")))
        if yes is None:
            raise Refused("an answer is yes or no")
        return (f"answer {atom_text(program, program.judgments, data)} is {yes} on {on}\n"
                f"    by {literal(data.get('by', ''))} for {literal(data.get('for', ''))} "
                f"because {reason(data.get('because', ''))}")
    if kind == "challenge":
        return (f"challenge {atom_text(program, program.judgments, data)} on {on}\n"
                f"    by {literal(data.get('by', ''))} because {reason(data.get('because', ''))}")
    raise Refused(f"cannot record a {kind!r}")


def record(path: Path, data: dict) -> str:
    """Append an entry to the ledger, keeping it only if the whole program still loads."""
    program = lang.load(path)
    if program.main.kind not in ("ledger", "case"):
        raise Refused(f"{path.name} is a {program.main.kind} file, not a ledger")
    text = entry(program, data)
    warned = set(Model(program).warnings)
    before = path.read_text()
    path.write_text(before.rstrip("\n") + "\n\n" + text + "\n")
    try:
        new = [w for w in Model(lang.load(path)).warnings if w not in warned]
    except lang.LangError as e:
        path.write_text(before)
        raise Refused(str(e)) from None
    if new:
        # What the engine would ignore, or warn of, is not worth writing down.
        path.write_text(before)
        raise Refused("; ".join(new))
    return text


# ---------------------------------------------------------------- the server

def handler(path: Path, token: str, port: int):
    lock = threading.Lock()
    hosts = {f"127.0.0.1:{port}", f"localhost:{port}"}

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def send(self, status, body: bytes, kind: str):
            self.send_response(status)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Content-Security-Policy",
                             "default-src 'none'; script-src 'unsafe-inline'; "
                             "style-src 'unsafe-inline'; connect-src 'self'")
            self.end_headers()
            self.wfile.write(body)

        def json(self, status, data):
            self.send(status, json.dumps(data, default=str).encode(), "application/json")

        def allowed(self, api: bool) -> bool:
            # Only this machine, by name: a page elsewhere cannot rebind a name to it.
            if self.headers.get("Host") not in hosts:
                self.json(HTTPStatus.FORBIDDEN, {"error": "unknown host"})
                return False
            if api and not secrets.compare_digest(self.headers.get("X-Bracton-Token", ""), token):
                self.json(HTTPStatus.FORBIDDEN, {"error": "missing token"})
                return False
            return True

        def as_of(self, query) -> date | None:
            text = (query.get("as_of") or [""])[0]
            return date.fromisoformat(text) if re.fullmatch(r"\d{4}-\d{2}-\d{2}", text) else None

        def do_GET(self):
            url = urlparse(self.path)
            if url.path == "/":
                if self.allowed(api=False):
                    page = PAGE.read_text().replace("__TOKEN__", token)
                    self.send(HTTPStatus.OK, page.encode(), "text/html; charset=utf-8")
            elif url.path == "/api/state":
                if self.allowed(api=True):
                    with lock:
                        self.json(HTTPStatus.OK, snapshot(path, self.as_of(parse_qs(url.query))))
            else:
                self.json(HTTPStatus.NOT_FOUND, {"error": "not found"})

        def do_POST(self):
            url = urlparse(self.path)
            if url.path != "/api/record":
                self.json(HTTPStatus.NOT_FOUND, {"error": "not found"})
                return
            if not self.allowed(api=True):
                return
            try:
                size = int(self.headers.get("Content-Length", "0"))
                data = json.loads(self.rfile.read(min(size, 100_000)) or b"{}")
                with lock:
                    text = record(path, data)
                self.json(HTTPStatus.OK, {"recorded": text})
            except (Refused, ValueError, lang.LangError) as e:
                self.json(HTTPStatus.UNPROCESSABLE_ENTITY, {"error": str(e)})

    return Handler


def serve(file: str, port: int = 8765, open_browser: bool = False):
    path = Path(file).resolve()
    program = lang.load(path)
    if program.main.kind not in ("ledger", "case"):
        raise SystemExit(f"{path.name} is a {program.main.kind} file: serve a ledger that uses it")
    token = secrets.token_urlsafe(24)
    server = ThreadingHTTPServer(("127.0.0.1", port), handler(path, token, port))
    url = f"http://127.0.0.1:{port}/"      # not "localhost", which may be another server on ::1
    print(f"Serving {path.name} at {url}  (this machine only; Ctrl-C to stop)")
    if open_browser:
        import webbrowser
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
