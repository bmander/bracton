"""A language server: what an editor needs to check Bracton as it is written.

    python3 -m bracton lsp

Speaks the Language Server Protocol on standard input and output. For each open file it reads
the program that file and all it uses make, with the editor's unsaved text in place of what is
saved, and reports:

- what is refused, and the warnings, where they are;
- for a case, each expectation its outcome does not meet;
- on hover, what a predicate is declared as, and for a rule its gloss and where its text is
  published;
- where a predicate is declared or concluded, where a rule named by `overrides` is, and the file
  a `use` line means;
- each rule's label as a link to the law it encodes;
- the file's outline, and the names that can be written.

The parser stops at the first thing it refuses, so one error is shown at a time. A change is
checked against the open files that read the changed one, and only once the editor has nothing
more waiting to be read.
"""

from __future__ import annotations

import json
import os
import re
import select
import sys
from dataclasses import dataclass, field
from pathlib import Path
from urllib.parse import unquote, urlparse

from . import __version__, lang, names, project
from .engine import Model
from .proof import unmet
from .types import KINDS
from .values import FUNCTIONS
from .where import Where

ERROR, WARNING = 1, 2
FUNCTION, KEYWORD = 3, 14
LABELLED = ("rule", "table", "contradiction", "exclusive", "overrides", "disapplies", "use")  # lines that write labels, or a file
HEAD = re.compile(r'(?:rule|table|contradiction|exclusive)\s+(?P<label>[^\s"]+)|(?:fact|term|judgment|event)\s+(?P<pred>[^\s"(]+)')
SYMBOL_KINDS = {"rule": 12, "table": 18, "contradiction": 12, "exclusive": 12, "fact": 8, "term": 14, "judgment": 11, "event": 24}
DECLARED_AS = {lang.FactDecl: "fact", lang.TermDecl: "term", lang.JudgmentDecl: "judgment"}


def path_of(uri: str) -> Path:
    return Path(unquote(urlparse(uri).path))


def from_utf16(line: str, units: int) -> int:
    """The index into the line of a position the protocol counts in UTF-16 code units."""
    i = 0
    while i < len(line) and units > 0:
        units -= 2 if ord(line[i]) > 0xFFFF else 1
        i += 1
    return i


def to_utf16(line: str, index: int) -> int:
    return sum(2 if ord(c) > 0xFFFF else 1 for c in line[:index])


def span(line_no: int, line: str, start: int, end: int) -> dict:
    return {"start": {"line": line_no, "character": to_utf16(line, start)},
            "end": {"line": line_no, "character": to_utf16(line, end)}}


def point(uri: str, line_no: int) -> dict:
    at = {"line": line_no, "character": 0}
    return {"uri": uri, "range": {"start": at, "end": at}}


def signature(decl) -> str:
    types = decl.types or (None,) * len(decl.atom.args)
    args = ", ".join(a.name + (f": {t}" if t else "") + (f' "{t.note}"' if t and t.note else "")
                     for a, t in zip(decl.atom.args, types))
    text = f"{DECLARED_AS[type(decl)]} {decl.atom.pred}({args})"
    if isinstance(decl.atom.value, lang.Var):
        text += f" = {decl.atom.value.name}" + (f": {decl.value_type}" if decl.value_type else "")
    return text


def concluding(program, pred) -> list:
    return [r for r in program.rules if r.key.pred == pred and r.head is not None]


def labels(line: str):
    """(kind, text, start, end) for each rule label a line writes, or the file it uses, as
    written: the word after `rule`, `table`, `contradiction`, `exclusive` or `use`, and those after
    `overrides` or `disapplies`."""
    code = lang.strip_comment(line)
    first = lang.word(code) if code.strip() else ""
    if first not in LABELLED:
        return
    offset = code.index(first) + len(first)
    for m in re.finditer(r'"[^"]*"|\S+', code[offset:]):
        if first == "disapplies" and m.group() == "for":
            return
        yield ("use" if first == "use" else "label"), m.group(), offset + m.start(), offset + m.end()
        if first not in ("overrides", "disapplies"):
            return                              # only the first word after it


