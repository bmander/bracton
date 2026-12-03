"""Build the companion site: every official page of a title on one plane, with Bracton beside
the pages it encodes.

    /usr/bin/python3 site/build.py            what changed since the last build
    /usr/bin/python3 site/build.py --images   the page images and PDFs too, from scratch

Needs Pillow, and poppler's pdftoppm, pdftotext and pdftocairo. The interpreter is run with
`python3`, to read what the rules cite. What it fetches is kept in site/cache, and the site is
written to site/build: a static folder, as GitHub Pages serves one.

The pictures do not depend on what is encoded: only data.js changes when a rule cites something new.
  a{W}_{N}.webp   pages W pixels wide, in reading order, many to a file, for when they are small
  c{N}.pdf        the official PDF, CHUNK pages to a file, which the browser draws when they are large
"""
import json
import re
import subprocess
import sys
import urllib.request
from pathlib import Path

from PIL import Image

import usc

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
CACHE, OUT = HERE / "cache", HERE / "build"
TITLE = json.loads((HERE / "title26.json").read_text())
# each file of rules shown, and the chapters of the title whose text it cites
RULES = {"rules/fica.brac": ["subtitleC-chap21"], "rules/fit.brac": ["subtitleC-chap24"]}
N = TITLE["pages"]
POINTS = (612, 792)                       # a page of the official PDF
UNIT = 850 / POINTS[0]                    # the page script draws a page 850 wide
WIDTHS = (16, 32, 64, 128, 256)           # the pictures of the pages, small to large
ATLAS = 2048
CHUNK = 16


def fetched(name, url):
    """A file from the publisher, kept from one build to the next."""
    CACHE.mkdir(exist_ok=True)
    path = CACHE / name
    if not path.exists():
        print("fetching", url, flush=True)
        with urllib.request.urlopen(url) as r:
            path.write_bytes(r.read())
    return path


def norm(s):
    return re.sub(r"[^a-z0-9]", "", s.lower())


# ---- where each cited passage is printed

class Printed:
    """A run of pages as one string of letters and digits, each knowing the word it came from."""

    def __init__(self, pdf, first, last):
        xml = subprocess.run(["pdftotext", "-bbox", "-f", str(first), "-l", str(last), str(pdf), "-"],
                             capture_output=True, text=True, check=True).stdout
        self.words, page = [], first - 1
        for m in re.finditer(r"<page |<word xMin=\"([\d.]+)\" yMin=\"([\d.]+)\" xMax=\"([\d.]+)\" yMax=\"([\d.]+)\">(.*?)</word>", xml):
            if m[1] is None:
                page += 1
            elif float(m[4]) > 50:                                  # below the running head
                text = m[5].replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", '"')
                self.words.append((page, float(m[1]), float(m[2]), float(m[3]), float(m[4]), text))
        chars, self.owner = [], []
        for i, w in enumerate(self.words):
            n = norm(w[5])
            chars.append(n)
            self.owner.extend([i] * len(n))
        self.text = "".join(chars)

    def find(self, text, start=0):
        n = norm(text)
        at = self.text.find(n, start)
        return (at, at + len(n)) if at >= 0 else None

    def rects(self, a, z):
        """A rectangle for each printed line of the words holding letters a..z: [page - 1, x, y, w, h]."""
        lines = []
        for i in range(self.owner[a], self.owner[z - 1] + 1):
            page, x0, y0, x1, y1, _ = self.words[i]
            last = lines[-1] if lines else None
            if last and last[0] == page and abs(last[2] - y0) < 3 and x0 >= last[3] - 1:
                last[3], last[4], last[2] = x1, max(last[4], y1), min(last[2], y0)
            else:
                lines.append([page, x0, y0, x1, y1])
        return [[p - 1, round((x0 - 1.5) * UNIT, 1), round((y0 - 1.2) * UNIT, 1), round((x1 - x0 + 3) * UNIT, 1),
                 round((y1 - y0 + 2.4) * UNIT, 1)] for p, x0, y0, x1, y1 in lines]


def located(pdf):
    """The files' blocks, and the passages they cite with where each is printed. Stops at a cite the
    printed text does not bear out."""
    files = json.loads(subprocess.run(["python3", str(HERE / "cites.py"), *[str(ROOT / f) for f in RULES]],
                                      capture_output=True, text=True, check=True).stdout)
    text = {}
    for chapters in RULES.values():
        for chapter in chapters:
            page = fetched(chapter + ".htm", TITLE["text"].format(chapter))
            text.update(usc.sections(page.read_text(encoding="utf-8")))
    starts = sorted(s["page"] for s in text.values())
    printed, found = {}, {}
    for f in files:
        for block in f["blocks"]:
            block["links"] = []
            for cite in block.pop("cites"):
                where = f"{f['path']}:{block['line'] + cite['line']}: cites {cite['place']}"
                m = re.fullmatch(r"(\d+[A-Z]?)((?:\([^)]+\))+)", cite["place"])
                if not m or m[1] not in text:
                    sys.exit(f"{where}: not a subsection of a section whose text was fetched")
                number, path = m[1], m[2]
                sec = text[number]
                if number not in printed:
                    after = [p for p in starts if p > sec["page"]]
                    printed[number] = Printed(pdf, sec["page"], min((after[0] if after else N) + 1, sec["page"] + 40, N))
                p = printed[number]
                key = (number, path)
                if key not in found:
                    para = next((x for x in sec["paras"] if x["c"] == path and not x["h"]), None)
                    if not para:
                        sys.exit(f"{where}: section {number} has no {path}")
                    head = p.find(f"{number} {sec['title'][:30]}") or (0, 0)
                    hit = p.find(para["t"], head[1])
                    if not hit:                                   # a footnote or a head broke it: tie its ends
                        n = norm(para["t"])
                        a = p.find(n[:60], head[1])
                        z = a and p.find(n[-40:], a[0])
                        hit = (a[0], z[1]) if a and z and 0.7 < (z[1] - a[0]) / len(n) < 1.4 else None
                    if not hit:
                        sys.exit(f"{where}: not printed as the text has it")
                    found[key] = {"sec": number, "cite": path, "span": hit, "wash": p.rects(*hit)}
                passage = found[key]
                link = {"p": key, "line": cite["line"]}
                if cite["words"]:
                    hit = p.find(cite["words"], passage["span"][0])
                    if not hit or hit[1] > passage["span"][1]:
                        sys.exit(f"{where}: {number}{path} does not say \"{cite['words']}\"")
                    link["phrase"] = p.rects(*hit)
                block["links"].append(link)
    keys = sorted(found, key=lambda k: found[k]["wash"][0][:1] + [found[k]["wash"][0][1] > 425] + found[k]["wash"][0][2:3])
    index = {k: i for i, k in enumerate(keys)}
    for f in files:
        for block in f["blocks"]:
            for link in block["links"]:
                link["p"] = index[link["p"]]
    return files, [{"sec": found[k]["sec"], "cite": found[k]["cite"], "wash": found[k]["wash"]} for k in keys]


