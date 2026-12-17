#!/usr/bin/env python3
"""Dry-run validator for public fixture asset, share, and contract identities.

Reads evidence/testnet-fixture.json (or a custom file) and reports mismatches
without performing any network requests, funding, or transaction submission.
"""

import argparse
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_FIXTURE_PATH = ROOT / "evidence" / "testnet-fixture.json"


def check_fixture_identities(data: dict) -> dict:
    """Inspect expected public token/share/contract identifiers and return mismatches."""
    mismatches: list[str] = []
    if not isinstance(data, dict):
        return {
            "ok": False,
            "expected": {},
            "mismatches": ["Fixture root JSON must be an object."],
        }

    bundle = data.get("bundle")
    if not isinstance(bundle, dict):
        return {
            "ok": False,
            "expected": {},
            "mismatches": ["Missing or invalid 'bundle' object."],
        }

    guard_addr = bundle.get("guard")
    profile = bundle.get("profile") if isinstance(bundle.get("profile"), dict) else {}
    vault_addr = (profile.get("vault") or {}).get("address") if isinstance(profile.get("vault"), dict) else None
    settlement_addr = profile.get("settlement")
    share_decimals = bundle.get("shareDecimals")
    bundle_assets = profile.get("assets")
    tokens = bundle.get("tokens")

    if not isinstance(guard_addr, str) or not guard_addr:
        mismatches.append("Missing bundle.guard.")
    if not isinstance(vault_addr, str) or not vault_addr:
        mismatches.append("Missing bundle.profile.vault.address.")
    if not isinstance(settlement_addr, str) or not settlement_addr:
        mismatches.append("Missing bundle.profile.settlement.")
    if not isinstance(share_decimals, int) or share_decimals <= 0:
        mismatches.append(f"Invalid bundle.shareDecimals: {share_decimals!r}.")
    if not isinstance(bundle_assets, list) or len(bundle_assets) == 0:
        mismatches.append("bundle.profile.assets must be a non-empty list.")
        bundle_assets = []
    if not isinstance(tokens, list) or len(tokens) == 0:
        mismatches.append("bundle.tokens must be a non-empty list.")
        tokens = []

    token_by_addr: dict[str, dict] = {}
    for idx, tok in enumerate(tokens):
        if not isinstance(tok, dict):
            mismatches.append(f"bundle.tokens[{idx}] must be an object.")
            continue
        addr = tok.get("address")
        sym = tok.get("symbol")
        dec = tok.get("decimals")
        if not isinstance(addr, str) or not addr:
            mismatches.append(f"bundle.tokens[{idx}] is missing 'address'.")
            continue
        if addr in token_by_addr:
            mismatches.append(f"Duplicate token address in bundle.tokens: {addr}.")
        if not isinstance(sym, str) or not sym:
            mismatches.append(f"Token {addr} is missing 'symbol'.")
        if not isinstance(dec, int) or dec < 0:
            mismatches.append(f"Token {addr} has invalid 'decimals': {dec!r}.")
        token_by_addr[addr] = tok

    asset_addrs: list[str] = []
    for idx, item in enumerate(bundle_assets):
        if not isinstance(item, dict):
            mismatches.append(f"bundle.assets[{idx}] must be an object.")
            continue
        addr = item.get("asset")
        if not isinstance(addr, str) or not addr:
            mismatches.append(f"bundle.assets[{idx}] is missing 'asset'.")
            continue
        asset_addrs.append(addr)
        if addr not in token_by_addr:
            mismatches.append(f"bundle.profile.assets[{idx}] ({addr}) is not listed in bundle.tokens.")

    if isinstance(settlement_addr, str) and settlement_addr and settlement_addr not in token_by_addr:
        mismatches.append(f"bundle.profile.settlement ({settlement_addr}) is not listed in bundle.tokens.")

    auth_fixture = data.get("authFixture")
    intent = auth_fixture.get("intent") if isinstance(auth_fixture, dict) else None
    if not isinstance(intent, dict):
        mismatches.append("Missing or invalid 'authFixture.intent' object.")
    else:
        if guard_addr and intent.get("guard") != guard_addr:
            mismatches.append(
                f"authFixture.intent.guard ({intent.get('guard')}) != bundle.guard ({guard_addr})."
            )
        if data.get("owner") and intent.get("owner") != data.get("owner"):
            mismatches.append(
                f"authFixture.intent.owner ({intent.get('owner')}) != top-level owner ({data.get('owner')})."
            )

    receipt_outer = data.get("receipt")
    receipt_inner = receipt_outer.get("receipt") if isinstance(receipt_outer, dict) else None
    if isinstance(receipt_inner, dict) and isinstance(intent, dict):
        if receipt_inner.get("intentId") != intent.get("intent_id"):
            mismatches.append(
                f"receipt.receipt.intentId ({receipt_inner.get('intentId')}) != authFixture.intent.intent_id ({intent.get('intent_id')})."
            )
        if receipt_inner.get("profileHash") != intent.get("profile_hash"):
            mismatches.append(
                f"receipt.receipt.profileHash ({receipt_inner.get('profileHash')}) != authFixture.intent.profile_hash ({intent.get('profile_hash')})."
            )

    return {
        "ok": len(mismatches) == 0,
        "dryRun": True,
        "expected": {
            "network": data.get("network"),
            "vault": vault_addr,
            "guard": guard_addr,
            "settlement": settlement_addr,
            "shareDecimals": share_decimals,
            "assets": asset_addrs,
            "tokens": [
                {"symbol": t.get("symbol"), "address": t.get("address"), "decimals": t.get("decimals")}
                for t in tokens
                if isinstance(t, dict)
            ],
        },
        "mismatches": mismatches,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture", type=Path, default=DEFAULT_FIXTURE_PATH, help="Path to fixture JSON")
    parser.add_argument("--json", action="store_true", help="Emit JSON report")
    args = parser.parse_args()

    data = json.loads(args.fixture.read_text(encoding="utf-8"))
    report = check_fixture_identities(data)

    if args.json:
        print(json.dumps(report, indent=2))
    else:
        exp = report["expected"]
        print(f"Dry-run fixture identity check ({args.fixture}):")
        print(f"  Network:        {exp.get('network')}")
        print(f"  Vault:          {exp.get('vault')}")
        print(f"  Guard:          {exp.get('guard')}")
        print(f"  Settlement:     {exp.get('settlement')}")
        print(f"  Share decimals: {exp.get('shareDecimals')}")
        for tok in exp.get("tokens", []):
            print(f"  Token {tok.get('symbol')}: {tok.get('address')} (decimals={tok.get('decimals')})")
        if report["mismatches"]:
            print("MISMATCHES DETECTED:")
            for item in report["mismatches"]:
                print(f"  - {item}")
        else:
            print("PASS: all public token, share, and contract identifiers match.")

    return 0 if report["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
