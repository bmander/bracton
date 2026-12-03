"""The text of sections of the United States Code, from govinfo's pages, as paragraphs with their cites.

A paragraph is {"c": "(a)(2)(B)", "i": indentation, "h": 1 for a heading, "t": text}.
"""
import html
import re

LEVEL = {"subsection-head": 0, "paragraph-head": 1, "subparagraph-head": 2, "clause-head": 3, "subclause-head": 4}
DESIGNATOR = re.compile(r"^\[?\(([A-Za-z0-9]+)\)\s*")
ROMAN = re.compile(r"^[ivx]+$|^[IVX]+$")


def depth(d, printed, held):
    """How deep a designator sits: (a) 0, (1) 1, (A) 2, (i) 3, (I) 4, (aa) 5. `printed` is its
    indentation."""
    if d.isdigit():
        return 1
    if len(d) == 2 and d[0] == d[1] and d.islower() and printed >= 4:
        return 5
    if ROMAN.match(d):
        if d.islower():
            return 3 if printed >= 2 or (printed >= 1 and held >= 3) else 0
        return 4 if printed >= 3 else 2
    return 2 if d.isupper() else 0


def clean(s):
    s = re.sub(r"<sup>.*?</sup>", "", s, flags=re.S)
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", s))).strip()


def sections(text):
    """{number: {"title", "page", "paras"}} for every section in one of govinfo's pages."""
    out = {}
    for part in re.split(r"(?=<!-- documentid:)", text):
        m = re.search(r"documentPDFPage:(\d+) -->\s*<!-- itempath:[^>]*/Sec\. [^>]*-->.*?"
                      r"<h3 class=\"section-head\">(.*?)</h3>", part, re.S)
        body = re.search(r"<!-- field-start:statute -->(.*?)<!-- field-end:statute -->", part, re.S)
        head = m and re.match(r"§+\s*([0-9A-Za-z-]+)\.\s*(.*)", clean(m[2]))
        if head and body:
            out[head[1]] = {"title": head[2], "page": int(m[1]), "paras": paragraphs(body[1])}
    return out


def paragraphs(body):
    path, out = [], []
    for _, cls, inner in re.findall(r"<(p|h4) class=\"([^\"]+)\">(.*?)</(?:p|h4)>", body, re.S):
        text = clean(inner)
        if not text or cls == "footnote":
            continue
        head = cls in LEVEL
        em = re.search(r"(\d)em", cls)
        level = LEVEL[cls] if head else int(em[1]) if em else 0
        indent = level
        block = "block" in cls or "flush" in cls
        rest = text
        while not block:
            m = DESIGNATOR.match(rest)
            if not m:
                break
            if not head:
                level = depth(m[1], level, len(path))
            path[level:] = [m[1]]
            rest = rest[m.end():]
            if head or not DESIGNATOR.match(rest):
                break
            level += 1
        cite = path[:level + 1] if block and level < len(path) else list(path)
        out.append({"c": "".join("(%s)" % p for p in cite), "i": indent, "h": int(head), "t": text})
    return out