def cited(line: str):
    """(start, end) of what follows each `cites` a line writes: a place, words in quotes, or both."""
    code = lang.strip_comment(line)
    marks = [m for m in re.finditer(r'"[^"]*"|(?<![\w-])cites(?![\w-])', code) if m.group() == "cites"]
    for m, after in zip(marks, [*marks[1:], None]):
        text = code[m.end():after.start() if after else len(code)]
        if text.strip():
            start = m.end() + len(text) - len(text.lstrip())
            yield start, start + len(text.strip())


@dataclass
class Document:
    uri: str
    path: Path                      # resolved
    text: str
    program: lang.Program | None = None         # as it last read without being refused
    reads: frozenset | None = None              # the files of that reading; None if the last was refused
    rules: dict = field(default_factory=dict)   # label: the rules of the program with it
    found: list = field(default_factory=list)   # (uri, diagnostic), from the last check

    @property
    def lines(self) -> list[str]:
        return self.text.split("\n")

    def line(self, n: int) -> str:
        lines = self.lines
        return lines[n] if 0 <= n < len(lines) else ""

    def as_saved(self) -> bool:
        try:
            return self.path.read_text() == self.text
        except OSError:
            return False


class Server:
    def __init__(self):
        self.docs: dict[str, Document] = {}
        self.stale: set = set()         # the open files to check again
        self.sent: dict = {}            # uri: the diagnostics the editor last had for it
        self.out: list[dict] = []
        self.exit_code = 1              # until it is asked to shut down

    # ---- the protocol

    def handle(self, message: dict, more: bool = False) -> list[dict]:
        """What to send back for one message from the editor. With `more` waiting to be read,
        checking is left until they have been."""
        self.out = []
        method, params = message.get("method", ""), message.get("params") or {}
        handler = self.METHODS.get(method)
        try:
            reply = {"result": handler(self, params)} if handler else {
                "error": {"code": -32601, "message": f"{method} is not something this server does"}}
        except Exception as e:          # an editor is better served by an answer than by silence
            reply = {"error": {"code": -32603, "message": f"{type(e).__name__}: {e}"}}
        if "id" in message:
            self.out.append({"jsonrpc": "2.0", "id": message["id"], **reply})
        elif handler and "error" in reply:
            self.notify("window/logMessage", {"type": 1, "message": f"{method}: {reply['error']['message']}"})
        if not more:
            self.settle()
        return self.out

    def notify(self, method: str, params: dict):
        self.out.append({"jsonrpc": "2.0", "method": method, "params": params})

    def initialize(self, params):
        return {"capabilities": {
                    "textDocumentSync": {"openClose": True, "change": 1, "save": True},
                    "hoverProvider": True,
                    "definitionProvider": True,
                    "documentSymbolProvider": True,
                    "documentLinkProvider": {"resolveProvider": False},
                    "completionProvider": {}},
                "serverInfo": {"name": "bracton", "version": __version__}}

    def shutdown(self, params):
        self.exit_code = 0

    # ---- documents

    def opened(self, params):
        item = params["textDocument"]
        doc = self.docs[item["uri"]] = Document(item["uri"], path_of(item["uri"]).resolve(), item["text"])
        self.stale.add(doc.uri)
        if not doc.as_saved():
            self.touched(doc.path)

    def changed(self, params):
        doc = self.docs.get(params["textDocument"]["uri"])
        if doc and params.get("contentChanges"):
            doc.text = params["contentChanges"][-1]["text"]     # the whole text is sent each time
            self.touched(doc.path)

    def saved(self, params):
        self.stale |= set(self.docs)    # files that are not open may have changed where they are saved

    def closed(self, params):
        doc = self.docs.pop(params["textDocument"]["uri"], None)
        if doc and not doc.as_saved():
            self.touched(doc.path)      # what read its unsaved text now reads what is saved

    def touched(self, path: Path):
        """A file's text changed: the open files that read it, or were refused, are to be checked."""
        self.stale |= {d.uri for d in self.docs.values() if d.reads is None or path in d.reads}

    def settle(self):
        """Check what is stale, and tell the editor of each file what is newly so of it."""
        for uri in self.stale & set(self.docs):
            self.docs[uri].found = list(self.diagnose(self.docs[uri]))
        self.stale = set()
        now: dict = {uri: [] for uri in self.docs}
        for doc in self.docs.values():
            for uri, diagnostic in doc.found:
                if diagnostic not in now.setdefault(uri, []):
                    now[uri].append(diagnostic)
        for uri in sorted(set(now) | set(self.sent)):
            if self.sent.get(uri) != now.get(uri, []):
                self.notify("textDocument/publishDiagnostics", {"uri": uri, "diagnostics": now.get(uri, [])})
        self.sent = now

    def diagnose(self, doc: Document):
        """(uri, diagnostic) for everything wrong with the program this file makes."""
        doc.reads = None
        try:
            program = lang.load(doc.path, {d.path: d.text for d in self.docs.values()})
        except lang.LangError as e:
            yield self.diagnostic(doc, e.where, e.text, ERROR)
            return
        except OSError as e:
            yield self.diagnostic(doc, None, str(e), ERROR)
            return
        doc.program, doc.reads, doc.rules = program, frozenset(s.path for s in program.sources), {}
        for r in program.rules:
            doc.rules.setdefault(r.label, []).append(r)
        warnings, unmet_here = list(program.warnings), []
        if program.main.kind in ("ledger", "case"):
            try:
                model = Model(program)
                warnings += model.warnings
                if program.main.kind == "case":
                    unmet_here = list(unmet(model))
            except Exception as e:
                warnings.append(f"could not be worked out: {e}")
        for where, text in [(getattr(w, "where", None), getattr(w, "text", w)) for w in warnings] + unmet_here:
            yield self.diagnostic(doc, where, text, WARNING)

    def diagnostic(self, doc: Document, where, text: str, severity: int):
        """A message at its place, or at the top of this file if it has none."""
        target, line_no = (self.open_at(where.path), where.line - 1) if where else (doc, 0)
        uri = target.uri if target else where.path.as_uri()
        line = target.line(line_no) if target else ""
        rng = span(line_no, line, len(line) - len(line.lstrip()), len(line.rstrip()))
        if not target:
            rng["end"]["character"] = 10_000    # the line's length is the editor's to know
        return uri, {"range": rng, "severity": severity, "source": "bracton", "message": text}

    def open_at(self, path: Path) -> Document | None:
        return next((d for d in self.docs.values() if d.path == path), None)

    def uri_of(self, path: Path) -> str:
        doc = self.open_at(path)
        return doc.uri if doc else path.as_uri()

    # ---- what is under the cursor

    def doc_of(self, params) -> Document | None:
        """The open file a request is about, if it has been read at least once."""
        doc = self.docs.get(params["textDocument"]["uri"])
        return doc if doc and doc.program else None

    def under(self, params):
        """(the file, kind, text, start, end) for what a request's position is on: a rule's label,
        the file after `use`, or a name. None if it is on none of them."""
        doc = self.doc_of(params)
        if not doc:
            return None
        line = doc.line(params["position"]["line"])
        at = from_utf16(line, params["position"]["character"])
        for kind, text, start, end in labels(line):
            if start <= at <= end:
                return doc, kind, text, start, end
        start = end = at
        while start > 0 and names.continues_name(line[start - 1]):
            start -= 1
        while end < len(line) and names.continues_name(line[end]):
            end += 1
        if start == end or not names.starts_name(line[start]):
            return None
        return doc, "name", names.normal(line[start:end]), start, end

    def rules_labelled(self, doc: Document, label: str) -> list:
        """The rules a label written in this file means."""
        source = next((s for s in doc.program.sources if s.path == doc.path), None)
        return doc.rules.get(lang.qualify(names.normal(label), source), []) if source else []

    def used(self, doc: Document, text: str) -> Path | None:
        """The file a `use` means, from what is written after it."""
        if text.startswith('"'):
            return (doc.path.parent / text.strip('"')).resolve()
        parts, root = project.parts_of(text), project.find_root(doc.path.parent)
        return project.file(root, parts) if parts and root else None

    def hover(self, params):
        found = self.under(params)
        if not found:
            return None
        doc, kind, text, start, end = found
        program, parts = doc.program, []
        if kind == "label":
            rules = self.rules_labelled(doc, text)
            if rules:
                r = rules[0]
                parts = [f"**rule** `{r.label}`"] + ([f"“{r.gloss}”"] if r.gloss else [])
                parts += [f"[Where it is published]({r.url})"] if r.url else []
                parts += [f"[“{c.words}”]({c.url})" for c in r.cites if c.words and c.url]
                parts.append(f"*{r.where}*")
        elif kind == "use":
            path = self.used(doc, text)
            source = next((s for s in program.sources if s.path == path), None)
            if source:
                parts = [f"**{source.kind}** `{source.name}`", source.title, f"*{path}*"]
        else:
            decl = lang.declared(program, text)
            if decl:
                gloss = decl.question if isinstance(decl, lang.JudgmentDecl) else decl.gloss
                parts = [f"```bracton\n{signature(decl)}\n```"] + ([gloss] if gloss else []) + [f"*{decl.where}*"]
            rules = concluding(program, text)
            if rules:
                parts.append("concluded by " + ", ".join(f"`{r.label}`" for r in rules[:6])
                             + (", …" if len(rules) > 6 else ""))
            if not parts and text in FUNCTIONS:
                parts = [f"**function** `{text}`"]
        if not parts:
            return None
        line_no = params["position"]["line"]
        return {"contents": {"kind": "markdown", "value": "\n\n".join(parts)},
                "range": span(line_no, doc.line(line_no), start, end)}

    def definition(self, params):
        found = self.under(params)
        if not found:
            return []
        doc, kind, text, _, _ = found
        if kind == "use":
            path = self.used(doc, text)
            return [point(self.uri_of(path), 0)] if path and path.exists() else []
        if kind == "label":
            wheres = [r.where for r in self.rules_labelled(doc, text)]
        else:
            decl = lang.declared(doc.program, text)
            wheres = [decl.where] if decl else [r.where for r in concluding(doc.program, text)]
        return [point(self.uri_of(w.path), w.line - 1) for w in dict.fromkeys(wheres) if isinstance(w, Where)]

    def links(self, params):
        """Each rule's label, as a link to where the law it encodes is published; each `use`, to its file."""
        doc = self.doc_of(params)
        out, cites = [], {}
        for r in doc.program.rules if doc and doc.program else ():
            for c in r.cites:
                if c.where.path == doc.path and c.url:
                    cites.setdefault(c.where.line - 1, {})[c.place, c.words] = c.url
        for n, line in enumerate(doc.lines if doc else []):
            for (start, end), target in zip(cited(line), cites.get(n, {}).values()):
                out.append({"range": span(n, line, start, end), "target": target})
            if line[:1].isspace():
                continue
            for kind, text, start, end in labels(line):
                if kind == "use":
                    path = self.used(doc, text)
                    target = self.uri_of(path) if path and path.exists() else None
                else:
                    target = next((r.url for r in self.rules_labelled(doc, text) if r.url), None)
                if target:
                    out.append({"range": span(n, line, start, end), "target": target})
        return out

    def symbols(self, params):
        doc = self.docs.get(params["textDocument"]["uri"])
        lines, out = doc.lines if doc else [], []
        for n, raw in enumerate(lines):
            line = lang.strip_comment(raw)
            m = HEAD.match(line)
            if not m:
                continue
            last = n
            for k in range(n + 1, len(lines)):          # the block runs to the last indented line
                if lines[k][:1].isspace() and lang.strip_comment(lines[k]).strip():
                    last = k
                elif lang.strip_comment(lines[k]).strip():
                    break
            kind, gloss = lang.word(line), re.search(r'"([^"]*)"', line)
            out.append({"name": m[m.lastgroup], "kind": SYMBOL_KINDS[kind],
                        "detail": gloss.group(1) if gloss else kind,
                        "range": {"start": {"line": n, "character": 0},
                                  "end": {"line": last, "character": to_utf16(lines[last], len(lines[last]))}},
                        "selectionRange": span(n, raw, m.start(m.lastgroup), m.end(m.lastgroup))})
        return out

    def completion(self, params):
        doc = self.doc_of(params)
        items = {}
        if doc:
            program = doc.program
            for pred, decl in {**program.facts, **program.terms, **program.judgments}.items():
                items[pred] = {"label": pred, "kind": FUNCTION, "detail": signature(decl)}
            for r in program.rules:
                items.setdefault(r.key.pred, {"label": r.key.pred, "kind": FUNCTION, "detail": "concluded by a rule"})
        for fn in FUNCTIONS:
            items.setdefault(fn, {"label": fn, "kind": FUNCTION, "detail": "function"})
        for word in sorted(lang.RESERVED | set(lang.AGGREGATES) | set(KINDS)):
            items.setdefault(word, {"label": word, "kind": KEYWORD})
        return list(items.values())

    METHODS = {
        "initialize": initialize, "shutdown": shutdown,
        "textDocument/didOpen": opened, "textDocument/didChange": changed,
        "textDocument/didSave": saved, "textDocument/didClose": closed,
        "textDocument/hover": hover, "textDocument/definition": definition,
        "textDocument/documentLink": links, "textDocument/documentSymbol": symbols,
        "textDocument/completion": completion,
    }


