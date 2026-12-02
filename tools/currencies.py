"""Write rules/currencies.brac from the ISO 4217 list.

    python3 tools/currencies.py list-one.xml

list-one.xml is "Current currency & funds code list", published by SIX Financial Information,
the maintenance agency for ISO 4217:
https://www.six-group.com/dam/download/financial-information/data-center/iso-currrency/lists/list-one.xml
"""

import sys
import xml.etree.ElementTree as ET
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "rules" / "currencies.brac"

# Signs that name one currency only. $ is the US dollar's, built in; ¥ is both yen and yuan, and
# many signs are shared, so most currencies are written with their code: 1,470.00 CHF.
SIGNS = {"EUR": "€", "GBP": "£", "INR": "₹"}


def main(path):
    root = ET.parse(path).getroot()
    published = root.get("Pblshd")
    seen = {}
    for entry in root.iter("CcyNtry"):
        code = entry.findtext("Ccy")
        if not code or code in seen:
            continue
        minor = entry.findtext("CcyMnrUnts")
        seen[code] = (entry.findtext("CcyNm"), int(minor) if minor and minor.isdigit() else None)
    lines = [f'public currencies "ISO 4217 currency and funds codes, list one, published {published}"',
             "",
             "# Written by tools/currencies.py from the list SIX publishes as maintenance agency.",
             "# minor is the number of decimal places of the least part. Units with none, such as",
             "# gold, have no least part, and minor() refuses them. USD is built in, written $.",
             ""]
    for code in sorted(seen):
        name, minor = seen[code]
        if code == "USD":
            continue
        line = f'unit {code} "{name}"'
        if minor is not None:
            line += f" minor {minor}"
        if code in SIGNS:
            line += f" written {SIGNS[code]}"
        lines.append(line)
    OUT.write_text("\n".join(lines) + "\n")
    print(len(seen), "codes")


if __name__ == "__main__":
    main(sys.argv[1])
