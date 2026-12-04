"""Build the companion site: every official page of a title on one plane, with Bracton beside
the pages it encodes.

    /usr/bin/python3 site/build.py            what changed since the last build
    /usr/bin/python3 site/build.py --images   the page images, PDFs and text too, from scratch

Needs Pillow, and poppler's pdftoppm, pdftotext and pdftocairo. The interpreter is run with
`python3`, to read what the rules cite. What it fetches is kept in site/cache, and the site is
written to site/build: a static folder, as GitHub Pages serves one.

The pictures do not depend on what is encoded: only data.js changes when a rule cites something new.
  a{W}_{N}.webp   pages W pixels wide, in reading order, many to a file, for when they are small
  c{N}.pdf        the official PDF, CHUNK pages to a file, which the browser draws when they are large
  t{N}.txt        the words of the pages, TEXT pages to a file, which the search reads
"""
import hashlib
import json
import re
import subprocess
import sys
import time
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

import usc

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
CACHE, OUT = HERE / "cache", HERE / "build"
TITLE = json.loads((HERE / "title26.json").read_text())
# each file of rules shown, and the chapters of the title whose text it cites
RULES = {"rules/title26/sec1.brac": ["subtitleA-chap1-subchapA-partI", "subtitleA-chap1-subchapB-partV"],
         "rules/title26/sec1_notes.brac": ["subtitleA-chap1-subchapA-partI"],
         "rules/title26/sec2.brac": ["subtitleA-chap1-subchapA-partI"],
         "rules/title26/sec3.brac": ["subtitleA-chap1-subchapA-partI"],
         "rules/title26/sec11.brac": ["subtitleA-chap1-subchapA-partII"],
         "rules/title26/sec15.brac": ["subtitleA-chap1-subchapA-partIII"],
         "rules/title26/sec21.brac": ["subtitleA-chap1-subchapA-partIV-subpartA"],
         "rules/title26/sec22.brac": ["subtitleA-chap1-subchapA-partIV-subpartA"],
         "rules/title26/sec23.brac": ["subtitleA-chap1-subchapA-partIV-subpartA"],
         "rules/title26/sec24.brac": ["subtitleA-chap1-subchapA-partIV-subpartA", "subtitleA-chap1-subchapB-partV"],
         "rules/title26/sec25.brac": ["subtitleA-chap1-subchapA-partIV-subpartA"],
         "rules/title26/sec25A.brac": ["subtitleA-chap1-subchapA-partIV-subpartA"],
         "rules/title26/sec25B.brac": ["subtitleA-chap1-subchapA-partIV-subpartA"],
         "rules/title26/sec25C.brac": ["subtitleA-chap1-subchapA-partIV-subpartA"],
         "rules/title26/sec25D.brac": ["subtitleA-chap1-subchapA-partIV-subpartA"],
         "rules/title26/sec25E.brac": ["subtitleA-chap1-subchapA-partIV-subpartA"],
         "rules/title26/sec26.brac": ["subtitleA-chap1-subchapA-partIV-subpartA", "subtitleA-chap1-subchapA-partIV-subpartB"],
         "rules/title26/sec27.brac": ["subtitleA-chap1-subchapA-partIV-subpartB"],
         "rules/title26/sec30C.brac": ["subtitleA-chap1-subchapA-partIV-subpartB"],
         "rules/title26/sec30D.brac": ["subtitleA-chap1-subchapA-partIV-subpartB"],
         "rules/title26/sec31.brac": ["subtitleA-chap1-subchapA-partIV-subpartC"],
         "rules/title26/sec32.brac": ["subtitleA-chap1-subchapA-partIV-subpartC"],
         "rules/title26/sec35.brac": ["subtitleA-chap1-subchapA-partIV-subpartC"],
         "rules/title26/sec36.brac": ["subtitleA-chap1-subchapA-partIV-subpartC"],
         "rules/title26/sec36B.brac": ["subtitleA-chap1-subchapA-partIV-subpartC"],
         "rules/title26/sec38.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec44.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45B.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45C.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45E.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45G.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45W.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45F.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45L.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec40B.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45U.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45O.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec43.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45I.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec39.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45V.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45J.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45A.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45H.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec40A.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec40.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45D.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec41.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45Y.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45Z.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45X.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45Q.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/elsewhere.brac": ["subtitleA-chap1-subchapA-partIV-subpartD", "subtitleA-chap1-subchapB-partV"],
         "rules/title26/sec7703.brac": ["subtitleF-chap79"],
         "rules/title26/sec61.brac": ["subtitleA-chap1-subchapB-partI"],
         "rules/title26/sec62.brac": ["subtitleA-chap1-subchapB-partI"],
         "rules/title26/sec7701.brac": ["subtitleF-chap79"],
         "rules/title26/sec7701b.brac": ["subtitleF-chap79"],
         "rules/title26/sec6413.brac": ["subtitleF-chap65"],
         "rules/title26/sec408p.brac": ["subtitleA-chap1-subchapD-partI-subpartA"],
         "rules/title26/sec152.brac": ["subtitleA-chap1-subchapB-partV", "subtitleA-chap1-subchapA-partI"],
         "rules/title26/sec63.brac": ["subtitleA-chap1-subchapB-partI", "subtitleA-chap1-subchapB-partV",
                                      "subtitleA-chap1-subchapB-partVI", "subtitleA-chap1-subchapA-partI"],
         "rules/title26/sec45N.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45P.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45R.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45S.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45T.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec45AA.brac": ["subtitleA-chap1-subchapA-partIV-subpartD"],
         "rules/title26/sec33.brac": ["subtitleA-chap1-subchapA-partIV-subpartC"],
         "rules/title26/sec34.brac": ["subtitleA-chap1-subchapA-partIV-subpartC"],
         "rules/fica.brac": ["subtitleC-chap21"], "rules/fit.brac": ["subtitleC-chap24"]}
