"""Copy tables out of IRS Publication 15-T (2026) into CSV.

    python3 -I tools/p15t.py brackets p15t.pdf > cases/p15t-2026.csv            # sections 2 and 3
    python3 -I tools/p15t.py manual   p15t.pdf > cases/p15t-2026-manual.csv     # section 4

Needs pdftotext. Every line with figures must parse, and the ranges of each table must join up
from $0, so a dropped or misread row stops it.
"""

import re
import subprocess
import sys

MONEY = re.compile(r"\$([\d,]+(?:\.\d+)?)")
NEW = ["joint:standard", "joint:checkbox", "head:standard", "head:checkbox",
       "single:standard", "single:checkbox"]
OLD = [str(n) for n in range(11)]


def page(pdf, n):
    return subprocess.run(["pdftotext", "-layout", "-f", str(n), "-l", str(n), pdf, "-"],
                          capture_output=True, text=True, check=True).stdout


def brackets(pdf):
    tables = {}
    for n in [*range(14, 28), *range(29, 57)]:
        text = page(pdf, n)
        form = "new" if n < 28 else "old"
        frequency = re.search(r"(\w+) Payroll Period", text).group(1).lower()
        marital = re.search(r"(MARRIED|SINGLE) Persons", text).group(1).lower() \
            if form == "old" else "-"
        width = 2 + len(NEW if form == "new" else OLD)
        for line in text.splitlines():
            found = [m.replace(",", "") for m in MONEY.findall(line)]
            if not found:
                continue
            if len(found) != width:
                sys.exit(f"page {n}: cannot read: {line}")
            tables.setdefault((form, frequency, marital), []).append(found)
    print("form,frequency,marital,at_least,less_than,amounts")
    for key, rows in tables.items():
        edge = "0"
        for row in rows:
            if float(row[0]) != float(edge):
                sys.exit(f"{key}: {row[0]} does not follow {edge}")
            edge = row[1]
            print(",".join((*key, row[0], row[1], " ".join(row[2:]))))


def manual(pdf):
    tables = {}
    for n in range(58, 63):
        text = page(pdf, n)
        frequency = re.search(r"(\w+) Payroll Period", text).group(1).lower()
        status = None
        for line in text.splitlines():
            for name, code in (("Married Filing Jointly", "joint"), ("Head of Household", "head"),
                               ("Single or Married Filing Separately", "single")):
                if line.count(name) == 2:
                    status = code
            found = re.findall(r"\$[\d,]+(?:\.\d+)?|\d+%", line)
            if not found:
                continue
            if len(found) not in (8, 10) or status is None:
                sys.exit(f"page {n}: cannot read: {line}")
            half = len(found) // 2
            for schedule, f in (("standard", found[:half]), ("checkbox", found[half:])):
                f = [x.strip("$%").replace(",", "") for x in f]
                at_least, less_than = (f[0], f[1]) if half == 5 else (f[0], "")
                base, rate, over = f[-3:]
                if over != at_least:
                    sys.exit(f"page {n}: columns A and E differ: {line}")
                tables.setdefault((frequency, schedule, status), []).append(
                    (at_least, less_than, base, rate))
    print("frequency,schedule,status,at_least,less_than,base,rate")
    for key, rows in tables.items():
        edge = "0"
        for row in rows:
            if edge == "" or float(row[0]) != float(edge):
                sys.exit(f"{key}: {row[0]} does not follow {edge}")
            edge = row[1]
            print(",".join((*key, *row)))
        if edge != "":
            sys.exit(f"{key}: no top row")


{"brackets": brackets, "manual": manual}[sys.argv[1]](sys.argv[2])
