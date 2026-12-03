"""The interview on the site: answered as a person would, it ends with the tax and its proof.

site/form.py runs in the browser under Pyodide; here it runs on the same rules, natively."""

import importlib.util
import json
import unittest

from tests.test_bracton import ROOT

spec = importlib.util.spec_from_file_location("form", ROOT / "site" / "form.py")
form = importlib.util.module_from_spec(spec)
spec.loader.exec_module(form)


def interview(year, answers, rounds=30):
    """Ask until nothing is left: `answers` gives (args, value) for a question by its key, or
    (None, None) to say yes; any other question is answered no."""
    told = {"year": year, "facts": [], "denied": []}
    for _ in range(rounds):
        r = json.loads(form.ask(json.dumps(told)))
        if not r["questions"]:
            return r, told
        for q in r["questions"]:
            if q["key"] in answers:
                args, value = answers[q["key"]]
                told["facts"].append({"pred": q["pred"], "args": args or [a["value"] for a in q["args"]], "value": value})
            else:
                told["denied"].append({"pred": q["pred"], "pattern": [a["value"] for a in q["args"]]})
    raise AssertionError("the interview did not end")


YES = (None, None)


class Interview(unittest.TestCase):
    def test_the_first_questions(self):
        r = json.loads(form.ask(json.dumps({"year": 2018, "facts": [], "denied": []})))
        self.assertEqual([q["key"] for q in r["questions"]],
                         ["individual(you)", "taxable_income(you, 2018)", "parent_alive_at_close(you, 2018)"])
        income = r["questions"][1]
        self.assertEqual((income["value"]["name"], income["value"]["kind"]), ("Amount", "unit"))
        # where it is declared, and the rule that asks for it, each a place in a file
        lines = (ROOT / income["declared"]["path"]).read_text().splitlines()
        self.assertTrue(lines[income["declared"]["line"] - 1].startswith("stub taxable_income("))
        asker = income["needed_by"]
        self.assertTrue((ROOT / asker["path"]).read_text().splitlines()[asker["line"] - 1]
                        .startswith(f"rule {asker['label'].split('/', 1)[1]} "))

    def test_the_age_is_asked_as_a_day_of_birth(self):
        told = {"year": 2018, "facts": [{"pred": "individual", "args": ["you"], "value": None},
                                        {"pred": "taxable_income", "args": ["you", "2018"], "value": "50,000"},
                                        {"pred": "parent_alive_at_close", "args": ["you", "2018"], "value": None}],
                "denied": []}
        r = json.loads(form.ask(json.dumps(told)))
        self.assertIn("born(you)", [q["key"] for q in r["questions"]])
        # one of 40, whose parent is living, is no child under section 1(g)
        r, _ = interview(2018, {"individual(you)": YES, "taxable_income(you, 2018)": (None, "50,000"),
                                "parent_alive_at_close(you, 2018)": YES, "born(you)": (None, "1978-04-02")})
        self.assertEqual((r["decided"], r["amount"]), (True, "$6,939.50"))

    def test_a_single_filer(self):
        r, told = interview(2018, {"individual(you)": YES, "taxable_income(you, 2018)": (None, "50,000")})
        self.assertEqual((r["decided"], r["amount"]), (True, "$6,939.50"))
        self.assertIn("no_net_capital_gain", " ".join(s["text"] for s in r["proof"]).replace("-", "_"))

    def test_a_head_of_household_named_as_the_rules_ask(self):
        r, _ = interview(2018, {
            "individual(you)": YES, "taxable_income(you, 2018)": (None, "60,000"),
            "own_home(you, ?, 2018)": (["you", "Our home", "2018"], None),
            "household_cost(you, ?, 2018)": (["you", "our_home", "2018"], "24,000"),     # asked in the same round
            "cost_furnished(you, our_home, 2018)": (None, "15,000"),
            "abode_over_half(you, our_home, ?, 2018)": (["you", "our_home", "sol", "2018"], None),
            "qualifying_child(you, sol, 2018)": YES})
        self.assertEqual(r["amount"], "$7,748.00")
        step = next(s for s in r["proof"] if s.get("label") == "sec2/2(b)(1)")
        self.assertTrue((ROOT / step["path"]).read_text().splitlines()[step["line"] - 1].startswith("rule 2(b)(1) "))

    def test_what_is_not_settled_says_so(self):
        r, _ = interview(2024, {"individual(you)": YES, "taxable_income(you, 2024)": (None, "50,000")})
        self.assertFalse(r["decided"])
        self.assertIn("price indexes", r["issues"][0])

    def test_what_cannot_be_read(self):
        bad = {"year": 2018, "facts": [{"pred": "taxable_income", "args": ["you", "2018"], "value": "lots"}], "denied": []}
        self.assertIn("not an amount", json.loads(form.ask(json.dumps(bad)))["problem"])