# a form the browser works out, a sheet wide, beside a page
FORMS = [{"id": "tax-form", "page": 25}]
# a file whose rules cite provisions set out as notes: the section they are printed under
NOTES = {"rules/title26/sec1.brac": "1", "rules/title26/sec1_notes.brac": "1", "rules/title26/sec11.brac": "11",
         "rules/title26/sec21.brac": "21", "rules/title26/sec22.brac": "22", "rules/title26/sec23.brac": "23", "rules/title26/sec24.brac": "24", "rules/title26/sec25.brac": "25", "rules/title26/sec25A.brac": "25A", "rules/title26/sec25B.brac": "25B", "rules/title26/sec25C.brac": "25C", "rules/title26/sec25D.brac": "25D", "rules/title26/sec25E.brac": "25E", "rules/title26/sec26.brac": "26", "rules/title26/sec32.brac": "32", "rules/title26/sec35.brac": "35", "rules/title26/sec36.brac": "36", "rules/title26/sec36B.brac": "36B", "rules/title26/sec30D.brac": "30D", "rules/title26/sec30C.brac": "30C", "rules/title26/sec45E.brac": "45E", "rules/title26/sec45S.brac": "45S", "rules/title26/sec45P.brac": "45P", "rules/title26/sec45C.brac": "45C", "rules/title26/sec45G.brac": "45G", "rules/title26/sec45W.brac": "45W", "rules/title26/sec45L.brac": "45L", "rules/title26/sec45.brac": "45", "rules/title26/sec45Q.brac": "45Q", "rules/title26/sec45X.brac": "45X", "rules/title26/sec45Z.brac": "45Z", "rules/title26/sec45Y.brac": "45Y", "rules/title26/sec41.brac": "41", "rules/title26/sec45D.brac": "38", "rules/title26/sec40.brac": "40", "rules/title26/sec40A.brac": "40A", "rules/title26/sec45H.brac": "38", "rules/title26/sec45A.brac": "38", "rules/title26/sec45J.brac": "38", "rules/title26/sec45V.brac": "45V", "rules/title26/sec39.brac": "39", "rules/title26/sec45I.brac": "38", "rules/title26/sec43.brac": "43", "rules/title26/sec45O.brac": "38", "rules/title26/sec45U.brac": "45U", "rules/title26/sec40B.brac": "40B", "rules/title26/sec61.brac": "61", "rules/title26/sec62.brac": "62", "rules/title26/sec63.brac": "63"}
