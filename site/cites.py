"""The declarations, rules and tables of some files, and what each cites, as JSON, for the site's build.

    python3 site/cites.py rules/fica.brac rules/fit.brac
"""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

from bracton import lang  # noqa: E402


SHOWN = ("unit", "fact", "term", "stub", "judgment", "rule", "table", "contradiction", "exclusive")


def cited(path: Path) -> dict:
    """The file's blocks, each with its text and where each cite is written in it."""
    program = lang.load(path)
    main = program.main
    lines = path.read_text().splitlines()
    blocks, first = {}, None
    for n, line in enumerate(lines):
        if line[:1].isspace() and line.strip() and first is not None:
            blocks[first]["code"] += "\n" + line
        elif line.split()[:1] and line.split()[0] in SHOWN and not line[:1].isspace():
            first = n
            blocks[n] = {"line": n + 1, "code": line, "cites": []}
        else:
            first = None                       # a blank line, a comment or another kind of block ends it
    starts = sorted(blocks)
    for rule in (*program.rules, *program.contradictions):
        for c in rule.cites:
            if c.where.path != main.path:
                continue
            first = max(s for s in starts if s < c.where.line)
            block = blocks[first]
            cite = {"place": c.place, "words": c.words, "line": c.where.line - 1 - first, "url": c.url}
            if cite not in block["cites"]:
                block["cites"].append(cite)
    return {"path": str(path.resolve().relative_to(ROOT)), "about": main.title.split(":")[0],
            "blocks": [blocks[k] for k in sorted(blocks)],
            "stubs": sorted(p for p, d in program.terms.items() if d.stub)}


if __name__ == "__main__":
    json.dump([cited(Path(p)) for p in sys.argv[1:]], sys.stdout, ensure_ascii=False)
