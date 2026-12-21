import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "migration_receipt", Path(__file__).with_name("check_migration_receipt.py")
)
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)


class MigrationReceiptReferenceTests(unittest.TestCase):
    def test_committed_reference_covers_all_fields_and_types(self):
        self.assertTrue(mod.verify(mod.DOC.read_text(), mod.TYPES.read_text()))

    def test_missing_or_undeclared_field_fails(self):
        doc = mod.DOC.read_text().replace(
            "| `converted` | `Vec<i128>` |", "| `converted_other` | `Vec<i128>` |"
        )
        with self.assertRaises(ValueError):
            mod.verify(doc, mod.TYPES.read_text())

    def test_wrong_declared_type_fails(self):
        doc = mod.DOC.read_text().replace(
            "| `converted` | `Vec<i128>` |", "| `converted` | `u32` |"
        )
        with self.assertRaises(ValueError):
            mod.verify(doc, mod.TYPES.read_text())

    def test_missing_units_or_index_language_fails(self):
        doc = mod.DOC.read_text()
        for word in ("unit", "index", "hash"):
            doc = doc.replace(word, "").replace(word.capitalize(), "")
        with self.assertRaises(ValueError):
            mod.verify(doc, mod.TYPES.read_text())

    def test_duplicate_field_fails(self):
        doc = mod.DOC.read_text().replace(
            "| `destination` | `Address` | Destination vault contract address. Not a token amount. |",
            "| `destination` | `Address` | Destination vault contract address. Not a token amount. |\n"
            "| `destination` | `Address` | Duplicate destination row. |",
        )
        with self.assertRaises(ValueError) as caught:
            mod.verify(doc, mod.TYPES.read_text())
        self.assertIn("duplicate", str(caught.exception))

    def test_missing_units_or_meaning_fails(self):
        doc = mod.DOC.read_text().replace(
            "| `destination` | `Address` | Destination vault contract address. Not a token amount. |",
            "| `destination` | `Address` |  |",
        )
        with self.assertRaises(ValueError) as caught:
            mod.verify(doc, mod.TYPES.read_text())
        self.assertIn("units or meaning", str(caught.exception))

    def test_missing_source_or_required_concepts_fails(self):
        doc = mod.DOC.read_text().replace("migration/src/types.rs", "migration/src/other.rs")
        with self.assertRaises(ValueError):
            mod.verify(doc, mod.TYPES.read_text())
        doc = mod.DOC.read_text().replace("intermediary", "")
        with self.assertRaises(ValueError):
            mod.verify(doc, mod.TYPES.read_text())
        doc = mod.DOC.read_text().replace("parallel", "")
        with self.assertRaises(ValueError):
            mod.verify(doc, mod.TYPES.read_text())


if __name__ == "__main__":
    unittest.main()
