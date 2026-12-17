#!/usr/bin/env python3
"""Validate the machine-readable release-gate checklist."""

import argparse
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_GATES_PATH = ROOT / "docs" / "release-gates.json"
ALLOWED_STATUSES = {"complete", "pending", "blocked", "unknown"}


def evaluate_gates(data: dict, repo_root: Path = ROOT) -> dict:
    """Validate checklist structure and compute release readiness.

    Unknown or blocked gates can never appear complete, and any gate marked
    complete must declare non-empty required_evidence.
    """
    errors: list[str] = []
    if not isinstance(data, dict):
        return {"ready": False, "incomplete_gates": [], "errors": ["Root JSON must be an object."]}

    gates = data.get("gates")
    if not isinstance(gates, list) or len(gates) == 0:
        return {"ready": False, "incomplete_gates": [], "errors": ["'gates' must be a non-empty list."]}

    incomplete_gates: list[str] = []
    seen_ids: set[str] = set()

    for idx, gate in enumerate(gates):
        if not isinstance(gate, dict):
            errors.append(f"Gate at index {idx} must be an object.")
            continue

        gate_id = gate.get("id")
        if not isinstance(gate_id, str) or not gate_id.strip():
            errors.append(f"Gate at index {idx} is missing a non-empty string 'id'.")
            gate_id = f"index-{idx}"
        elif gate_id in seen_ids:
            errors.append(f"Duplicate gate id '{gate_id}'.")
        seen_ids.add(gate_id)

        status = gate.get("status")
        if status not in ALLOWED_STATUSES:
            errors.append(
                f"Gate '{gate_id}' has invalid status {status!r}; allowed: {sorted(ALLOWED_STATUSES)}."
            )
            incomplete_gates.append(gate_id)
            continue

        evidence = gate.get("required_evidence")
        if not isinstance(evidence, list) or len(evidence) == 0:
            errors.append(f"Gate '{gate_id}' must declare non-empty 'required_evidence'.")

        if status != "complete":
            incomplete_gates.append(gate_id)
            if gate.get("deployment_claimed") is True:
                errors.append(
                    f"Gate '{gate_id}' cannot claim deployment while status is '{status}'."
                )
        elif isinstance(evidence, list):
            for item in evidence:
                if isinstance(item, str) and ("/" in item or item.endswith(".json")):
                    if not (repo_root / item).exists():
                        errors.append(
                            f"Gate '{gate_id}' is marked complete but evidence path '{item}' is missing."
                        )

    if data.get("mainnetEnabled") is True and incomplete_gates:
        errors.append("mainnetEnabled cannot be true while incomplete gates remain.")

    ready = len(errors) == 0 and len(incomplete_gates) == 0
    return {
        "ready": ready,
        "incomplete_gates": incomplete_gates,
        "errors": errors,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--file", type=Path, default=DEFAULT_GATES_PATH, help="Path to release-gates.json")
    parser.add_argument("--require-ready", action="store_true", help="Exit non-zero if any gate is incomplete")
    args = parser.parse_args()

    data = json.loads(args.file.read_text(encoding="utf-8"))
    result = evaluate_gates(data)
    print(json.dumps(result, indent=2))

    if result["errors"]:
        return 1
    if args.require_ready and not result["ready"]:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
