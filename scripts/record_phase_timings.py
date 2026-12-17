#!/usr/bin/env python3
"""Run a named CI phase command, measure its wall-clock duration, and record it."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def run_phase(phase: str, command: list[str], summary_path: Path | None = None) -> dict:
    start = time.monotonic()
    proc = subprocess.run(command)
    elapsed = round(time.monotonic() - start, 3)
    record = {
        "phase": phase,
        "command": command,
        "duration_seconds": elapsed,
        "exit_code": proc.returncode,
        "status": "passed" if proc.returncode == 0 else "failed",
    }
    line = f"[ci-timing] phase={phase} status={record['status']} duration_seconds={elapsed} exit_code={proc.returncode}"
    print(line, flush=True)
    if summary_path is not None:
        summary_path.parent.mkdir(parents=True, exist_ok=True)
        with summary_path.open("a", encoding="utf-8") as fh:
            fh.write(f"- `{phase}`: **{record['status']}** in `{elapsed}s` (exit `{proc.returncode}`)\n")
    return record


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--phase", required=True, help="Logical CI phase name")
    parser.add_argument("--json", action="store_true", help="Print JSON timing record")
    parser.add_argument("cmd", nargs=argparse.REMAINDER, help="Command to execute (after --)")
    args = parser.parse_args()

    cmd = list(args.cmd)
    if cmd and cmd[0] == "--":
        cmd = cmd[1:]
    if not cmd:
        print("ERROR: command is required after --", file=sys.stderr)
        return 2

    env_summary = os.environ.get("GITHUB_STEP_SUMMARY", "").strip()
    summary_path = Path(env_summary) if env_summary else None
    record = run_phase(args.phase, cmd, summary_path=summary_path)
    if args.json:
        print(json.dumps(record))
    return record["exit_code"]


if __name__ == "__main__":
    sys.exit(main())
