import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    "record_phase_timings",
    Path(__file__).with_name("record_phase_timings.py"),
)
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)


class PhaseTimingTests(unittest.TestCase):
    def test_successful_phase_records_duration_and_summary(self):
        with tempfile.TemporaryDirectory() as td:
            summary = Path(td) / "summary.md"
            rec = mod.run_phase(
                "build_check",
                [sys.executable, "-c", "print('ok')"],
                summary_path=summary,
            )
            self.assertEqual(rec["exit_code"], 0)
            self.assertEqual(rec["status"], "passed")
            self.assertGreaterEqual(rec["duration_seconds"], 0.0)
            content = summary.read_text(encoding="utf-8")
            self.assertIn("build_check", content)
            self.assertIn("passed", content)

    def test_failing_phase_records_nonzero_exit_and_failed_status(self):
        with tempfile.TemporaryDirectory() as td:
            summary = Path(td) / "summary.md"
            rec = mod.run_phase(
                "format_check",
                [sys.executable, "-c", "import sys; sys.exit(3)"],
                summary_path=summary,
            )
            self.assertEqual(rec["exit_code"], 3)
            self.assertEqual(rec["status"], "failed")
            content = summary.read_text(encoding="utf-8")
            self.assertIn("format_check", content)
            self.assertIn("failed", content)


if __name__ == "__main__":
    unittest.main()
