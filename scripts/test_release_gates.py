import importlib.util
import json
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "check_release_gates",
    Path(__file__).with_name("check_release_gates.py"),
)
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)


class ReleaseGateTests(unittest.TestCase):
    def test_checked_in_gates_file_is_valid_and_not_ready(self):
        data = json.loads(mod.DEFAULT_GATES_PATH.read_text(encoding="utf-8"))
        res = mod.evaluate_gates(data)
        self.assertEqual(res["errors"], [])
        self.assertFalse(res["ready"])
        self.assertGreater(len(res["incomplete_gates"]), 0)

    def test_unknown_and_blocked_gates_cannot_appear_complete(self):
        for status in ("unknown", "blocked"):
            sample = {
                "schemaVersion": 1,
                "mainnetEnabled": False,
                "gates": [
                    {
                        "id": f"gate-{status}",
                        "title": "Test gate",
                        "status": status,
                        "deployment_claimed": False,
                        "required_evidence": ["docs/RELEASE_STATUS.md"],
                    }
                ],
            }
            res = mod.evaluate_gates(sample)
            self.assertFalse(res["ready"])
            self.assertIn(f"gate-{status}", res["incomplete_gates"])
            self.assertEqual(res["errors"], [])

    def test_blocked_gate_claiming_deployment_is_rejected(self):
        sample = {
            "schemaVersion": 1,
            "mainnetEnabled": False,
            "gates": [
                {
                    "id": "bad-claim",
                    "title": "Bad gate",
                    "status": "blocked",
                    "deployment_claimed": True,
                    "required_evidence": ["docs/RELEASE_STATUS.md"],
                }
            ],
        }
        res = mod.evaluate_gates(sample)
        self.assertFalse(res["ready"])
        self.assertTrue(len(res["errors"]) > 0)

    def test_invalid_status_is_rejected(self):
        sample = {
            "schemaVersion": 1,
            "mainnetEnabled": False,
            "gates": [
                {
                    "id": "mystery",
                    "title": "Mystery gate",
                    "status": "shipped",
                    "deployment_claimed": False,
                    "required_evidence": ["docs/RELEASE_STATUS.md"],
                }
            ],
        }
        res = mod.evaluate_gates(sample)
        self.assertFalse(res["ready"])
        self.assertIn("mystery", res["incomplete_gates"])
        self.assertTrue(len(res["errors"]) > 0)


if __name__ == "__main__":
    unittest.main()
