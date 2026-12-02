"""Derive the two small Unicode tables the language uses to warn about names that deceive.

    python3 tools/unicode_data.py Scripts.txt confusables.txt

Scripts.txt is from https://www.unicode.org/Public/<version>/ucd/ and confusables.txt from
https://www.unicode.org/Public/security/<version>/. The output goes to bracton/unicode/: runs of
code points with their script, and each confusable character with its prototype (UTS #39).
"""

import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "bracton" / "unicode"
NOTICE = ("# Derived from Unicode data files. Copyright Unicode, Inc. Used under the Unicode License\n"
          "# v3: https://www.unicode.org/license.txt\n")


def scripts(path):
    runs = []
    version = path.read_text().splitlines()[0].lstrip("# ")
    for line in path.read_text().splitlines():
        line = line.split("#")[0].strip()
        if not line:
            continue
        cps, script = (x.strip() for x in line.split(";"))
        lo, _, hi = cps.partition("..")
        runs.append((int(lo, 16), int(hi or lo, 16), script))
    runs.sort()
    merged = []
    for lo, hi, s in runs:
        if merged and merged[-1][2] == s and merged[-1][1] + 1 == lo:
            merged[-1] = (merged[-1][0], hi, s)
        else:
            merged.append((lo, hi, s))
    with open(OUT / "scripts.txt", "w") as f:
        f.write(NOTICE + f"# From {version}. First, last, script.\n")
        for lo, hi, s in merged:
            f.write(f"{lo:X} {hi:X} {s}\n")
    return len(merged)


def confusables(path):
    text = path.read_text(encoding="utf-8-sig")
    found = re.search(r"# Date: (.*)", text)
    date = found.group(1) if found else "an unknown date"
    n = 0
    with open(OUT / "confusables.txt", "w") as f:
        f.write(NOTICE + f"# From confusables.txt of {date}. Character, then its prototype.\n")
        for line in text.splitlines():
            line = line.split("#")[0].strip()
            if not line:
                continue
            source, target, _ = (x.strip() for x in line.split(";"))
            f.write(f"{source} {target.replace(' ', '.')}\n")
            n += 1
    return n


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    print(scripts(Path(sys.argv[1])), "runs of scripts")
    print(confusables(Path(sys.argv[2])), "confusables")
