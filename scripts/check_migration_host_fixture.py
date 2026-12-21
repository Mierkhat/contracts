#!/usr/bin/env python3
"""Validate the committed migration receipt host fixture across languages.

The fixture is a Soroban host observation, not a signed ledger transaction. This
check decodes its profile, intent and receipt XDR vectors with the declared
migration types, recomputes the receipt hashes, compares every exact quantity
with the committed expectation, verifies the parallel refund vectors and
canonical asset order, and reconciles deposits, refunds and shares against the
recorded start and end balances.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(HERE))
import check_abi_shapes as abi  # noqa: E402
import check_migration_receipt as receipt_doc  # noqa: E402

FIXTURE = ROOT / "evidence/migration-host-fixture.json"
TYPES = ROOT / "migration/src/types.rs"
TOOLCHAIN = ROOT / "evidence/toolchain.json"
DOC = ROOT / "docs/MIGRATION_RECEIPT.md"
KIND = "host-generated migration receipt fixture with multiple refunds, not a signed ledger transaction"
GENERATOR = "fixtures/src/tests/migrations.rs::migration_receipt_cross_language_host_fixture"
EXECUTION = "soroban host with mocked owner authorization"


def check(condition, message):
    if not condition:
        raise ValueError(message)


def load_json(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def is_digest(value):
    return isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def int_list(value, label):
    check(isinstance(value, list) and all(type(item) is int and item >= 0 for item in value),
          f"{label}: expected a list of non-negative integers")
    return value


def sha256_hex(hex_string):
    return hashlib.sha256(bytes.fromhex(hex_string)).hexdigest()


def check_provenance(data, toolchain):
    check(data.get("kind") == KIND, "kind: does not describe the migration host fixture")
    for key in ("profile_xdr_hex", "intent_xdr_hex", "receipt_xdr_hex"):
        check(isinstance(data.get(key), str) and data[key], f"{key}: missing observed value")
    provenance = data.get("provenance")
    check(isinstance(provenance, dict), "provenance: required for every host observation")
    check(provenance.get("schema") == 1, "provenance.schema: must be 1")
    check(provenance.get("generator") == GENERATOR,
          f"provenance.generator: must be {GENERATOR}")
    used = provenance.get("toolchain") if isinstance(provenance.get("toolchain"), dict) else {}
    for field, pin in (("rustc", "guard_rust"), ("soroban_sdk", "soroban_sdk")):
        check(used.get(field) == toolchain.get(pin) and used.get(field),
              f"provenance.toolchain.{field}: {used.get(field)!r} does not match toolchain pin {pin}")
    scope = provenance.get("fixture_scope")
    check(isinstance(scope, dict), "provenance.fixture_scope: required")
    check(scope.get("execution") == EXECUTION,
          f"provenance.fixture_scope.execution: must be '{EXECUTION}'")
    check(scope.get("signed_ledger_transaction") is False,
          "provenance.fixture_scope.signed_ledger_transaction: a host observation is never signed")
    for field in ("source_assets", "destination_assets", "refund_assets"):
        check(type(scope.get(field)) is int and scope[field] > 0,
              f"provenance.fixture_scope.{field}: missing positive asset count")
    check(is_digest(scope.get("migration_wasm_sha256")),
          "provenance.fixture_scope.migration_wasm_sha256: missing or not a SHA-256 digest")


def check_fixture(data, types_source, toolchain, doc_text=None):
    check(isinstance(data, dict), "(root): record must be a JSON object")
    check_provenance(data, toolchain)
    types = abi.parse_types(types_source)
    check("MigrationReceipt" in types, "MigrationReceipt not found in migration/src/types.rs")
    fields = dict(types["MigrationReceipt"][1])
    receipt = abi.decode_vector(types, data["receipt_xdr_hex"], "MigrationReceipt", "receipt_xdr_hex")

    profile = abi.decode_vector(types, data["profile_xdr_hex"], "MigrationProfile", "profile_xdr_hex")
    intent = abi.decode_vector(types, data["intent_xdr_hex"], "MigrationIntent", "intent_xdr_hex")
    check(sha256_hex(data["profile_xdr_hex"]) == receipt["profile_hash"],
          "profile_xdr_hex: SHA-256 differs from receipt.profile_hash")
    check(sha256_hex(data["intent_xdr_hex"]) == receipt["intent_hash"],
          "intent_xdr_hex: SHA-256 differs from receipt.intent_hash")
    check(profile["destination"]["address"] == receipt["destination"],
          "profile_xdr_hex: destination differs from receipt.destination")
    check(intent["exit"]["intent_id"] == receipt["intent_id"],
          "intent_xdr_hex: intent_id differs from receipt.intent_id")
    check(intent["exit"]["owner"] == receipt["owner"] == intent["exit"]["recipient"],
          "intent_xdr_hex: owner or recipient differs from receipt.owner")
    check(intent["exit"]["profile_hash"] == receipt["profile_hash"],
          "intent_xdr_hex: profile_hash differs from receipt.profile_hash")
    check(intent["exit"]["shares"] == receipt["shares_spent"],
          "intent_xdr_hex: shares differs from receipt.shares_spent")

    numeric_fields = {
        name for name, field_type in fields.items()
        if field_type in ("i128", "u32", "u64", "Vec<i128>")
    }
    expected = data.get("expected_quantities")
    check(isinstance(expected, dict), "expected_quantities: required object")
    check(set(expected) == numeric_fields,
          f"expected_quantities: fields differ from MigrationReceipt: {sorted(set(expected) ^ numeric_fields)}")
    for name, value in expected.items():
        if fields[name] == "Vec<i128>":
            int_list(value, f"expected_quantities.{name}")
        else:
            check(type(value) is int and value >= 0,
                  f"expected_quantities.{name}: expected a non-negative integer")
        check(receipt[name] == value,
              f"expected_quantities.{name}: decoded vector has {receipt[name]!r}, expected {value!r}")

    accounting = data.get("accounting")
    check(isinstance(accounting, dict), "accounting: required object")

    def addresses(key):
        raw = accounting.get(key)
        check(isinstance(raw, str) and raw, f"accounting.{key}: missing XDR vector")
        return abi.decode_vector(types, raw, "Vec<Address>", f"accounting.{key}")

    source = addresses("source_assets_xdr_hex")
    settlement_list = addresses("settlement_asset_xdr_hex")
    check(len(settlement_list) == 1, "accounting.settlement_asset_xdr_hex: expected one address")
    settlement = settlement_list[0]
    destination_assets = addresses("destination_assets_xdr_hex")
    refund_assets = addresses("refund_assets_xdr_hex")
    check(1 <= len(source) <= 2, "accounting.source_assets_xdr_hex: expected one or two assets")
    check(1 <= len(destination_assets) <= 2,
          "accounting.destination_assets_xdr_hex: expected one or two assets")
    check(len(source) == len(set(source)), "accounting: source assets must be unique")
    check(len(destination_assets) == len(set(destination_assets)),
          "accounting: destination assets must be unique")
    check(len(refund_assets) == len(set(refund_assets)), "accounting: refund assets must be unique")
    check(profile["source"]["settlement"] == settlement,
          "profile_xdr_hex: source settlement differs from accounting settlement")
    check([route["asset"] for route in profile["source"]["assets"]] == source,
          "profile_xdr_hex: source assets differ from accounting source assets")
    check([route["asset"] for route in profile["destination_assets"]] == destination_assets,
          "profile_xdr_hex: destination assets differ from accounting destination assets")

    expected_order = list(source)
    if settlement not in expected_order:
        expected_order.append(settlement)
    for asset in destination_assets:
        if asset not in expected_order:
            expected_order.append(asset)
    check(refund_assets == expected_order,
          "accounting.refund_assets_xdr_hex: order must be source assets, settlement if absent, then destination-only assets")
    check(receipt["refund_assets"] == refund_assets,
          "receipt.refund_assets: decoded order differs from accounting refund order")
    scope = data["provenance"]["fixture_scope"]
    check(len(refund_assets) == scope["refund_assets"],
          "provenance.fixture_scope.refund_assets: differs from refund vector length")
    check(len(source) == scope["source_assets"],
          "provenance.fixture_scope.source_assets: differs from source asset count")
    check(len(destination_assets) == scope["destination_assets"],
          "provenance.fixture_scope.destination_assets: differs from destination asset count")

    withdrawn = int_list(receipt["withdrawn"], "withdrawn")
    swapped_out = int_list(receipt["swapped_out"], "swapped_out")
    converted = int_list(receipt["converted"], "converted")
    deposited = int_list(receipt["deposited"], "deposited")
    refunds = int_list(receipt["refunds"], "refunds")
    convert_inputs = int_list(accounting.get("convert_inputs"), "accounting.convert_inputs")
    check(intent["convert_inputs"] == convert_inputs,
          "intent_xdr_hex: convert_inputs differ from accounting convert_inputs")
    check(len(withdrawn) == len(swapped_out) == len(source), "source vectors must match source asset count")
    check(len(converted) == len(deposited) == len(convert_inputs) == len(destination_assets),
          "destination vectors must match destination asset count")
    check(len(refunds) == len(refund_assets), "refunds must be parallel to refund_assets")
    check(len(intent["exit"]["min_withdraw"]) == len(source),
          "intent.exit.min_withdraw must match source asset count")
    check(len(intent["exit"]["min_swap"]) == len(source),
          "intent.exit.min_swap must match source asset count")
    check(len(intent["min_deposit"]) == len(destination_assets),
          "intent.min_deposit must match destination asset count")
    check(all(amount > 0 for amount in withdrawn), "every source withdrawal must be positive")
    check(receipt["shares_spent"] > 0 and receipt["destination_shares"] > 0,
          "share quantities must be positive")
    check(receipt["received"] > 0, "received must be positive")
    check(receipt["received"] >= intent["exit"]["min_receive"],
          "received is below the signed min_receive")
    check(receipt["destination_shares"] >= intent["min_destination_shares"],
          "destination_shares is below the signed minimum")
    for index, deposited_amount in enumerate(deposited):
        check(deposited_amount >= intent["min_deposit"][index],
              f"deposited[{index}] is below the signed min_deposit")

    nonzero = [index for index, amount in enumerate(refunds) if amount > 0]
    check(len(nonzero) >= 2, "fixture must demonstrate multiple nonzero refunds")
    check(nonzero == accounting.get("nonzero_refund_indices"),
          f"accounting.nonzero_refund_indices: expected {nonzero}")

    settlement_index = source.index(settlement) if settlement in source else None
    for index, asset in enumerate(source):
        if asset == settlement:
            check(swapped_out[index] == 0, "settlement source asset is never swapped")
        else:
            check(swapped_out[index] > 0, "non-settlement source asset must produce settlement output")
    expected_received = sum(swapped_out)
    if settlement_index is not None:
        expected_received += withdrawn[settlement_index]
    check(receipt["received"] == expected_received,
          "received differs from settlement withdrawal plus swap output")
    spent = sum(convert_inputs)
    check(spent <= receipt["received"], "conversion inputs exceed received settlement")

    for index, asset in enumerate(destination_assets):
        refund_index = refund_assets.index(asset)
        if asset == settlement:
            check(convert_inputs[index] == 0 and converted[index] == 0,
                  "settlement destination asset is not converted")
        else:
            check(convert_inputs[index] > 0, "non-settlement destination conversion input must be positive")
            check(converted[index] == deposited[index] + refunds[refund_index],
                  f"conversion output of {asset} differs from deposit plus refund")
    settlement_refund = refunds[refund_assets.index(settlement)]
    settlement_deposit = deposited[destination_assets.index(settlement)] if settlement in destination_assets else 0
    check(receipt["received"] - spent == settlement_deposit + settlement_refund,
          "settlement conservation fails")

    destination_before = int_list(accounting.get("destination_asset_balances_before"),
                                  "accounting.destination_asset_balances_before")
    destination_after = int_list(accounting.get("destination_asset_balances_after"),
                                 "accounting.destination_asset_balances_after")
    check(len(destination_before) == len(destination_after) == len(destination_assets),
          "destination balance vectors must match destination asset count")
    for index, asset in enumerate(destination_assets):
        check(destination_after[index] - destination_before[index] == deposited[index],
              f"destination token delta for {asset} differs from deposited[{index}]")

    for prefix in ("owner", "guard"):
        before_key, after_key = f"{prefix}_asset_balances_before", f"{prefix}_asset_balances_after"
        before = int_list(accounting.get(before_key), f"accounting.{before_key}")
        after = int_list(accounting.get(after_key), f"accounting.{after_key}")
        check(len(before) == len(after) == len(refund_assets),
              f"accounting.{prefix} balance vectors must match refund asset count")
        for index, asset in enumerate(refund_assets):
            delta = after[index] - before[index]
            expected_delta = refunds[index] if prefix == "owner" else 0
            check(delta == expected_delta,
                  f"{prefix} token delta for {asset} is {delta}, expected {expected_delta}")

    source_before = accounting.get("source_shares_before")
    source_after = accounting.get("source_shares_after")
    destination_before_shares = accounting.get("destination_shares_before")
    destination_after_shares = accounting.get("destination_shares_after")
    for label, value in (("source_shares_before", source_before), ("source_shares_after", source_after),
                         ("destination_shares_before", destination_before_shares),
                         ("destination_shares_after", destination_after_shares)):
        check(type(value) is int and value >= 0, f"accounting.{label}: expected a non-negative integer")
    check(source_before - source_after == receipt["shares_spent"],
          "source share balance delta differs from shares_spent")
    check(destination_after_shares - destination_before_shares == receipt["destination_shares"],
          "destination share balance delta differs from destination_shares")

    for name in ("intent_id", "intent_hash", "profile_hash"):
        check(re.fullmatch(r"[0-9a-f]{64}", receipt[name]) is not None,
              f"receipt.{name}: expected 32 bytes")
    check(receipt["owner"] != receipt["destination"], "owner and destination must differ")

    if doc_text is not None:
        receipt_doc.verify(doc_text, types_source)
        for name in fields:
            check(name in doc_text, f"docs/MIGRATION_RECEIPT.md is missing field {name}")
        for asset in refund_assets:
            check(asset in doc_text, f"docs/MIGRATION_RECEIPT.md is missing refund asset {asset}")
        for index in nonzero:
            amount = refunds[index]
            check(f"{amount:,}" in doc_text,
                  f"docs/MIGRATION_RECEIPT.md is missing refund amount {amount:,}")
    return receipt


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--file", type=Path, default=FIXTURE, help="Migration host fixture")
    parser.add_argument("--types", type=Path, default=TYPES, help="Migration type declarations")
    parser.add_argument("--toolchain", type=Path, default=TOOLCHAIN, help="Pinned toolchain record")
    parser.add_argument("--doc", type=Path, default=DOC, help="Migration receipt reference")
    args = parser.parse_args(argv)
    check_fixture(load_json(args.file), args.types.read_text(encoding="utf-8"),
                  load_json(args.toolchain), args.doc.read_text(encoding="utf-8"))
    print("PASS: migration receipt vector, refund ordering and host balance deltas agree")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        sys.exit(f"FAIL: {error}")
