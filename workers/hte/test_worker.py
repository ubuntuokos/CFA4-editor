# SPDX-License-Identifier: GPL-3.0-or-later
"""Protocol tests for cfa4-hte-worker. They need the built worker but no model: a missing model is part of the contract."""
import json
import os
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORKER = Path(os.environ.get("CFA4_HTE_WORKER", ROOT / "target" / "hte-worker" / "cfa4-hte-worker"))


def run(lines, model_dir="/nonexistent-cfa4-model"):
    data = "".join(l if l.endswith("\n") else l + "\n" for l in lines)
    p = subprocess.run(
        [str(WORKER), "--model-dir", model_dir, "--engine", "e", "--source", "hu", "--target", "en"],
        input=data, capture_output=True, text=True, timeout=60,
    )
    assert p.returncode == 0, p.stderr
    return [json.loads(l) for l in p.stdout.splitlines()]


def tr(i, text="Szia", **kw):
    r = {"v": 1, "id": i, "op": "translate", "engine": "e", "source": "hu", "target": "en", "text": text}
    r.update(kw)
    return json.dumps(r)


@unittest.skipUnless(WORKER.exists(), "cfa4-hte-worker is not built")
class WorkerProtocol(unittest.TestCase):
    def test_ping_and_missing_model_keep_the_worker_alive(self):
        a, b, c = run(['{"v":1,"id":1,"op":"ping"}', tr(2), '{"v":1,"id":3,"op":"ping"}'])
        self.assertEqual(a, {"v": 1, "id": 1, "ok": True})
        self.assertEqual((b["id"], b["ok"], b["code"]), (2, False, "model_missing"))
        self.assertEqual(c, {"v": 1, "id": 3, "ok": True})

    def test_wrong_engine_and_pair(self):
        a, b = run([tr(1, engine="other"), tr(2, source="en", target="hu")])
        self.assertEqual(a["code"], "wrong_engine")
        self.assertEqual(b["code"], "unsupported_pair")

    def test_bad_requests_do_not_end_the_worker(self):
        out = run(["not json", '{"v":2,"id":4,"op":"ping"}', '{"v":1,"id":5,"op":"nope"}', "[]", '{"v":1,"id":6,"op":"ping"}'])
        self.assertEqual([o["ok"] for o in out], [False, False, False, False, True])
        self.assertEqual(out[1]["id"], 4)

    def test_oversized_text_and_line(self):
        a, b, c = run([tr(1, "x" * (64 * 1024 + 1)), "y" * (600 * 1024), '{"v":1,"id":3,"op":"ping"}'])
        self.assertEqual(a["code"], "text_too_long")
        self.assertEqual(b["code"], "bad_request")
        self.assertTrue(c["ok"])  # the worker is still serving

    def test_unicode_escapes(self):
        (a,) = run([tr(1, "\U0001F3AC árvíztűrő").replace("\U0001F3AC", "\\ud83c\\udfac")])
        self.assertEqual(a["code"], "model_missing")  # parsed fine, then no model
        (b,) = run(['{"v":1,"id":2,"op":"translate","engine":"e","source":"hu","target":"en","text":"\\ud83c"}'])
        self.assertEqual(b["code"], "bad_request")  # a lone surrogate is invalid

    def test_ends_at_eof_and_reports_version(self):
        self.assertEqual(run([]), [])
        p = subprocess.run([str(WORKER), "--version"], capture_output=True, text=True, timeout=30)
        self.assertIn("protocol 1", p.stdout)


if __name__ == "__main__":
    unittest.main()
