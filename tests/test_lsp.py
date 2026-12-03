"""The language server: what an editor is told about a file as it is written."""

import subprocess
import sys
from pathlib import Path

from bracton import lsp
from tests.test_bracton import ROOT, Files

LAW = '''public law "the law"

link "s\\.(\\d+)" "https://example.org/law#{1}"

fact worked(Person: party, Day: date) = Hours: number "hours worked that day"
    attested by Person

rule s.1 "an hour pays ten dollars"
    pay(P, D) = H * $10
    when
        worked(P, D) = H

rule s.2 "but nothing on a Sunday"
    overrides s.1
    pay(P, D) = $0
    when
        worked(P, D)
        weekday(D) = 7
'''
TOML = 'name = "shop"\ndescription = "A shop"\nbracton = "0.1"\n'
CASE = '''case one "a Monday"

use law

event worked(ana, 2026-03-02) = 8 on 2026-03-02 attested by ana

expect pay(ana, 2026-03-02) = $80
'''


class Editor(Files):
    def setUp(self):
        super().setUp()
        self.server = lsp.Server()
        self.write("bracton.toml", TOML)
        self.law = self.write("law.brac", LAW)
        self.case = self.write("one.brac", CASE)

    def tell(self, method, **params):
        """Send it; return what was said of each file since, by file name."""
        out = self.server.handle({"jsonrpc": "2.0", "method": method, "params": params})
        return {Path(m["params"]["uri"]).name: m["params"]["diagnostics"] for m in out
                if m["method"] == "textDocument/publishDiagnostics"}

    def ask(self, method, path, **params):
        reply, = self.server.handle({"jsonrpc": "2.0", "id": 1, "method": method,
                                     "params": {"textDocument": {"uri": path.as_uri()}, **params}})
        return reply["result"]

    def open(self, path, text=None):
        return self.tell("textDocument/didOpen", textDocument={
            "uri": path.as_uri(), "text": path.read_text() if text is None else text})

    def change(self, path, text):
        return self.tell("textDocument/didChange", textDocument={"uri": path.as_uri()},
                         contentChanges=[{"text": text}])

    def at(self, text, find, plus=0):
        line = next(n for n, l in enumerate(text.split("\n")) if find in l)
        return {"line": line, "character": text.split("\n")[line].index(find) + plus}

    def test_what_it_says_it_does(self):
        reply, = self.server.handle({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})
        self.assertTrue(reply["result"]["capabilities"]["hoverProvider"])
        reply, = self.server.handle({"jsonrpc": "2.0", "id": 2, "method": "textDocument/rename", "params": {}})
        self.assertEqual(reply["error"]["code"], -32601)

    def test_a_file_with_nothing_wrong(self):
        self.assertEqual(self.open(self.law), {"law.brac": []})

    def test_what_is_refused_is_shown_where_it_is_and_taken_back(self):
        self.open(self.law)
        said = self.change(self.law, LAW.replace("weekday(D) = 7", "weekday(Day) = 7"))
        problem, = said["law.brac"]
        self.assertEqual((problem["severity"], problem["range"]["start"]["line"]), (lsp.ERROR, 12))
        self.assertIn("Day", problem["message"])
        self.assertEqual(self.change(self.law, LAW), {"law.brac": []})

    def test_unsaved_rules_are_what_a_case_is_run_on(self):
        self.open(self.case)
        self.assertEqual(self.open(self.law), {"law.brac": []})        # nothing new of the case
        said = self.change(self.law, LAW.replace("H * $10", "H * $11"))
        problem, = said["one.brac"]
        self.assertEqual((problem["severity"], problem["range"]["start"]["line"]), (lsp.WARNING, 6))
        self.assertIn("settled at $80.00, derived $88.00", problem["message"])
        self.assertEqual(self.law.read_text(), LAW)             # nothing was saved

    def test_an_error_in_a_file_that_is_used_is_shown_there(self):
        self.law.write_text(LAW.replace("weekday(D) = 7", "weekday(Day) = 7"))
        said = self.open(self.case)
        self.assertEqual(said["one.brac"], [])
        self.assertEqual(said["law.brac"][0]["range"]["start"]["line"], 12)
        self.assertEqual(self.tell("textDocument/didClose", textDocument={"uri": self.case.as_uri()}),
                         {"law.brac": []})

    def test_hover(self):
        self.open(self.law)
        said = self.ask("textDocument/hover", self.law, position=self.at(LAW, "worked(P, D) = H", 2))
        self.assertIn("fact worked(Person: party, Day: date) = Hours: number", said["contents"]["value"])
        self.assertIn("hours worked that day", said["contents"]["value"])
        said = self.ask("textDocument/hover", self.law, position=self.at(LAW, "rule s.2", 6))
        self.assertIn("but nothing on a Sunday", said["contents"]["value"])
        self.assertIn("(https://example.org/law#2)", said["contents"]["value"])
        said = self.ask("textDocument/hover", self.law, position=self.at(LAW, "pay(P, D) = H"))
        self.assertIn("concluded by `law/s.1`, `law/s.2`", said["contents"]["value"])
        self.assertIsNone(self.ask("textDocument/hover", self.law, position={"line": 1, "character": 0}))

    def test_where_things_are(self):
        self.open(self.case)
        self.open(self.law)

        def lines(path, text, find, plus=0):
            found = self.ask("textDocument/definition", path, position=self.at(text, find, plus))
            return [(Path(f["uri"]).name, f["range"]["start"]["line"]) for f in found]

        self.assertEqual(lines(self.case, CASE, "worked(ana", 1), [("law.brac", 4)])
        self.assertEqual(lines(self.case, CASE, "pay(ana", 1), [("law.brac", 7), ("law.brac", 12)])
        self.assertEqual(lines(self.law, LAW, "overrides s.1", 11), [("law.brac", 7)])
        self.assertEqual(lines(self.case, CASE, "use law", 5), [("law.brac", 0)])

    def test_what_a_rule_cites_is_a_link(self):
        text = LAW.replace('    overrides s.1\n', '    overrides s.1\n    cites "on a Sunday"   # the words\n'
                           '    cites s.9\n')
        self.open(self.law, text)
        links = self.ask("textDocument/documentLink", self.law)
        cited = [(l["range"]["start"]["line"], l["range"]["end"]["character"] - l["range"]["start"]["character"],
                  l["target"]) for l in links if l["range"]["start"]["character"] > 5]
        self.assertEqual(cited, [(14, 13, "https://example.org/law#2:~:text=on%20a%20Sunday"),
                                 (15, 3, "https://example.org/law#9")])

    def test_a_rule_is_a_link_to_its_law(self):
        self.open(self.law)
        links = self.ask("textDocument/documentLink", self.law)
        self.assertEqual([(l["range"]["start"]["line"], l["target"]) for l in links],
                         [(7, "https://example.org/law#1"), (12, "https://example.org/law#2")])
        self.open(self.case)
        link, = self.ask("textDocument/documentLink", self.case)
        self.assertEqual(Path(link["target"]).name, "law.brac")

    def test_outline_and_names(self):
        self.open(self.law)
        outline = self.ask("textDocument/documentSymbol", self.law)
        self.assertEqual([(s["name"], s["range"]["start"]["line"], s["range"]["end"]["line"]) for s in outline],
                         [("worked", 4, 5), ("s.1", 7, 10), ("s.2", 12, 17)])
        names = {i["label"]: i for i in self.ask("textDocument/completion", self.law,
                                                 position={"line": 0, "character": 0})}
        self.assertEqual(names["worked"]["detail"], "fact worked(Person: party, Day: date) = Hours: number")
        self.assertTrue({"pay", "weekday", "overrides", "party"} <= set(names))

    def test_positions_count_as_the_protocol_does(self):
        self.assertEqual(lsp.from_utf16("𝒳 = 1", 2), 1)
        self.assertEqual(lsp.to_utf16("𝒳 = 1", 1), 2)


