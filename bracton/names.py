"""Names in any script, and the warnings that keep them honest.

A name is a Unicode identifier: a letter or `_`, then letters, marks, digits or `_`. Case
means nothing. Names are compared after NFKC normalisation, as Python compares its own.

A name here is a party, a kind or a rule's variable, and a name that looks like another is a
way to deceive an audit. So the program warns of a name that mixes scripts and of two names
that look alike (Unicode Technical Standard #39), and refuses outright the characters that
make text display in an order other than the order it is read.
"""

from __future__ import annotations

import bisect
import unicodedata
from functools import cache
from pathlib import Path

from .where import Said

DATA = Path(__file__).resolve().parent / "unicode"

# Characters that reorder how text is displayed: refused anywhere in a file.
REORDERING = {chr(c) for c in (*range(0x202A, 0x202F), *range(0x2066, 0x206A))}


def starts_name(c: str) -> bool:
    return c == "_" or unicodedata.category(c)[0] == "L" or unicodedata.category(c) == "Nl"


def continues_name(c: str) -> bool:
    cat = unicodedata.category(c)
    return c == "_" or cat[0] in "LM" or cat in ("Nd", "Nl", "Pc")


def scan_name(text: str, i: int) -> int:
    """The end of the name that starts at i."""
    j = i + 1
    while j < len(text) and continues_name(text[j]):
        j += 1
    return j


def normal(name: str) -> str:
    return unicodedata.normalize("NFKC", name)


def describe(c: str) -> str:
    return f"U+{ord(c):04X} {unicodedata.name(c, 'unnamed')}"


# ---------------------------------------------------------------- scripts

@cache
def _scripts():
    starts, runs = [], []
    for line in (DATA / "scripts.txt").read_text().splitlines():
        if line.startswith("#"):
            continue
        lo, hi, script = line.split()
        starts.append(int(lo, 16))
        runs.append((int(lo, 16), int(hi, 16), script))
    return starts, runs


def script(c: str) -> str:
    starts, runs = _scripts()
    i = bisect.bisect_right(starts, ord(c)) - 1
    if i >= 0 and runs[i][0] <= ord(c) <= runs[i][1]:
        return runs[i][2]
    return "Unknown"


# Scripts written together (UTS #39, 5.1): Japanese, Korean and Chinese with Bopomofo.
AUGMENTED = {"Han": {"Han", "Japanese", "Korean", "Han_with_Bopomofo"},
             "Hiragana": {"Japanese"}, "Katakana": {"Japanese"},
             "Hangul": {"Korean"}, "Bopomofo": {"Han_with_Bopomofo"}}


def scripts_of(name: str) -> set:
    return {script(c) for c in name} - {"Common", "Inherited"}


def mixes_scripts(name: str) -> bool:
    """More than one script, beyond Latin with the scripts of Chinese, Japanese or Korean
    (UTS #39's "highly restrictive")."""
    found = scripts_of(name)
    if found - {"Latin"} <= AUGMENTED.keys():
        found -= {"Latin"}
    sets = [AUGMENTED.get(s, {s}) for s in found]
    return bool(sets) and not set.intersection(*sets)


# ---------------------------------------------------------------- looking alike

@cache
def _prototypes():
    table = {}
    for line in (DATA / "confusables.txt").read_text().splitlines():
        if line.startswith("#"):
            continue
        source, target = line.split()
        table[chr(int(source, 16))] = "".join(chr(int(x, 16)) for x in target.split("."))
    return table


def skeleton(name: str) -> str:
    table = _prototypes()
    text = unicodedata.normalize("NFD", name)
    return unicodedata.normalize("NFD", "".join(table.get(c, c) for c in text))


def deceptive(names: dict) -> list[str]:
    """Warnings for {name: where it is first written}."""
    out = []
    for name, where in names.items():
        if mixes_scripts(name):
            out.append(Said(where, f"{name} mixes scripts ({', '.join(sorted(scripts_of(name)))}), "
                                   "so it may not be what it looks like"))
    groups: dict[str, list] = {}
    for name in names:
        groups.setdefault(skeleton(name), []).append(name)
    for group in groups.values():
        if len(group) > 1 and not all(n.isascii() for n in group):
            first, *others = sorted(group, key=lambda n: (not n.isascii(), n))
            for other in others:
                odd = [describe(c) for c in other if c not in first]
                out.append(Said(names[other], f"{other} looks like {first} ({names[first]}) "
                                             f"but is another name: {', '.join(odd)}"))
    return out