N = TITLE["pages"]
POINTS = (612, 792)                       # a page of the official PDF
UNIT = 850 / POINTS[0]                    # the page script draws a page 850 wide
WIDTHS = (16, 32, 64, 128, 256)           # the pictures of the pages, small to large
ATLAS = 2048
CHUNK = 16
TEXT = 256
SHELF = [f"t{i:02d}.txt" for i in range(-(-N // TEXT))]   # the files of the words of the pages
HEAD = 50                                 # the running head is above this, in points from the top
# what the search folds the printer's quotes and dashes to, so a browser keeps the words a byte to a letter
PLAIN = str.maketrans({"\u2018": "'", "\u2019": "'", "\u2013": "-", "\u2014": "-", "\u2026": "...", "\u2044": "/", "\u02b9": "'"})


def fetched(name, url):
    """A file from the publisher, kept from one build to the next."""
    CACHE.mkdir(exist_ok=True)
    path = CACHE / name
    if not path.exists():
        print("fetching", url, flush=True)
        # govinfo has answered urllib with a 502 where it answered curl: a few tries, then curl; and
        # it answers for a file it has not with a page of its own, sent from /error
        part = path.with_name(path.name + ".part")
        def arrived(final):
            if urllib.parse.urlparse(final).path.rstrip("/") == "/error":
                sys.exit(f"the publisher has no {url}")
        for wait in (0, 5, 20, None):
            try:
                request = urllib.request.Request(url, headers={"User-Agent": "bracton-site-build"})
                with urllib.request.urlopen(request, timeout=120) as r:
                    arrived(r.geturl())
                    part.write_bytes(r.read())
                break
            except OSError as e:
                print(f"  {e}", flush=True)
                if wait is None:
                    arrived(subprocess.run(["curl", "-fsSL", "--retry", "3", "-w", "%{url_effective}", "-o", str(part), url],
                                           check=True, capture_output=True, text=True).stdout)
                else:
                    time.sleep(wait)
        part.replace(path)                # whole or not at all, so a failed fetch is not kept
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
            elif float(m[4]) > HEAD:                                # below the running head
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

    def noted(self, place, words):
        """Where a note says some words. A place written PL103-66.13201(d) is section 13201(d) of
        Pub. L. 103-66: the words are those nearest after the note that names it, by as much of the
        provision as the note's heading gives. With the punctuation gone, the section's number follows
        the law's at once ("Pub. L. 115-97, § 13001(a)") or after a word ("title XIII, § 13201(d)")."""
        n = norm(words)
        hits = [m.start() for m in re.finditer(re.escape(n), self.text)]
        law = re.fullmatch(r"PL(\d+)-(\d+)\.(\d+)((?:\([^)]+\))*)", place)
        if not law or not hits:
            return (hits[0], hits[0] + len(n)) if hits else None
        parts = re.findall(r"\(([^)]+)\)", law[4])
        for keep in range(len(parts), -1, -1):
            named = [m.end() for m in re.finditer(f"publ{law[1]}{law[2]}(?:[a-z0-9]{{0,60}}?[a-z])?{law[3]}{''.join(parts[:keep])}"
                                                  "(?![0-9])", self.text)]
            near = [(h - max(a for a in named if a <= h), h) for h in hits if any(a <= h for a in named)]
            if near:
                at = min(near)[1]
                return (at, at + len(n))
        return None

    def aligned(self, text, start=0):
        """Where a paragraph is printed, as runs of letters: one run, or several where a footnote, a
        column or a page comes between its parts. None if less than nine tenths of it is found."""
        n = norm(text)
        whole = self.text.find(n, start)
        if whole >= 0:
            return [(whole, whole + len(n))]
        runs, at, found = [], 0, 0
        while at < len(n):
            seed = n[at:at + 24]
            hit = self.text.find(seed, start)
            if hit < 0:
                hit = self.text.find(seed)
            if hit < 0 or len(seed) < 8:
                at += 1
                continue
            size = len(seed)
            while at + size < len(n) and hit + size < len(self.text) and self.text[hit + size] == n[at + size]:
                size += 1
            runs.append((hit, hit + size))
            at, found = at + size, found + size
        return runs if found >= 0.9 * len(n) else None

    def placed(self, paras, at, start):
        """Where the paragraph at that place in a section is printed. A short one, or one the section
        says twice, is known by what is printed before and after it."""
        n = norm(paras[at]["t"])
        before = norm(paras[at - 1]["t"]) if at else ""
        after = norm(paras[at + 1]["t"]) if at + 1 < len(paras) else ""
        for lead, tail in ((before, after), ("", after), (before, "")):
            if lead or tail:
                hit = self.text.find(lead + n + tail, start)
                if hit >= 0:
                    return [(hit + len(lead), hit + len(lead) + len(n))]
        return self.aligned(paras[at]["t"], start) if len(n) >= 30 else None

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
                m = re.fullmatch(r"(\d+[A-Z]*)((?:\([^)]+\))*)", cite["place"])   # "27": a section's undivided text
                number = m[1] if m and m[1] in text else NOTES.get(f["path"])
                if not number:
                    sys.exit(f"{where}: not a subsection of a section whose text was fetched")
                sec = text[number]
                if number not in printed:
                    after = [p for p in starts if p > sec["page"]]
                    printed[number] = Printed(pdf, sec["page"], min((after[0] if after else N) + 1, sec["page"] + 40, N))
                p = printed[number]
                if not m or m[1] not in text:              # a provision set out as a note under the section
                    hit = cite["words"] and p.noted(cite["place"], cite["words"])
                    if not hit:
                        sys.exit(f"{where}: the notes under section {number} do not say \"{cite['words']}\"")
                    key = (number, cite["place"], hit)
                    found[key] = {"sec": number, "cite": cite["place"], "runs": [hit], "head": 0, "wash": p.rects(*hit)}
                    block["links"].append({"p": key, "line": cite["line"], "phrase": p.rects(*hit)})
                    continue
                path = m[2]
                key = (number, path)
                if key not in found:
                    at = next((i for i, x in enumerate(sec["paras"]) if x["c"] == path and not x["h"]), None)
                    if at is None:
                        sys.exit(f"{where}: section {number} has no {path}")
                    head = p.find(f"{number} {sec['title'][:30]}") or (0, 0)
                    runs = p.placed(sec["paras"], at, head[1])
                    if not runs:
                        sys.exit(f"{where}: not printed as the text has it")
                    found[key] = {"sec": number, "cite": path, "runs": runs, "head": head[1],
                                  "wash": [r for run in runs for r in p.rects(*run)]}
                passage = found[key]
                link = {"p": key, "line": cite["line"]}
                if cite["words"]:
                    n = norm(cite["words"])
                    hit = next(((a + at, a + at + len(n)) for a, z in passage["runs"]
                                for at in [p.text[a:z].find(n)] if at >= 0), None)
                    # words set apart from the paragraph they belong to, as a table under it is:
                    # the next place they are printed after it, or else the first in the section
                    hit = hit or p.find(n, passage["runs"][-1][1]) or p.find(n, passage["head"]) or p.find(n)
                    if not hit:
                        sys.exit(f"{where}: section {number} does not say \"{cite['words']}\"")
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


def texts(pdf):
    """The words of every page, for the search: a page to a line, the sections its running head names,
    a tab, and the text under the head, as poppler reads it (a word broken over two lines made whole
    again), with the dots that lead across a table to a number made one, and the printer's quotes and
    dashes made plain."""
    def read(band):
        top, height = band
        return subprocess.run(["pdftotext", "-x", "0", "-y", str(top), "-W", str(POINTS[0]), "-H", str(height), str(pdf), "-"],
                              capture_output=True, text=True, check=True).stdout.split("\f")[:N]
    with ThreadPoolExecutor() as pool:          # the head and the body, read at once
        heads, bodies = pool.map(read, [(0, HEAD), (HEAD, POINTS[1] - HEAD)])
    lines = []
    for head, body in zip(heads, bodies):
        head = re.sub(r"(§+)\s*", r"\1 ", " ".join(w for w in head.split("\n") if "§" in w))
        body = re.sub(r"\s+", " ", re.sub(r"\.{3,}(?: ?\.)*", " ... ", body)).strip()
        body = re.sub("\u2018\u2018|\u2019\u2019", '"', body)
        lines.append((head + "\t" + body).translate(PLAIN))
    for i, name in enumerate(SHELF):
        (OUT / name).write_text("\n".join(lines[i * TEXT:(i + 1) * TEXT]) + "\n", encoding="utf-8")


def stamp(*names) -> str:
    """A short hash of built files, to put in the address they are asked for at."""
    h = hashlib.sha256()
    for name in names:
        h.update((OUT / name).read_bytes())
    return h.hexdigest()[:10]


def engine():
    """What the browser runs the interpreter on, under Pyodide: the package, the rules the forms ask
    of, what was published that they rest on (the price indexes and the Tax Table), the project file
    that roots them, and the forms' own Python: each file's text by its path, as JSON, which any host
    serves."""
    files = [f for f in sorted((ROOT / "bracton").rglob("*"))
             if f.is_file() and "__pycache__" not in f.parts and f.suffix in (".py", ".txt")]
    files += sorted((ROOT / "rules" / "title26").glob("*.brac")) + [ROOT / "bracton.toml"]
    published = ROOT / "cases" / "title26"
    files += sorted((published / "price_indexes").glob("*.csv")) + [published / "tax_tables.brac"]
    files += sorted((published / "tax_tables").glob("*.csv"))
    texts = {str(f.relative_to(ROOT)): f.read_text(encoding="utf-8") for f in files}
    texts["form.py"] = (HERE / "form.py").read_text(encoding="utf-8")
    (OUT / "engine.json").write_text(json.dumps(texts, ensure_ascii=False), encoding="utf-8")
    (OUT / "engine.zip").unlink(missing_ok=True)


def main():
    if "--check" in sys.argv:
        # python3 build.py --check rules/title26/sec11.brac: each cite of those files against the
        # printed text, and nothing built
        wanted = [str((ROOT / f).resolve().relative_to(ROOT)) if (ROOT / f).exists() else
                  str((Path.cwd() / f).resolve().relative_to(ROOT)) for f in sys.argv[sys.argv.index("--check") + 1:]]
        missing = [f for f in wanted if f not in RULES]
        if missing:
            sys.exit(f"not in RULES in site/build.py: {', '.join(missing)}")
        for f in list(RULES):
            if f not in wanted:
                del RULES[f]
        files, passages = located(fetched("title.pdf", TITLE["pdf"]))
        cites = sum(len(b["links"]) for f in files for b in f["blocks"])
        print(f"{cites} cites, {len(passages)} passages, all found as printed")
        return
    OUT.mkdir(exist_ok=True)
    pdf = fetched("title.pdf", TITLE["pdf"])
    files, passages = located(pdf)
    images = "--images" in sys.argv
    if images or not all((OUT / f).exists() for f in SHELF):
        texts(pdf)
    data = {k: TITLE[k] for k in ("edition", "title", "name", "pages", "subtitles", "parts")}
    data.update(files=files, passages=passages, levels=levels(), chunk=CHUNK, points=list(POINTS), head=HEAD, forms=FORMS,
                stubs=sorted({s for f in files for s in f.pop("stubs", [])}),
                text={"per": TEXT, "files": len(SHELF), "v": stamp(*SHELF)})
    for name in ("plane.js", "find.js"):
        (OUT / name).write_text((HERE / name).read_text())
    (OUT / "engine.js").write_text((HERE / "engine.js").read_text())
    engine()
    # the form's presets: the list in the data, each scenario's answers fetched when it is chosen
    presets = json.loads((HERE / "presets.json").read_text())
    (OUT / "presets.json").write_text(json.dumps(presets, separators=(",", ":")))
    # A host may let a browser keep a file a while (GitHub Pages: ten minutes), so each is asked for
    # at an address that changes with what is in it: the page names the scripts and data so, and
    # the data names the interpreter's, which the worker passes on to what it fetches.
    data["engine"] = stamp("engine.js", "engine.json")
    data["presets"] = {"v": stamp("presets.json"), "list": [{k: p[k] for k in ("name", "status", "tax")} for p in presets]}
    (OUT / "data.js").write_text("window.CODE = " + json.dumps(data, ensure_ascii=False, separators=(",", ":")) + ";\n")
    page = (HERE / "page.html").read_text()
    for name in ("data.js", "plane.js", "find.js"):
        page = page.replace(f'<script src="{name}">', f'<script src="{name}?v={stamp(name)}">')
    (OUT / "index.html").write_text(
        '<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n'
        '<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">\n'
        "<style>body{margin:0}[hidden]{display:none!important}</style>\n" + page.replace("</style>\n", "</style>\n</head>\n<body>\n", 1)
        + "</body>\n</html>\n")
    (OUT / ".nojekyll").write_text("")
    if images or not (OUT / f"a{WIDTHS[0]}_0.webp").exists():
        pictures(pdf)
    if images or not (OUT / "c000.pdf").exists():
        chunks(pdf)
    sizes = {}
    for f in OUT.iterdir():
        kind = {".webp": "pictures", ".pdf": "PDF", ".txt": "text"}.get(f.suffix, "page")
        sizes[kind] = sizes.get(kind, 0) + f.stat().st_size
    print(f"{len(passages)} passages on {len({r[0] for p in passages for r in p['wash']})} pages;",
          ", ".join(f"{k} {v / 1e6:.1f} MB" for k, v in sorted(sizes.items())), f"in {len(list(OUT.iterdir()))} files")


if __name__ == "__main__":
    main()
