"""Names: variables and :symbols, in any script, and the names that may deceive."""

import unittest

from bracton.values import Symbol
from tests.test_bracton import Files

RENT = """
fact 家賃(貸主, 借主, 月) = 金額
    attested by 貸主 or 借主
rule 1 "月の家賃は翌月5日までに支払う"
    owes(借主, 貸主, :家賃, 月) = 金額  due next_month(月, 5)
    when
        家賃(貸主, 借主, 月) = 金額
"""


class Names(Files):
    def owed(self, rules, events):
        m = self.model(rules, events)
        return {tuple(map(str, k)): str(c.winner.value) for k, c in m.obligations()}, m

    def test_japanese(self):
        owed, _ = self.owed(RENT, "event 家賃(山田, 佐藤, 2026-04-01) = $800 on 2026-04-01 "
                                  "attested by 山田\n")
        self.assertEqual(owed, {("佐藤", "山田", "家賃", "2026-04-01"): "$800.00"})

    def test_names_with_combining_marks(self):
        # Devanagari vowel signs are marks, not letters: they must not split a name.
        rules = ("fact किराया(मालिक, किरायेदार) = राशि\n    attested by मालिक\n"
                 "rule 1\n    owes(किरायेदार, मालिक, :किराया, 2026-01-01) = राशि  due 2026-01-05\n"
                 "    when\n        किराया(मालिक, किरायेदार) = राशि\n")
        owed, _ = self.owed(rules, "event किराया(राम, श्याम) = $5 on 2026-01-01 attested by राम\n")
        self.assertEqual(owed, {("श्याम", "राम", "किराया", "2026-01-01"): "$5.00"})

    def test_case_means_nothing(self):
        # Lower-case variables, a capitalised symbol.
        rules = ("fact rent(landlord, tenant) = amount\n    attested by landlord\n"
                 "rule 1\n    owes(tenant, landlord, :Rent, 2026-01-01) = amount  due 2026-01-05\n"
                 "    when\n        rent(landlord, tenant) = amount\n")
        owed, _ = self.owed(rules, "event rent(Ana, bo) = $5 on 2026-01-01 attested by Ana\n")
        self.assertEqual(owed, {("bo", "Ana", "Rent", "2026-01-01"): "$5.00"})

    def test_one_name_however_typed(self):
        composed, decomposed = "café", "café"
        rules = (f"fact sold(Shop, Item) = Price\n    attested by Shop\n"
                 f"rule 1\n    owes(:{composed}, Shop, :sale, 2026-01-01) = Price  due 2026-01-05\n"
                 f"    when\n        sold(Shop, Item) = Price\n        Item = :{composed}\n")
        owed, m = self.owed(rules, f"event sold(s, {decomposed}) = $3 on 2026-01-01 attested by s\n")
        self.assertEqual(owed, {(composed, "s", "sale", "2026-01-01"): "$3.00"})
        self.assertEqual(m.warnings, [])

    def test_a_symbol_in_a_ledger_may_have_its_colon(self):
        owed, _ = self.owed(RENT, "event 家賃(:山田, 佐藤, 2026-04-01) = $800 on 2026-04-01 "
                                  "attested by :山田\n")
        self.assertEqual(len(owed), 1)

    def test_a_bare_name_in_a_rule_is_a_variable(self):
        m = self.model("fact f(X) = V\n    attested by X\n"
                       "rule 1\n    p(X, kind) = V\n    when\n        f(X) = V\n        g(kind)\n"
                       "rule 2\n    g(:wages)\n",
                       "event f(a) = 1 on 2026-01-01 attested by a\n")
        self.assertEqual(set(m.cells("p")), {(Symbol("a"), Symbol("wages"))})


class Refused(Files):
    def test_a_word_of_the_language(self):
        self.refuses("fact f(X) = V\n    attested by X\nrule 1\n    p(X, for) = V\n    when\n        f(X) = V\n",
                     "for is a word of the language; for the symbol, write :for")

    def test_the_symbol_of_a_word_of_the_language(self):
        m = self.model("fact f(X) = V\n    attested by X\nrule 1\n    p(X, :for) = V\n    when\n        f(X) = V\n",
                       "event f(a) = 1 on 2026-01-01 attested by a\n")
        self.assertEqual(set(m.cells("p")), {(Symbol("a"), Symbol("for"))})

    def test_a_variable_written_once(self):
        self.refuses("fact f(X) = V\n    attested by X\nrule 1\n    p(X) = 1\n    when\n        f(X) = V\n",
                     "in law/1, V is written only once")
        # a forgotten colon is caught the same way
        self.refuses("fact f(X, K) = V\n    attested by X\nrule 1\n    p(X) = V\n    when\n        f(X, wages) = V\n",
                     "wages is written only once")
        self.model("fact f(X) = V\n    attested by X\nrule 1\n    p(X) = 1\n    when\n        f(X) = _v\n")

    def test_reordering_characters(self):
        self.refuses('fact f(X) = V "a gloss ‮ reversed"\n    attested by X\n', "U\\+202E")

    def test_invisible_characters_outside_quotes(self):
        self.refuses("fact f(X‏) = V\n    attested by X\n", "U\\+200F RIGHT-TO-LEFT MARK")
        self.model('fact f(X) = V "שכר ‏$5"\n    attested by X\n')


class Deceptive(Files):
    RULES = "fact paid(From, To) = Amount\n    attested by From\n"

    def warnings(self, events):
        return self.model(self.RULES, events).warnings

    def test_a_cyrillic_letter_in_a_latin_name(self):
        warnings = self.warnings("event paid(acme, ana) = $1 on 2026-01-01 attested by acme\n"
                                 "event paid(аcme, ana) = $1 on 2026-01-01 attested by аcme\n")
        self.assertEqual(len(warnings), 2, warnings)
        self.assertIn("mixes scripts (Cyrillic, Latin)", warnings[0])
        self.assertIn("looks like acme", warnings[1])
        self.assertIn("CYRILLIC SMALL LETTER A", warnings[1])

    def test_a_whole_name_in_another_script(self):
        # Every letter Cyrillic: one script, but the same look as a Latin name in the program.
        warnings = self.warnings("event paid(pop, ana) = $1 on 2026-01-01 attested by pop\n"
                                 "event paid(рор, ana) = $1 on 2026-01-01 "
                                 "attested by рор\n")
        self.assertEqual(len(warnings), 1, warnings)
        self.assertIn("looks like pop", warnings[0])

    def test_scripts_written_together(self):
        # Japanese mixes Han, Hiragana and Katakana, and often Latin.
        self.assertEqual(self.warnings("event paid(東京ガス, お客さまA) = $1 on 2026-01-01 "
                                       "attested by 東京ガス\n"), [])

    def test_names_unlike_each_other(self):
        self.assertEqual(self.warnings("event paid(ana, 安娜) = $1 on 2026-01-01 attested by ana\n"), [])


if __name__ == "__main__":
    unittest.main()
