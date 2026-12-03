"""Each rule linked to the published text it encodes."""

import glob

from bracton import lang, serve
from bracton.proof import render
from tests.test_bracton import ROOT, Files

LAW = '''link "(2\\d\\d)((?:\\([^)]+\\))*).*" "https://www.law.cornell.edu/uscode/text/29/{1}#{2|_}"
link "(778\\.\\d+)((?:\\([^)]+\\))*).*" "https://www.ecfr.gov/current/title-29/section-{1}#p-{1}{2}"
fact f(X) = V
    attested by X
rule 207(a)(1)
    p(X) = V
    when
        f(X) = V
rule 778.113(b)-weekly
    q(X) = V
    when
        f(X) = V
rule unlinked
    r(X) = V
    when
        f(X) = V
rule own
    source "https://example.org/the-text"
    s(X) = V
    when
        f(X) = V
'''


CITES = '''rule 207(a)(2)
    cites "one and  one-half times"
    cites 207(e) "regular rate"
    cites 207(a)(1)
    t(X) = V
    when
        f(X) = V
table kinds "what is left out of the regular rate"
    cites 207(e) "shall not be deemed"
    left_out(Kind)
    row bonus   cites 207(e)(1)      # at the employer's discretion
    row gift    cites 207(e)(2) "sums paid as gifts" cites 207(e)(3)
    row other
'''


class Links(Files):
    def urls(self, rules):
        program = self.model(rules).program
        return {r.label.split("/", 1)[1]: r.url for r in program.rules}

    def test_labels_to_addresses(self):
        urls = self.urls(LAW)
        self.assertEqual(urls["207(a)(1)"], "https://www.law.cornell.edu/uscode/text/29/207#a_1")
        self.assertEqual(urls["778.113(b)-weekly"],
                         "https://www.ecfr.gov/current/title-29/section-778.113#p-778.113(b)")
        self.assertEqual(urls["unlinked"], "")
        self.assertEqual(urls["own"], "https://example.org/the-text")

    def test_refused(self):
        self.refuses('link "(" "https://x.org"\n', "not a pattern")
        self.refuses('link ".*" "javascript:alert(1)"\n', "http or https")
        self.refuses('link "(a)" "https://x.org/{2}"\n', "no group 2")
        self.refuses('fact f(X)\n    attested by X\nrule 1\n    source "file:///etc"\n    p(X)\n'
                     '    when\n        f(X)\n', "http or https")

    def test_cites(self):
        program = self.model(LAW + CITES).program
        cites = {r.label.split("/", 1)[1] + "".join(f" {a.value}" for a in r.head.args if isinstance(a, lang.Lit)):
                 [(c.place, c.words) for c in r.cites] for r in program.rules if r.cites}
        self.assertEqual(cites, {
            "207(a)(2)": [("207(a)(2)", "one and one-half times"), ("207(e)", "regular rate"), ("207(a)(1)", "")],
            "kinds bonus": [("207(e)", "shall not be deemed"), ("207(e)(1)", "")],
            "kinds gift": [("207(e)", "shall not be deemed"), ("207(e)(2)", "sums paid as gifts"), ("207(e)(3)", "")],
            "kinds other": [("207(e)", "shall not be deemed")]})
        rule = next(r for r in program.rules if r.label.endswith("207(a)(2)"))
        self.assertEqual(rule.links, [
            "https://www.law.cornell.edu/uscode/text/29/207#a_2:~:text=one%20and%20one%2Dhalf%20times",
            "https://www.law.cornell.edu/uscode/text/29/207#e:~:text=regular%20rate",
            "https://www.law.cornell.edu/uscode/text/29/207#a_1"])
        plain = next(r for r in program.rules if r.label.endswith("207(a)(1)"))
        self.assertEqual(plain.links, [plain.url])

    def test_cites_refused(self):
        rule = "fact f(X)\n    attested by X\nrule 1\n    {}\n    p(X)\n    when\n        f(X)\n"
        self.refuses(rule.format("cites"), "a place, the words in quotes, or both")
        self.refuses(rule.format('cites 207(a) ""'), "has none")
        self.refuses(rule.format('cites 207(a) "one" two'), "did not expect 'two'")
        self.refuses("fact cites(X)\n    attested by X\n", "cites")

    def test_proofs_carry_them(self):
        m = self.model(LAW, "event f(a) = 1 on 2026-01-01 attested by a\n")
        cell = m.cell("p", next(iter(m.cells("p"))))
        pairs = render(m, cell.winner, with_rules=True)
        self.assertEqual(pairs[0][1].label, "law/207(a)(1)")
        lines = serve.proof_lines(m, cell.winner)
        self.assertEqual(lines[0]["url"], "https://www.law.cornell.edu/uscode/text/29/207#a_1")

    def test_every_rule_in_the_law_is_linked(self):
        for f in sorted(glob.glob(str(ROOT / "rules" / "*.brac"))):
            program = lang.load(f)
            if program.main.name in ("settlement", "currencies"):
                continue        # common sense, and a list of units
            unlinked = [r.label for r in program.rules if r.ruleset is program.main and not r.url]
            self.assertEqual(unlinked, [], f)

    def test_explain_prints_them(self):
        import contextlib, io
        from bracton.cli import main
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            main(["explain", str(ROOT / "examples" / "ana" / "ledger.brac"), "--links"])
        self.assertIn("https://www.ecfr.gov/current/title-29/section-778.106", out.getvalue())