# ---- the pictures

def levels():
    out = []
    for w in WIDTHS:
        h = round(w * POINTS[1] / POINTS[0])
        cols = ATLAS // w
        rows = 3 if w == 256 else ATLAS // h              # the largest in short strips: few pages are seen at once
        out.append({"w": w, "h": h, "cols": cols, "per": cols * rows})
    return out


def pictures(pdf):
    """Every page at each width, in reading order, many to a file."""
    spec = levels()
    sheets = [None] * len(spec)
    big = (512, round(512 * POINTS[1] / POINTS[0]))

    def put(level, slot, image):
        s = spec[level]
        cell = slot % s["per"]
        if cell == 0:
            rows = -(-min(s["per"], N - slot) // s["cols"])
            sheets[level] = Image.new("L", (s["cols"] * s["w"], rows * s["h"]), 255)
        sheets[level].paste(image, (cell % s["cols"] * s["w"], cell // s["cols"] * s["h"]))
        if cell == s["per"] - 1 or slot == N - 1:
            sheets[level].convert("RGB").save(OUT / f"a{s['w']}_{slot // s['per']}.webp", "WEBP", quality=52, method=4)

    for first in range(1, N + 1, 200):
        last = min(N, first + 199)
        proc = subprocess.Popen(["pdftoppm", "-gray", "-scale-to-x", str(big[0]), "-scale-to-y", str(big[1]),
                                 "-f", str(first), "-l", str(last), str(pdf)], stdout=subprocess.PIPE)
        for page in range(first, last + 1):
            assert proc.stdout.readline().strip() == b"P5", "not a grey image"
            w, h = map(int, proc.stdout.readline().split())
            proc.stdout.readline()
            image = Image.frombytes("L", (w, h), proc.stdout.read(w * h))
            for level, s in enumerate(spec):
                put(level, page - 1, image.resize((s["w"], s["h"]), Image.LANCZOS))
        proc.wait()
        print("pictures through page", last, flush=True)


def chunks(pdf):
    """The official PDF, a few pages to a file, for the browser to draw from."""
    for first in range(1, N + 1, CHUNK):
        subprocess.run(["pdftocairo", "-pdf", "-f", str(first), "-l", str(min(N, first + CHUNK - 1)), str(pdf),
                        str(OUT / f"c{(first - 1) // CHUNK:03d}.pdf")], check=True)
        if (first - 1) // CHUNK % 40 == 0:
            print("PDF through page", min(N, first + CHUNK - 1), flush=True)


def main():
    OUT.mkdir(exist_ok=True)
    pdf = fetched("title.pdf", TITLE["pdf"])
    files, passages = located(pdf)
    data = {k: TITLE[k] for k in ("edition", "title", "name", "pages", "subtitles", "parts")}
    data.update(files=files, passages=passages, levels=levels(), chunk=CHUNK, points=list(POINTS))
    (OUT / "data.js").write_text("window.CODE = " + json.dumps(data, ensure_ascii=False, separators=(",", ":")) + ";\n")
    (OUT / "plane.js").write_text((HERE / "plane.js").read_text())
    page = (HERE / "page.html").read_text()
    (OUT / "index.html").write_text(
        '<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n'
        '<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">\n'
        "<style>body{margin:0}[hidden]{display:none!important}</style>\n" + page.replace("</style>\n", "</style>\n</head>\n<body>\n", 1)
        + "</body>\n</html>\n")
    (OUT / ".nojekyll").write_text("")
    images = "--images" in sys.argv
    if images or not (OUT / f"a{WIDTHS[0]}_0.webp").exists():
        pictures(pdf)
    if images or not (OUT / "c000.pdf").exists():
        chunks(pdf)
    sizes = {}
    for f in OUT.iterdir():
        kind = "pictures" if f.suffix == ".webp" else "PDF" if f.suffix == ".pdf" else "page"
        sizes[kind] = sizes.get(kind, 0) + f.stat().st_size
    print(f"{len(passages)} passages on {len({r[0] for p in passages for r in p['wash']})} pages;",
          ", ".join(f"{k} {v / 1e6:.1f} MB" for k, v in sorted(sizes.items())), f"in {len(list(OUT.iterdir()))} files")


if __name__ == "__main__":
    main()
