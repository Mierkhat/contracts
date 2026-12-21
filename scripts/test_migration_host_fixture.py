import copy
import importlib.util
import json
from pathlib import Path
import re
import struct
import unittest


def _load(name, filename):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(filename))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


mod = _load("migration_host_fixture", "check_migration_host_fixture.py")
abi = mod.abi
BASE = json.loads(mod.FIXTURE.read_text(encoding="utf-8"))
TYPES_SOURCE = mod.TYPES.read_text(encoding="utf-8")
TOOLCHAIN = json.loads(mod.TOOLCHAIN.read_text(encoding="utf-8"))
DOC = mod.DOC.read_text(encoding="utf-8")
TYPES = abi.parse_types(TYPES_SOURCE)
ADDRESS_KEYS = (
    "source_assets_xdr_hex",
    "settlement_asset_xdr_hex",
    "destination_assets_xdr_hex",
    "refund_assets_xdr_hex",
)


def u32(value):
    return struct.pack(">I", value)


def opaque(raw):
    return u32(len(raw)) + raw + b"\0" * (-len(raw) % 4)


def encode(type_name, value):
    vec = re.fullmatch(r"Vec<(.+)>", type_name)
    if vec:
        items = [encode(vec[1], item) for item in value]
        return u32(abi.SCV_VEC) + u32(1) + u32(len(items)) + b"".join(items)
    if type_name.startswith("BytesN<"):
        match = re.fullmatch(r"BytesN<(\d+)>", type_name)
        raw = bytes.fromhex(value)
        if len(raw) != int(match[1]):
            raise ValueError(f"{type_name}: wrong byte length")
        return u32(abi.SCV_BYTES) + opaque(raw)
    if type_name == "bool":
        return u32(abi.SCV_BOOL) + u32(1 if value else 0)
    if type_name == "u32":
        return u32(abi.SCV_U32) + u32(value)
    if type_name == "i32":
        return u32(abi.SCV_I32) + struct.pack(">i", value)
    if type_name == "u64":
        return u32(abi.SCV_U64) + struct.pack(">Q", value)
    if type_name == "i64":
        return u32(abi.SCV_I64) + struct.pack(">q", value)
    if type_name == "i128":
        return u32(abi.SCV_I128) + int(value).to_bytes(16, "big", signed=True)
    if type_name == "Address":
        prefix, _, key = value.partition(":")
        raw = bytes.fromhex(key)
        if prefix == "contract":
            return u32(abi.SCV_ADDRESS) + u32(1) + raw
        if prefix == "account":
            return u32(abi.SCV_ADDRESS) + u32(0) + u32(0) + raw
        raise ValueError(f"{type_name}: unsupported address {value}")
    if type_name == "String":
        return u32(abi.SCV_STRING) + opaque(value.encode("utf-8"))
    fields = dict(TYPES[type_name][1])
    entries = b"".join(
        u32(abi.SCV_SYMBOL) + opaque(name.encode("ascii")) + encode(fields[name], value[name])
        for name in sorted(fields)
    )
    return u32(abi.SCV_MAP) + u32(1) + u32(len(fields)) + entries


def encoded(type_name, value):
    return encode(type_name, value).hex()


def decoded_vector(data, key, type_name="Vec<Address>"):
    return abi.decode_vector(TYPES, data["accounting"][key], type_name)


def receipt_of(data):
    return abi.decode_vector(TYPES, data["receipt_xdr_hex"], "MigrationReceipt")


def intent_of(data):
    return abi.decode_vector(TYPES, data["intent_xdr_hex"], "MigrationIntent")


def expected_quantities(receipt):
    return {
        "converted": receipt["converted"],
        "deposited": receipt["deposited"],
        "destination_shares": receipt["destination_shares"],
        "received": receipt["received"],
        "refunds": receipt["refunds"],
        "shares_spent": receipt["shares_spent"],
        "swapped_out": receipt["swapped_out"],
        "withdrawn": receipt["withdrawn"],
        "ledger": receipt["ledger"],
        "timestamp": receipt["timestamp"],
    }


def put_receipt(data, receipt):
    data["receipt_xdr_hex"] = encoded("MigrationReceipt", receipt)
    data["expected_quantities"] = expected_quantities(receipt)


def put_intent(data, intent, receipt=None):
    data["intent_xdr_hex"] = encoded("MigrationIntent", intent)
    if receipt is None:
        return
    receipt["intent_hash"] = mod.sha256_hex(data["intent_xdr_hex"])
    put_receipt(data, receipt)