# ---------------------------------------------------------------- the wire

class Reader:
    """Messages from a stream, and whether more are waiting to be read."""

    def __init__(self, stream):
        self.fd, self.buffer = stream.fileno(), b""

    def fill(self) -> bool:
        data = os.read(self.fd, 1 << 16)
        self.buffer += data
        return bool(data)

    def message(self) -> dict | None:
        """The next message, waiting for it if need be; None once there are no more."""
        while b"\r\n\r\n" not in self.buffer:
            if not self.fill():
                return None
        head, _, self.buffer = self.buffer.partition(b"\r\n\r\n")
        length = next(int(value) for name, _, value in (h.partition(b":") for h in head.split(b"\r\n"))
                      if name.strip().lower() == b"content-length")
        while len(self.buffer) < length:
            if not self.fill():
                return None
        body, self.buffer = self.buffer[:length], self.buffer[length:]
        return json.loads(body)

    def more(self) -> bool:
        if self.buffer:
            return True
        try:
            return bool(select.select([self.fd], [], [], 0)[0])
        except (OSError, ValueError):       # where waiting cannot be asked of a pipe, check at once
            return False


def write_message(stream, message: dict):
    body = json.dumps(message, ensure_ascii=False).encode()
    stream.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    stream.flush()


def run() -> int:
    """Serve until told to exit, or until there is nothing more to read. A change with more
    behind it is not checked until they have been read."""
    reader, server = Reader(sys.stdin.buffer), Server()
    while True:
        message = reader.message()
        if message is None or message.get("method") == "exit":
            return server.exit_code
        for reply in server.handle(message, more=reader.more()):
            write_message(sys.stdout.buffer, reply)