class Wire(Files):
    def test_over_standard_input_and_output(self):
        law = self.write("law.brac", LAW.replace("weekday(D) = 7", "weekday(Day) = 7"))
        server = subprocess.Popen([sys.executable, "-m", "bracton", "lsp"], cwd=ROOT,
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.addCleanup(lambda: [stream.close() for stream in (server.stdin, server.stdout, server.stderr)])

        def send(method, params=None, **more):
            lsp.write_message(server.stdin, {"jsonrpc": "2.0", "method": method, "params": params or {}, **more})

        replies = lsp.Reader(server.stdout)
        send("initialize", id=1)
        self.assertEqual(replies.message()["result"]["serverInfo"]["name"], "bracton")
        send("textDocument/didOpen", {"textDocument": {"uri": law.as_uri(), "text": law.read_text()}})
        said = replies.message()
        self.assertEqual(said["params"]["diagnostics"][0]["range"]["start"]["line"], 12)
        send("shutdown", id=2)
        self.assertEqual(replies.message(), {"jsonrpc": "2.0", "id": 2, "result": None})
        send("exit")
        self.assertEqual((server.wait(timeout=30), server.stderr.read()), (0, b""))

    def test_changes_with_more_behind_them_are_checked_once(self):
        law = self.write("law.brac", LAW)
        server = lsp.Server()

        def change(text, more):
            return server.handle({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
                "textDocument": {"uri": law.as_uri()}, "contentChanges": [{"text": text}]}}, more=more)

        server.handle({"jsonrpc": "2.0", "method": "textDocument/didOpen",
                       "params": {"textDocument": {"uri": law.as_uri(), "text": LAW}}})
        self.assertEqual(change(LAW.replace("weekday(D)", "weekday(Day)"), more=True), [])
        self.assertEqual(change(LAW.replace("weekday(D)", "weekday(Dy)"), more=False)[0]["params"]["diagnostics"][0]
                         ["message"].count("Dy"), 1)
