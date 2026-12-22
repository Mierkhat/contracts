#!/usr/bin/env python3
"""Verify the migration receipt reference sheet against migration/src/types.rs."""
import re
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(HERE))
import check_abi_shapes as abi  # noqa: E402

TYPES = ROOT / "migration/src/types.rs"
DOC = ROOT / "docs/MIGRATION_RECEIPT.md"
REQUIRED_WORDS = ("unit", "index", "hash", "source", "destination", "intermediary", "parallel")


def check(condition, message):
    if not condition:
        raise ValueError(message)


def verify(doc_text, types_text=None):
    if types_text is None:
        types_text = TYPES.read_text(encoding="utf-8")
    types = abi.parse_types(types_text)
    check("MigrationReceipt" in types and types["MigrationReceipt"][0] == "struct",
          "MigrationReceipt not found in migration/src/types.rs")
    fields = types["MigrationReceipt"][1]
    documented = {}
    for match in re.finditer(r"^\|\s*`(\w+)`\s*\|\s*`([^`]+)`\s*\|\s*([^|]+?)\s*\|", doc_text, re.M):
        name = match[1]
        check(name not in documented, f"Reference sheet documents duplicate field {name}")
        check(match[3].strip(), f"MigrationReceipt field {name} has no units or meaning")
        documented[name] = re.sub(r"\s+", "", match[2])
    for name, field_type in fields:
        check(name in documented,
              f"MigrationReceipt field {name} is missing from the reference sheet")
        check(documented[name] == field_type,
              f"MigrationReceipt field {name} type {documented[name]} differs from {field_type}")
    declared = {name for name, _ in fields}
    check(set(documented) == declared,
          f"Reference sheet documents undeclared fields: {sorted(set(documented) - declared)}")
    check("migration/src/types.rs" in doc_text,
          "Reference sheet must name migration/src/types.rs as its source")
    lowered = doc_text.lower()
    for word in REQUIRED_WORDS:
        check(word in lowered, f"Reference sheet must mention {word}")
    return True


def main():
    verify(DOC.read_text(encoding="utf-8"), TYPES.read_text(encoding="utf-8"))
    print("PASS: migration receipt reference covers all MigrationReceipt fields and types")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        sys.exit(f"FAIL: {error}")
