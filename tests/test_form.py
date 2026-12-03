"""The tax form beside section 1 on the site: what it says, as a ledger, and what section 1 makes of it.

site/form.py runs in the browser under Pyodide; here it runs on the same rules, natively."""

import importlib.util
import json
import unittest

from tests.test_bracton import ROOT

spec = importlib.util.spec_from_file_location("form", ROOT / "site" / "form.py")
form = importlib.util.module_from_spec(spec)
spec.loader.exec_module(form)


def ask(**fields):
    return json.loads(form.ask(json.dumps(fields)))


class TaxForm(unittest.TestCase):
    def test_each_filing_status_in_2018(self):
        # (j)(2)(A) to (E), each worked by hand from the printed table
        for status, income, tax in (("single", "50,000", "$6,939.50"), ("joint", "100000", "$13,879.00"),
                                    ("separate", "350,000", "$99,189.50"), ("head", "60,000", "$7,748.00"),
                                    ("surviving", "19,050", "$1,905.00"), ("estate", "10,000", "$2,136.50"),
                                    ("trust", "2,000", "$200.00")):
            r = ask(year=2018, status=status, income=income)
            self.assertEqual((r["decided"], r["amount"]), (True, tax), status)

    def test_a_status_section_2_decides(self):
        proof = ask(year=2018, status="head", income="60000")["proof"]
        rule = next(s for s in proof if s.get("label") == "sec2/2(b)(1)")
        self.assertEqual(rule["path"], "rules/title26/sec2.brac")
        self.assertTrue((ROOT / rule["path"]).read_text().splitlines()[rule["line"] - 1].startswith("rule 2(b)(1) "))

    def test_a_gain(self):
        self.assertEqual(ask(year=2018, status="single", income="100,000", gain="40,000")["amount"], "$15,139.50")

    def test_what_is_not_settled_says_so(self):
        r = ask(year=2024, status="single", income="50000")
        self.assertFalse(r["decided"])
        self.assertIn("price indexes", r["issues"][0])

    def test_what_cannot_be_read(self):
        self.assertEqual(ask(year=2018, status="single", income="")["problem"], "enter taxable income")
        self.assertIn("not an amount", ask(year=2018, status="single", income="lots")["problem"])
