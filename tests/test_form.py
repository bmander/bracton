"""The interview on the site: answered as a person would, it ends with the tax and its proof.

site/form.py runs in the browser under Pyodide; here it runs on the same rules, natively."""

import importlib.util
import json
import unittest

from tests.test_bracton import ROOT

spec = importlib.util.spec_from_file_location("form", ROOT / "site" / "form.py")
form = importlib.util.module_from_spec(spec)
spec.loader.exec_module(form)


def interview(year, answers, rounds=30, first=()):
    """Ask until nothing is left: `answers` gives (args, value) for a question by its key, or
    (None, None) to say yes; any other question is answered no, and "are there more?" no more.
    `first`: answers given before any question is asked."""
    told = {"year": year, "facts": list(first), "denied": []}
    for _ in range(rounds):
        r = json.loads(form.ask(json.dumps(told)))
        if not r["questions"]:
            return r, told
        for q in r["questions"]:
            if answers.get(q["key"]) and not q["more"]:
                args, value = answers[q["key"]]
                told["facts"].append({"pred": q["pred"], "args": args or [a["value"] for a in q["args"]], "value": value})
            else:
                told["denied"].append({"pred": q["pred"], "pattern": [a["value"] for a in q["args"]]})
    raise AssertionError("the interview did not end")


YES = (None, None)
# a single filer whose taxable income comes to $50,000: $62,000 of wages, less the standard deduction
SINGLE = {"individual(you)": YES, "income_item(you, 2018, compensation, ?)": (["you", "2018", "compensation", "wages"], "62,000"), "deduction_199A(you, 2018)": (None, "0")}


