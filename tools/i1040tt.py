"""Copy the Tax Table and the Earned Income Credit Table out of the Instructions for Form 1040 Tax
Tables into CSV, for section 3 and section 32(f).

    python3 -I tools/i1040tt.py tax i1040tt--2024.pdf 2024 > cases/title26/tax_tables/2024.csv
    python3 -I tools/i1040tt.py eic i1040tt--2024.pdf 2024 > cases/title26/eic_tables/2024.csv

Needs pdftotext. Each table's lines must join up from its first to its last, every column of every
line must be read, and every mark in the EIC table must have its note on the page, so a dropped or
misread line stops it.
"""

import re
import subprocess
import sys

NUMBER = r"\d{1,3}(?:,\d{3})*"
CELL = re.compile(rf"(?<![\d,*$\-]){NUMBER}(?![\d,])|\*+")     # not an amount in the prose


def text(pdf):
    return subprocess.run(["pdftotext", "-layout", pdf, "-"], capture_output=True, text=True, check=True).stdout


def number(s):
    return int(s.replace(",", ""))


def rows(lines, width, bands):
    """Each run of a pair of amounts a band apart (one of `bands`) and `width` cells after them."""
    for line in lines:
        cells = CELL.findall(line)
        i = 0
        while i + 2 + width <= len(cells):
            a, b = cells[i], cells[i + 1]
            if "*" not in a + b and number(b) - number(a) in bands:
                yield number(a), number(b), cells[i + 2:i + 2 + width]
                i += 2 + width
            else:
                i += 1


def joined(found, first, last):
    """The lines in order, checked to run without a gap or a double from `first` to `last`."""
    x, out = first, []
    while x < last:
        if x not in found:
            sys.exit(f"no line starts at {x}")
        out.append((x, *found[x]))
        x = found[x][0]
    if len(out) != len(found):
        sys.exit(f"{len(found) - len(out)} lines off the run from {first} to {last}")
    return out


def tax(pdf, year):
    """Section 3's lines: single is table c, married filing jointly (and a surviving spouse) a,
    married filing separately d, the head of a household b."""
    whole = text(pdf)
    lines = whole[:whole.index(f"{year} Tax Computation Worksheet")].split("\n")
    found = {0: (5, ["0"] * 4), 5: (15, ["1"] * 4), 15: (25, ["2"] * 4)}   # set out apart on its first page
    for a, b, cells in rows(lines, 4, (5, 10, 25, 50)):
        if a >= 25:
            if a in found and found[a] != (b, cells):
                sys.exit(f"two readings of the line at {a}")
            found[a] = (b, cells)
    table = joined(found, 0, 100000)
    print("Year,Table,Least,Under,Amount")
    for i, tab in enumerate("cadb"):
        for a, b, cells in table:
            print(f"{year},{tab},{a},{b},{number(cells[i])}")


NOTE = re.compile(r"(\*+)\s+If the amount you are looking up from the worksheet is at least \$([\d,]+) but less "
                  r"than \$([\d,]+), and you have (no|one|two|three) qualifying child\w*.*?your credit is \$([\d,]+)\.",
                  re.S)
CHILDREN = {"no": 0, "one": 1, "two": 2, "three": 3}


def eic(pdf, year):
    """Section 32(f)'s lines: a column for each number of qualifying children, 0 to 3, on a return
    other than a joint one (`other`) and on a joint one (`joint`)."""
    whole = text(pdf)
    pages = whole[whole.index(f"{year} Earned Income Credit (EIC) Table"):].split("\f")
    found = {}
    for page in pages:
        notes = {}
        for mark, least, under, children, credit in NOTE.findall(" ".join(page.split())):
            notes.setdefault(mark, []).append((number(least), number(under), CHILDREN[children], number(credit)))
        for a, b, cells in rows(page.split("\n"), 8, (49, 50)):
            line = []
            for i, cell in enumerate(cells):
                children = i % 4
                if "*" in cell:
                    note = [n for n in notes.get(cell, []) if n[0] == a and n[2] == children]
                    if len(note) != 1:
                        sys.exit(f"no note for the mark {cell} at {a}, {children} children")
                    line.append(("split", note[0][1], note[0][3]))
                else:
                    line.append(number(cell))
            if a in found and found[a] != (b, line):
                sys.exit(f"two readings of the line at {a}")
            found[a] = (b, line)
    last = max(b for b, _ in found.values())
    table = joined(found, 1, last)
    print("Year,Return,Children,Least,Under,Amount")
    for i, column in enumerate(["other"] * 4 + ["joint"] * 4):
        for a, b, cells in table:
            cell = cells[i]
            if isinstance(cell, tuple):         # the credit to the amount the note gives, and none from it
                _, at, credit = cell
                print(f"{year},{column},{i % 4},{a},{at},{credit}")
                print(f"{year},{column},{i % 4},{at},{b},0")
            else:
                print(f"{year},{column},{i % 4},{a},{b},{cell}")


if __name__ == "__main__":
    {"tax": tax, "eic": eic}[sys.argv[1]](sys.argv[2], int(sys.argv[3]))
