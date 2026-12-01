"""Copy the withholding tables out of Oregon's 150-206-430 (2026) into a CSV.

    python3 -I tools/oregon.py tables.pdf > cases/oregon-2026.csv

Needs pdftotext. Every row must parse and each table's ranges must join up from 0.
"""

import re
import subprocess
import sys

PAGES = {6: "monthly", 7: "semimonthly", 8: "biweekly", 9: "weekly", 10: "daily"}

print("frequency,at_least,less_than,amounts")
for n, frequency in PAGES.items():
    text = subprocess.run(["pdftotext", "-layout", "-f", str(n), "-l", str(n), sys.argv[1], "-"],
                          capture_output=True, text=True, check=True).stdout
    edge = 0
    for line in text.splitlines():
        if not re.match(r"\s*[\d,]+\s+–", line):
            continue
        found = [int(x.replace(",", "")) for x in re.findall(r"[\d,]+", line)]
        if len(found) != 20:
            sys.exit(f"page {n}: cannot read: {line}")
        if found[0] != edge and (n, found[0]) != (8, 2075):      # printed so: 2050-2100, then 2075
            sys.exit(f"page {n}: {found[0]} does not follow {edge}")
        edge = found[1]
        print(f"{frequency},{found[0]},{found[1]},{' '.join(map(str, found[2:]))}")