class Interview(unittest.TestCase):
    def test_the_first_questions(self):
        r = json.loads(form.ask(json.dumps({"year": 2018, "facts": [], "denied": []})))
        keys = [q["key"] for q in r["questions"]]
        self.assertEqual(keys[:5], ["individual(you)", "corporation(you)", "estate(you)", "trust_arrangement(you)",
                                    "income_item(you, 2018, compensation, ?)"])
        self.assertEqual(keys[-1], "parent_alive_at_close(you, 2018)")
        self.assertNotIn("taxable_income(you, 2018)", keys)        # section 63 works it out
        self.assertNotIn("adjusted_gross_income(you, 2018)", keys)  # and section 62
        self.assertNotIn("gross_income(you, 2018)", keys)           # and section 61
        income = r["questions"][4]
        self.assertEqual((income["value"]["name"], income["value"]["kind"]), ("Amount", "unit"))
        # where it is declared, and the rule that asks for it, each a place in a file
        lines = (ROOT / income["declared"]["path"]).read_text().splitlines()
        self.assertTrue(lines[income["declared"]["line"] - 1].startswith("fact income_item("))
        asker = income["needed_by"]
        self.assertTrue((ROOT / asker["path"]).read_text().splitlines()[asker["line"] - 1]
                        .startswith(f"rule {asker['label'].split('/', 1)[1]} "))

    def test_the_age_is_asked_as_a_day_of_birth(self):
        told = {"year": 2018, "facts": [{"pred": "individual", "args": ["you"], "value": None},
                                        {"pred": "income_item", "args": ["you", "2018", "compensation", "wages"], "value": "62,000"},
                                        {"pred": "parent_alive_at_close", "args": ["you", "2018"], "value": None}],
                "denied": []}
        r = json.loads(form.ask(json.dumps(told)))
        self.assertIn("born(you)", [q["key"] for q in r["questions"]])
        # one of 40, whose parent is living, is no child under section 1(g)
        r, _ = interview(2018, {**SINGLE, "parent_alive_at_close(you, 2018)": YES, "born(you)": (None, "1978-04-02")})
        self.assertEqual((r["decided"], r["amount"]), (True, "$6,939.50"))

    def test_a_single_filer(self):
        r, told = interview(2018, SINGLE)
        self.assertEqual((r["decided"], r["amount"]), (True, "$6,939.50"))
        # $62,000 less the standard deduction of $12,000, worked out by section 63
        self.assertIn("sec63/63(b)", [s.get("label") for s in r["proof"]])
        self.assertTrue(any(a.startswith("deduction_199A(you, 2018)") for a in r["assumed"]), r["assumed"])
        # the $62,000 is wages, which section 61 makes gross income
        self.assertIn("sec61/61(a)(1)", [s.get("label") for s in r["proof"]])
        self.assertIn("no_net_capital_gain", " ".join(s["text"] for s in r["proof"]).replace("-", "_"))

    def test_a_deduction_in_arriving_at_adjusted_gross_income(self):
        # section 62 asks for the deductions it lists; $5,500 to an IRA comes off the $62,000
        r, told = interview(2018, {**SINGLE, "deduction_219(you, 2018)": (None, "5,500")})
        self.assertEqual((r["decided"], r["amount"]), (True, "$5,729.50"))
        self.assertIn("sec62/62(a)(7)", [s.get("label") for s in r["proof"]])
        asked = {d["pred"] for d in told["denied"]}
        self.assertTrue({"trade_or_business_deductions", "deduction_223", "claim_under"} <= asked, asked)

    def test_a_head_of_household_named_as_the_rules_ask(self):
        r, _ = interview(2018, {
            "individual(you)": YES, "income_item(you, 2018, compensation, ?)": (["you", "2018", "compensation", "wages"], "78,000"),     # less $18,000
            "deduction_199A(you, 2018)": (None, "0"),
            "own_home(you, ?, 2018)": (["you", "Our home", "2018"], None),
            "household_cost(you, ?, 2018)": (["you", "our_home", "2018"], "24,000"),     # asked in the same round
            "cost_furnished(you, our_home, 2018)": (None, "15,000"),
            "abode_over_half(you, our_home, ?, 2018)": (["you", "our_home", "sol", "2018"], None),
            "relationship_152(you, sol)": (None, "son_or_daughter"), "born(sol)": (None, "2010-06-15")})
        self.assertEqual(r["amount"], "$7,748.00")
        step = next(s for s in r["proof"] if s.get("label") == "sec2/2(b)(1)")
        self.assertTrue((ROOT / step["path"]).read_text().splitlines()[step["line"] - 1].startswith("rule 2(b)(1) "))

    def test_what_is_not_settled_says_so(self):
        r, _ = interview(2026, {"individual(you)": YES, "income_item(you, 2026, compensation, ?)": (["you", "2026", "compensation", "wages"], "50,000"),
                                "deduction_199A(you, 2026)": (None, "0")})
        self.assertFalse(r["decided"])
        self.assertIn("Pub. L. 119-21", r["issues"][0])

    def test_what_was_published_settles_a_later_year(self):
        # the price indexes adjust the standard deduction to $14,600, and the Tax Table gives the tax
        # on $35,400; neither is in the ledger the page shows
        r, _ = interview(2024, {"individual(you)": YES, "income_item(you, 2024, compensation, ?)": (["you", "2024", "compensation", "wages"], "50,000"),
                                "deduction_199A(you, 2024)": (None, "0")})
        self.assertEqual(r["amount"], "$4,019.00")
        self.assertNotIn("consumer_price_index", r["ledger"])
        self.assertTrue(any(s.get("label", "").startswith("sec3/") for s in r["proof"]))

    def test_the_presets_are_direct_files_scenarios(self):
        presets = json.loads((ROOT / "site" / "presets.json").read_text())
        p = next(p for p in presets if p["name"] == "ticket-4893")
        r = json.loads(form.ask(json.dumps({"year": 2024, "facts": p["facts"], "denied": p["denied"]})))
        self.assertEqual((r["questions"], r["amount"], p["tax"]), ([], "$813.00", "$813"))

    def test_two_employers(self):
        # wages from two employers are asked for one after the other, and are taxed as the one $62,000 was
        told = {"year": 2018, "facts": [{"pred": "individual", "args": ["you"], "value": None},
                                        {"pred": "income_item", "args": ["you", "2018", "compensation", "Acme Corp."], "value": "30,000"}],
                "denied": []}
        r = json.loads(form.ask(json.dumps(told)))
        more = next(q for q in r["questions"] if q["key"] == "income_item(you, 2018, compensation, ?)")
        self.assertTrue(more["more"])
        self.assertEqual(more["given"], [{"args": ["acme_corp"], "value": "$30,000.00"}])
        self.assertEqual(r["names"], ["acme_corp"])
        r, _ = interview(2018, {**SINGLE, "income_item(you, 2018, compensation, ?)": None}, first=[
            {"pred": "income_item", "args": ["you", "2018", "compensation", "acme"], "value": "30,000"},
            {"pred": "income_item", "args": ["you", "2018", "compensation", "bolt"], "value": "32,000"}])
        self.assertEqual((r["decided"], r["amount"]), (True, "$6,939.50"))
        # the same payer twice is refused, not added up
        told["facts"].append({"pred": "income_item", "args": ["you", "2018", "compensation", "acme corp"], "value": "1"})
        self.assertIn("answered twice", json.loads(form.ask(json.dumps(told)))["problem"])

    def test_the_question_in_words(self):
        r = json.loads(form.ask(json.dumps({"year": 2018, "facts": [], "denied": []})))
        income = next(q for q in r["questions"] if q["key"] == "income_item(you, 2018, compensation, ?)")
        self.assertTrue(income["text"].startswith("In 2018, did you receive compensation for services (wages"), income["text"])
        self.assertNotIn(":interest", income["text"])                  # only the kind asked about
        self.assertIn(":interest", income["gloss"])                    # the rules' own words, beside it
        source = income["args"][3]
        self.assertEqual((source["name"], source["kind"]), ("Source", "name"))
        self.assertTrue(source["describe"].startswith("who paid it"), source["describe"])
        self.assertNotIn("choices", income["args"][2])                  # the kind is known: nothing to choose
        self.assertIsNone(income["none"])                               # none is no income of the kind, and says so

    def test_what_none_means(self):
        # the taxable year is worked out by section 441, from two questions: each offers first the
        # answer nearly everyone gives, the calendar year and a full year, and saying it is answering none
        told = {"year": 2018, "facts": [{"pred": "individual", "args": ["you"], "value": None},
                                        {"pred": "parent_alive_at_close", "args": ["you", "2018"], "value": None},
                                        {"pred": "born", "args": ["you"], "value": "2002-04-02"}],
                "denied": []}
        asked = {}
        for _ in range(12):
            r = json.loads(form.ask(json.dumps(told)))
            if not r["questions"]:
                break
            asked.update((q["pred"], q) for q in r["questions"])
            told["denied"] += [{"pred": q["pred"], "pattern": [a["value"] for a in q["args"]]} for q in r["questions"]]
        fiscal, short = asked["fiscal_year"], asked["short_return"]
        self.assertEqual((fiscal["text"].split("?")[0], fiscal["none"]),
                         ("Are your books kept on a fiscal year: 12 months ending on the last day of a month other than December",
                          "No: the calendar year"))
        self.assertEqual([c["label"] for c in fiscal["value"]["choices"]][::10], ["January", "November"])   # not December
        self.assertEqual(short["none"], "No: a full year")
        # what a short year turns on is asked only of one who says the year is short
        self.assertFalse({"died", "ceased_to_exist", "period_changed_to", "year_ends"} & set(asked))
        self.assertEqual(r["questions"], [])

    def test_names_as_typed(self):
        self.assertEqual(form.to_name("Acme Corp."), "acme_corp")
        self.assertEqual(form.to_name("  Bank of  America "), "bank_of_america")
        self.assertEqual(form.to_name("AT&T"), "at_t")
        for bad, saying in (("7-Eleven", "starts with a letter"), ("!!", "starts with a letter"), ("Due", "a word the rules use")):
            with self.assertRaisesRegex(ValueError, saying):
                form.to_name(bad)

    def test_what_cannot_be_read(self):
        bad = {"year": 2018, "facts": [{"pred": "income_item", "args": ["you", "2018", "compensation", "wages"], "value": "lots"}], "denied": []}
        self.assertIn("not an amount", json.loads(form.ask(json.dumps(bad)))["problem"])