class MigrationHostFixtureTests(unittest.TestCase):
    def mutated(self):
        return copy.deepcopy(BASE)

    def fails(self, data, text, doc=DOC):
        with self.assertRaises(ValueError) as caught:
            mod.check_fixture(data, TYPES_SOURCE, TOOLCHAIN, doc)
        self.assertIn(text, str(caught.exception))

    def test_committed_fixture_reconciles(self):
        mod.check_fixture(BASE, TYPES_SOURCE, TOOLCHAIN, DOC)
        receipt = receipt_of(BASE)
        self.assertEqual(receipt["refund_assets"], decoded_vector(BASE, "refund_assets_xdr_hex"))
        self.assertEqual(receipt["refunds"], [300586866, 0, 492054606])
        self.assertEqual(BASE["accounting"]["nonzero_refund_indices"], [0, 2])

    def test_python_encoder_round_trips_every_committed_vector(self):
        for key, type_name in abi.MIGRATION_VECTORS.items():
            with self.subTest(key):
                decoded = abi.decode_vector(TYPES, BASE[key], type_name)
                self.assertEqual(encoded(type_name, decoded), BASE[key])
        for key in ADDRESS_KEYS:
            with self.subTest(key):
                decoded = decoded_vector(self.mutated(), key)
                self.assertEqual(encoded("Vec<Address>", decoded), BASE["accounting"][key])

    def test_changed_quantities_fail(self):
        for field, value in (
            ("converted", [401184061, 100597194]),
            ("deposited", [100597195, 100597194]),
            ("destination_shares", 201194389),
            ("received", 992054607),
            ("refunds", [300586867, 0, 492054606]),
            ("shares_spent", 1000000001),
            ("swapped_out", [496027304, 496027303]),
            ("withdrawn", [500000001, 500000000]),
        ):
            with self.subTest(field):
                data = self.mutated()
                data["expected_quantities"][field] = value
                self.fails(data, "decoded vector has")

    def test_swapped_refunds_and_refund_order_fail(self):
        data = self.mutated()
        assets = decoded_vector(data, "refund_assets_xdr_hex")
        data["accounting"]["refund_assets_xdr_hex"] = encoded(
            "Vec<Address>", [assets[0], assets[2], assets[1]]
        )
        self.fails(data, "order must be source assets")

        data = self.mutated()
        data["accounting"]["nonzero_refund_indices"] = [2, 0]
        self.fails(data, "nonzero_refund_indices")

        data = self.mutated()
        receipt = receipt_of(data)
        receipt["refunds"] = [receipt["refunds"][2], 0, receipt["refunds"][0]]
        put_receipt(data, receipt)
        self.fails(data, "conversion output")

        data = self.mutated()
        receipt = receipt_of(data)
        assets = receipt["refund_assets"]
        receipt["refund_assets"] = [assets[0], assets[2], assets[1]]
        receipt["refunds"] = [receipt["refunds"][0], receipt["refunds"][2], receipt["refunds"][1]]
        put_receipt(data, receipt)
        self.fails(data, "decoded order differs")

    def test_broken_balance_deltas_and_conservation_fail(self):
        cases = (
            ("destination_asset_balances_after", 0, 1, "destination token delta"),
            ("owner_asset_balances_after", 0, 1, "owner token delta"),
            ("guard_asset_balances_after", 1, 1, "guard token delta"),
            ("convert_inputs", 0, 1, "convert_inputs differ"),
        )
        for field, index, delta, message in cases:
            with self.subTest(field):
                data = self.mutated()
                data["accounting"][field][index] += delta
                self.fails(data, message)

        data = self.mutated()
        data["accounting"]["source_shares_after"] -= 1
        self.fails(data, "source share balance delta")

        data = self.mutated()
        data["accounting"]["destination_shares_after"] += 1
        self.fails(data, "destination share balance delta")

        data = self.mutated()
        receipt = receipt_of(data)
        receipt["refunds"][2] += 1
        put_receipt(data, receipt)
        data["accounting"]["owner_asset_balances_after"][2] += 1
        self.fails(data, "settlement conservation fails")

    def test_signed_minima_vector_lengths_and_parallel_refunds_fail(self):
        for field, value, message in (
            ("exit.min_receive", 992054607, "below the signed min_receive"),
            ("min_destination_shares", 201194389, "below the signed minimum"),
            ("min_deposit", [100597195, 1], "below the signed min_deposit"),
        ):
            with self.subTest(field):
                data = self.mutated()
                intent = intent_of(data)
                receipt = receipt_of(data)
                target = intent["exit"] if field.startswith("exit.") else intent
                target[field.split(".")[-1]] = value
                put_intent(data, intent, receipt)
                self.fails(data, message)

        data = self.mutated()
        intent = intent_of(data)
        intent["min_deposit"] = [1]
        put_intent(data, intent, receipt_of(data))
        self.fails(data, "intent.min_deposit must match destination asset count")

        data = self.mutated()
        receipt = receipt_of(data)
        receipt["refunds"] = receipt["refunds"][:2]
        put_receipt(data, receipt)
        self.fails(data, "refunds must be parallel")

    def test_invalid_provenance_and_cross_vector_linkage_fail(self):
        provenance_cases = (
            ("schema", 0, "provenance.schema"),
            ("generator", "hand written", "provenance.generator"),
            ("toolchain", {"rustc": "1.0.0", "soroban_sdk": "29.0.1"}, "provenance.toolchain.rustc"),
            ("execution", "testnet", "provenance.fixture_scope.execution"),
            ("signed_ledger_transaction", True, "signed_ledger_transaction"),
            ("source_assets", 0, "provenance.fixture_scope.source_assets"),
            ("destination_assets", 0, "provenance.fixture_scope.destination_assets"),
            ("refund_assets", 0, "provenance.fixture_scope.refund_assets"),
            ("migration_wasm_sha256", "1234", "migration_wasm_sha256"),
        )
        for field, value, message in provenance_cases:
            with self.subTest(field):
                data = self.mutated()
                target = data["provenance"]["fixture_scope"] if field in (
                    "execution", "signed_ledger_transaction", "source_assets",
                    "destination_assets", "refund_assets", "migration_wasm_sha256",
                ) else data["provenance"]
                if field == "toolchain":
                    target["toolchain"] = value
                else:
                    target[field] = value
                self.fails(data, message)

        data = self.mutated()
        data["kind"] = "signed transaction"
        self.fails(data, "kind:")

        data = self.mutated()
        del data["expected_quantities"]["converted"]
        self.fails(data, "expected_quantities: fields differ")

        data = self.mutated()
        receipt = receipt_of(data)
        receipt["profile_hash"] = "00" * 32
        put_receipt(data, receipt)
        self.fails(data, "profile_hash")

        data = self.mutated()
        receipt = receipt_of(data)
        receipt["intent_hash"] = "00" * 32
        put_receipt(data, receipt)
        self.fails(data, "intent_hash")

        data = self.mutated()
        receipt = receipt_of(data)
        receipt["destination"] = "contract:" + "11" * 32
        put_receipt(data, receipt)
        self.fails(data, "destination differs")

        data = self.mutated()
        intent = intent_of(data)
        intent["exit"]["recipient"] = "contract:" + "22" * 32
        put_intent(data, intent, receipt_of(data))
        self.fails(data, "owner or recipient")

    def test_fewer_than_two_nonzero_refunds_fails(self):
        data = self.mutated()
        receipt = receipt_of(data)
        receipt["received"] = 500000000
        receipt["swapped_out"] = [250000000, 250000000]
        receipt["refunds"] = [300586866, 0, 0]
        put_receipt(data, receipt)
        data["accounting"]["owner_asset_balances_after"] = [
            880300586866,
            880000000000,
            800000000000,
        ]
        data["accounting"]["nonzero_refund_indices"] = [0]
        self.fails(data, "multiple nonzero refunds")

    def test_missing_documentation_fails(self):
        self.fails(
            BASE,
            "missing from the reference sheet",
            doc=DOC.replace("| `converted` | `Vec<i128>` |", "| `converted_other` | `Vec<i128>` |"),
        )
        self.fails(
            BASE,
            "missing refund asset",
            doc=DOC.replace("contract:692c360a04a982db02db346a106cbf008ad9e058c384bdaaf77bc0c48799b3a4", "contract:00"),
        )
        self.fails(
            BASE,
            "missing refund amount",
            doc=DOC.replace("300,586,866", "300586866"),
        )
        self.fails(
            BASE,
            "Reference sheet must mention unit",
            doc=DOC.replace("unit", "").replace("Unit", ""),
        )

    def test_generator_source_matches_validated_metadata(self):
        source = (mod.ROOT / "fixtures/src/tests/migrations.rs").read_text(encoding="utf-8")
        path, function = mod.GENERATOR.split("::")
        self.assertEqual(path, "fixtures/src/tests/migrations.rs")
        self.assertIn(f"fn {function}()", source)
        self.assertIn(mod.GENERATOR, source)
        self.assertIn(mod.EXECUTION, source)
        self.assertIn(mod.KIND, source)


if __name__ == "__main__":
    unittest.main()
