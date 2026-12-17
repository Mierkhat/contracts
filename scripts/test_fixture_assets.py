import copy
import importlib.util
import json
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "check_fixture_assets",
    Path(__file__).with_name("check_fixture_assets.py"),
)
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)


class FixtureAssetIdentityTests(unittest.TestCase):
    def test_checked_in_testnet_fixture_has_no_mismatches(self):
        data = json.loads(mod.DEFAULT_FIXTURE_PATH.read_text(encoding="utf-8"))
        report = mod.check_fixture_identities(data)
        self.assertTrue(report["dryRun"])
        self.assertEqual(report["mismatches"], [])
        self.assertTrue(report["ok"])

    def test_synthetic_token_mismatch_is_reported(self):
        data = json.loads(mod.DEFAULT_FIXTURE_PATH.read_text(encoding="utf-8"))
        broken = copy.deepcopy(data)
        broken["bundle"]["tokens"][0]["address"] = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM"
        report = mod.check_fixture_identities(broken)
        self.assertFalse(report["ok"])
        self.assertTrue(any("not listed in bundle.tokens" in m for m in report["mismatches"]))

    def test_incomplete_synthetic_record_is_reported(self):
        incomplete = {
            "network": "Test SDF Network ; September 2015",
            "bundle": {
                "guard": "CA42L7LDVJMI2BXBNRURXF6K6MVCTBZGND6RP5NYFEGIGWR3HTLNTT74",
                "profile": {
                    "vault": {"address": "CBNLZ7V5BG4UYZ645GXY7MGYYE3I676K7AMLVNQAZI5NIWOOXO36ILZZ"},
                    "assets": [],
                },
                "tokens": [],
            },
        }
        report = mod.check_fixture_identities(incomplete)
        self.assertFalse(report["ok"])
        self.assertTrue(any("shareDecimals" in m for m in report["mismatches"]))
        self.assertTrue(any("bundle.profile.settlement" in m for m in report["mismatches"]))


if __name__ == "__main__":
    unittest.main()
