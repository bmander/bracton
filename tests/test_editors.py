"""The editor grammar knows every word the language does."""

import json
import re
import unittest
from pathlib import Path

from bracton import lang
from bracton.types import KINDS
from bracton.values import FUNCTIONS

GRAMMAR = Path(__file__).resolve().parent.parent / "editors" / "vscode" / "syntaxes" / "bracton.tmLanguage.json"


def patterns(node):
    if isinstance(node, dict):
        for key, value in node.items():
            if key in ("match", "begin", "end") and isinstance(value, str):
                yield value
            else:
                yield from patterns(value)
    elif isinstance(node, list):
        for item in node:
            yield from patterns(item)


class Grammar(unittest.TestCase):
    def test_every_word_is_in_the_grammar(self):
        known = set()
        for p in patterns(json.loads(GRAMMAR.read_text())):
            known |= set(re.findall(r"[a-z_]+", p))
        for what, words in (("reserved word", lang.RESERVED), ("aggregate", lang.AGGREGATES),
                            ("function", FUNCTIONS), ("type", KINDS)):
            missing = sorted(set(words) - known)
            self.assertEqual(missing, [], f"the grammar does not know the {what}(s) {', '.join(missing)}")


if __name__ == "__main__":
    unittest.main()
