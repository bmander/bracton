"""What each rule and table of some files cites, as JSON, for the site's build.

    python3 site/cites.py rules/fica.brac rules/fit.brac
"""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

from bracton import lang  # noqa: E402


def cited(path: Path) -> dict:
    """The file's blocks that cite, each with its text and where each cite is written in it."""
    program = lang.load(path)
    main = program.main
    lines = path.read_text().splitlines()
    blocks = {}
    for rule in program.rules:
        for c in rule.cites:
            if c.where.path != main.path:
                continue
            first = c.where.line - 1
            while lines[first][:1].isspace():
                first -= 1
            last = first + 1
            while last < len(lines) and lines[last][:1].isspace() and lines[last].strip():
                last += 1
            block = blocks.setdefault(first, {"line": first + 1, "code": "\n".join(lines[first:last]), "cites": []})
            cite = {"place": c.place, "words": c.words, "line": c.where.line - 1 - first, "url": c.url}
            if cite not in block["cites"]:
                block["cites"].append(cite)
    return {"path": str(path.resolve().relative_to(ROOT)), "about": main.title.split(":")[0],
            "blocks": [blocks[k] for k in sorted(blocks)]}


if __name__ == "__main__":
    json.dump([cited(Path(p)) for p in sys.argv[1:]], sys.stdout, ensure_ascii=False)
