"""The generic interface: what it is told, what it may write, and who may ask."""

import http.client
import json
import tempfile
import threading
import unittest
from http.server import ThreadingHTTPServer
from pathlib import Path

from bracton import serve
from tests.test_bracton import ROOT

ANA = ROOT / "examples" / "ana"
UNANSWERED = (ANA / "unanswered.brac").read_text().replace(
    "use examples.ana.contract", f'use "{ANA}/contract.brac"')      # read from outside the project
QUESTION = {"kind": "answer", "pred": "exempt_capacity", "args": ["acme", "ana", "computer_employee"],
            "answer": "no", "on": "2026-11-09", "by": "payroll_officer", "for": "acme",
            "because": "looks after the till, not the software"}


class Ledger(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.path = Path(d.name) / "unanswered.brac"
        self.path.write_text(UNANSWERED)

    def refused(self, data, saying):
        before = self.path.read_text()
        with self.assertRaisesRegex(serve.Refused, saying):
            serve.record(self.path, data)
        self.assertEqual(self.path.read_text(), before)

    def hours(self, value, who="acme", week="2026-11-09"):
        return {"kind": "event", "pred": "hours", "args": ["acme", "ana", week], "value": value,
                "on": "2026-11-15", "attested": [{"who": who, "via": "time clock"}]}

    def test_what_the_page_is_told(self):
        s = serve.snapshot(self.path, None)
        self.assertEqual(s["kind"], "ledger")
        self.assertTrue(s["obligations"] and not s["obligations"][0]["decided"])
        asked = {(q["pred"], tuple(q["args"])) for q in s["questions"]["open"]}
        self.assertIn(("exempt_capacity", ("acme", "ana", "computer_employee")), asked)
        hours = next(f for f in s["declarations"]["facts"] if f["pred"] == "hours")
        self.assertEqual([a["type"]["kind"] for a in hours["args"]], ["party", "party", "date"])
        self.assertEqual(hours["attesters"], [{"arg": 0}, {"arg": 1}])
        rate = next(f for f in s["declarations"]["facts"] if f["pred"] == "hourly_rate_of")
        self.assertEqual(rate["value"]["type"], {"kind": "unit", "text": "USD", "unit": "USD", "sign": "$"})

    def test_recording_an_event(self):
        text = serve.record(self.path, self.hours("41"))
        self.assertIn('event hours(acme, ana, 2026-11-09) = 41 on 2026-11-15', text)
        keys = [o["key"] for o in serve.snapshot(self.path, None)["obligations"]]
        self.assertIn(["acme", "ana", "wages", "2026-11-09"], keys)

    def test_answering_a_question(self):
        for capacity in ("computer_employee", "outside_sales", "teacher", "lawyer_or_doctor"):
            serve.record(self.path, {**QUESTION, "args": ["acme", "ana", capacity]})
        first = serve.snapshot(self.path, None)["obligations"][0]
        self.assertEqual((first["decided"], first["amount"]), (True, "$1,470.00"))

    def test_what_is_refused(self):
        self.refused(self.hours("$41"), r"H is a number, not \$41.00")
        self.refused(self.hours("41", week="soon"), "Week is a date, not soon")
        self.refused(self.hours("41 on 2026-01-01 attested by ana\nevent x"), "is not one value")
        self.refused(self.hours("41 # a comment"), "is not one value")
        self.refused(self.hours("41", who="irs"), "irs cannot attest it")
        self.refused({**QUESTION, "for": "ana"}, "ignored")
        self.refused({**QUESTION, "because": 'he said "no"'}, "double quote")
        self.refused({**QUESTION, "on": "yesterday"}, "not a date")
        self.refused({"kind": "event", "pred": "nothing", "args": [], "on": "2026-01-01",
                      "attested": [{"who": "acme"}]}, "nothing declares")


class Server(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.path = Path(d.name) / "unanswered.brac"
        self.path.write_text(UNANSWERED)
        self.token = "a-token-for-testing"
        server = ThreadingHTTPServer(("127.0.0.1", 0), serve.handler(self.path, self.token, 0))
        port = server.server_address[1]
        server.RequestHandlerClass = serve.handler(self.path, self.token, port)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        self.port = port

    def request(self, method, url, body=None, host=None, token=True):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=30)
        headers = {"Host": host or f"127.0.0.1:{self.port}"}
        if token:
            headers["X-Bracton-Token"] = self.token
        if body is not None:
            headers["Content-Type"] = "application/json"
        c.request(method, url, json.dumps(body) if body is not None else None, headers)
        r = c.getresponse()
        data = r.read()
        c.close()
        return r.status, data

    def test_the_page_carries_its_token(self):
        status, page = self.request("GET", "/", token=False)
        self.assertEqual(status, 200)
        self.assertIn(self.token.encode(), page)

    def test_only_with_the_token_and_from_this_machine(self):
        self.assertEqual(self.request("GET", "/api/state", token=False)[0], 403)
        self.assertEqual(self.request("GET", "/api/state", host="evil.example")[0], 403)
        self.assertEqual(self.request("GET", "/", host="evil.example", token=False)[0], 403)
        self.assertEqual(self.request("POST", "/api/record", QUESTION, token=False)[0], 403)

    def test_state_and_record(self):
        status, data = self.request("GET", "/api/state?as_of=2026-11-30")
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(data)["as_of"], "2026-11-30")
        status, data = self.request("POST", "/api/record", QUESTION)
        self.assertEqual(status, 200, data)
        status, data = self.request("POST", "/api/record", {**QUESTION, "for": "ana"})
        self.assertEqual(status, 422)
        self.assertIn("ignored", json.loads(data)["error"])


if __name__ == "__main__":
    unittest.main()
