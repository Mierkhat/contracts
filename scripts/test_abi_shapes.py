import importlib.util
import json
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("abi_shapes", Path(__file__).with_name("check_abi_shapes.py"))
abi = importlib.util.module_from_spec(spec)
spec.loader.exec_module(abi)
ROOT = abi.ROOT
GUARD = (ROOT / "guard/src/types.rs").read_text()
MIGRATION = (ROOT / "migration/src/types.rs").read_text()
MIGRATION_VECTORS = json.loads((ROOT / "evidence/migration-host-fixture.json").read_text())


def shapes(guard=GUARD, migration=MIGRATION):
    return abi.parse_types(guard), abi.parse_types(migration)


class SourceShapeTests(unittest.TestCase):
    def test_committed_sources_agree(self):
        abi.compare_shapes(*shapes())

    def test_parser_reads_expected_definitions(self):
        guard, migration = shapes()
        self.assertEqual(guard["Key"][1], ["Profile", "Digest", "Used(Address,BytesN<32>)"])
        self.assertIn(("min_withdraw", "Vec<i128>"), guard["ExitIntent"][1])
        self.assertEqual(migration["Error"][1]["DepositMismatch"], 1016)

    def assert_drift(self, guard=GUARD, migration=MIGRATION, text=""):
        with self.assertRaises(ValueError) as caught:
            abi.compare_shapes(*shapes(guard, migration))
        self.assertIn(text, str(caught.exception))

    def test_field_type_change_fails(self):
        self.assert_drift(migration=MIGRATION.replace("pub shares: i128", "pub shares: u64"), text="ExitIntent")

    def test_field_reorder_fails(self):
        a, b = "    pub min_withdraw: Vec<i128>,\n", "    pub min_swap: Vec<i128>,\n"
        self.assertIn(a + b, MIGRATION)
        self.assert_drift(migration=MIGRATION.replace(a + b, b + a), text="ExitIntent")

    def test_added_or_removed_field_fails(self):
        self.assert_drift(guard=GUARD.replace("    pub max_ledgers: u32,\n", ""), text="RouteProfile")
        self.assert_drift(migration=MIGRATION.replace("    pub max_ledgers: u32,\n", "    pub max_ledgers: u32,\n    pub extra: u32,\n"), text="RouteProfile")

    def test_error_code_change_or_extra_error_fails(self):
        self.assert_drift(migration=MIGRATION.replace("Expired = 1003", "Expired = 1103"), text="Shared error codes")
        self.assert_drift(migration=MIGRATION.replace("DepositMismatch = 1016,", "DepositMismatch = 1016,\n    Surprise = 1017,"), text="Unreviewed migration error codes")
        self.assert_drift(migration=MIGRATION.replace("    DepositMismatch = 1016,\n", ""), text="Unreviewed migration error codes")

    def test_new_or_renamed_type_fails(self):
        extra = "#[contracttype]\n#[derive(Clone)]\npub struct Fresh {\n    pub a: u32,\n}\n"
        self.assert_drift(migration=MIGRATION + extra, text="migration-only")
        self.assert_drift(guard=GUARD + extra, text="guard-only")

    def test_receipt_shared_field_type_must_agree(self):
        self.assert_drift(migration=MIGRATION.replace("pub shares_spent: i128", "pub shares_spent: u64"), text="shares_spent")

    def test_enum_payload_change_fails(self):
        self.assert_drift(migration=MIGRATION.replace("Used(Address, BytesN<32>)", "Used(Address, BytesN<16>)"), text="Key")


class VectorTests(unittest.TestCase):
    vectors = json.loads((ROOT / "evidence/host-fixture.json").read_text())

    @staticmethod
    def _scval(kind, payload=b""):
        return (kind.to_bytes(4, "big") + payload).hex()

    def test_public_vectors_match_guard_types(self):
        abi.check_vectors(abi.parse_types(GUARD), self.vectors)

    def test_vector_with_changed_field_or_kind_fails(self):
        types = abi.parse_types(GUARD)
        renamed = dict(self.vectors, intent_xdr_hex=self.vectors["intent_xdr_hex"].replace(b"shares".hex(), b"sharez".hex()))
        self.assertNotEqual(renamed, self.vectors)
        with self.assertRaises(ValueError):
            abi.check_vectors(types, renamed)
        drifted = abi.parse_types(GUARD.replace("pub shares: i128", "pub shares: u32"))
        with self.assertRaises(ValueError):
            abi.check_vectors(drifted, self.vectors)

    def test_truncated_or_missing_vector_fails(self):
        types = abi.parse_types(GUARD)
        with self.assertRaises(ValueError):
            abi.check_vectors(types, dict(self.vectors, receipt_xdr_hex=self.vectors["receipt_xdr_hex"][:-16]))
        with self.assertRaises(ValueError):
            abi.check_vectors(types, {k: v for k, v in self.vectors.items() if k != "profile_xdr_hex"})

    def test_migration_vectors_match_migration_types(self):
        decoded = abi.check_vectors(
            abi.parse_types(MIGRATION), MIGRATION_VECTORS, abi.MIGRATION_VECTORS
        )
        profile = decoded["profile_xdr_hex"]
        intent = decoded["intent_xdr_hex"]
        receipt = decoded["receipt_xdr_hex"]
        self.assertEqual(profile["destination"]["address"], receipt["destination"])
        self.assertEqual(len(profile["destination_assets"]), 2)
        self.assertEqual(intent["exit"]["intent_id"], receipt["intent_id"])
        self.assertEqual(intent["exit"]["owner"], receipt["owner"])
        self.assertEqual(intent["exit"]["recipient"], receipt["owner"])
        self.assertEqual(receipt["refunds"], [300586866, 0, 492054606])
        self.assertEqual(receipt["converted"], [401184060, 100597194])
        self.assertEqual(receipt["destination_shares"], 201194388)

    def test_migration_vector_with_changed_field_or_kind_fails(self):
        types = abi.parse_types(MIGRATION)
        renamed = dict(
            MIGRATION_VECTORS,
            receipt_xdr_hex=MIGRATION_VECTORS["receipt_xdr_hex"].replace(
                b"destination_shares".hex(), b"destination_sharez".hex()
            ),
        )
        self.assertNotEqual(renamed, MIGRATION_VECTORS)
        with self.assertRaises(ValueError):
            abi.check_vectors(types, renamed, abi.MIGRATION_VECTORS)
        drifted = abi.parse_types(
            MIGRATION.replace("pub destination_shares: i128", "pub destination_shares: u64")
        )
        with self.assertRaises(ValueError):
            abi.check_vectors(drifted, MIGRATION_VECTORS, abi.MIGRATION_VECTORS)

    def test_migration_vector_truncated_missing_or_trailing_fails(self):
        types = abi.parse_types(MIGRATION)
        with self.assertRaises(ValueError):
            abi.check_vectors(
                types,
                dict(MIGRATION_VECTORS, receipt_xdr_hex=MIGRATION_VECTORS["receipt_xdr_hex"][:-16]),
                abi.MIGRATION_VECTORS,
            )
        with self.assertRaises(ValueError):
            abi.check_vectors(
                types,
                {k: v for k, v in MIGRATION_VECTORS.items() if k != "intent_xdr_hex"},
                abi.MIGRATION_VECTORS,
            )
        with self.assertRaises(ValueError):
            abi.check_vectors(
                types,
                dict(MIGRATION_VECTORS, profile_xdr_hex=MIGRATION_VECTORS["profile_xdr_hex"] + "00"),
                abi.MIGRATION_VECTORS,
            )

    def test_decoder_preserves_boolean_signed_and_fixed_bytes_values(self):
        self.assertEqual(abi.Reader(bytes.fromhex(self._scval(abi.SCV_BOOL, b"\0\0\0\1"))).value(), (abi.SCV_BOOL, True))
        self.assertEqual(abi.Reader(bytes.fromhex(self._scval(abi.SCV_BOOL, b"\0\0\0\0"))).value(), (abi.SCV_BOOL, False))
        with self.assertRaises(ValueError):
            abi.Reader(bytes.fromhex(self._scval(abi.SCV_BOOL, b"\0\0\0\2"))).value()
        self.assertEqual(abi.Reader(bytes.fromhex(self._scval(abi.SCV_U32, b"\0\0\0*"))).value(), (abi.SCV_U32, 42))
        self.assertEqual(abi.Reader(bytes.fromhex(self._scval(abi.SCV_I32, b"\xff\xff\xff\xff"))).value(), (abi.SCV_I32, -1))
        self.assertEqual(
            abi.Reader(bytes.fromhex(self._scval(abi.SCV_I64, b"\xff" * 8))).value(),
            (abi.SCV_I64, -1),
        )
        self.assertEqual(
            abi.Reader(bytes.fromhex(self._scval(abi.SCV_I128, b"\xff" * 16))).value(),
            (abi.SCV_I128, -1),
        )

        types = {"Packet": ("struct", [("flag", "bool"), ("payload", "BytesN<4>")])}
        packet = (
            abi.SCV_MAP,
            [
                ((abi.SCV_SYMBOL, "flag"), (abi.SCV_BOOL, True)),
                ((abi.SCV_SYMBOL, "payload"), (abi.SCV_BYTES, b"\x01\x02\x03\x04")),
            ],
        )
        decoded = abi.decode_typed(types, "Packet", packet)
        self.assertEqual(decoded, {"flag": True, "payload": "01020304"})
        abi.check_value(types, "Packet", packet, "Packet")
        bad_payload = (
            abi.SCV_MAP,
            [
                ((abi.SCV_SYMBOL, "flag"), (abi.SCV_BOOL, True)),
                ((abi.SCV_SYMBOL, "payload"), (abi.SCV_BYTES, b"\x01\x02\x03")),
            ],
        )
        with self.assertRaises(ValueError):
            abi.check_value(types, "Packet", bad_payload, "Packet")

    def test_struct_keys_must_be_symbols_and_canonical(self):
        types = {"Packet": ("struct", [("a", "u32"), ("b", "u32")])}
        good = (
            abi.SCV_MAP,
            [
                ((abi.SCV_SYMBOL, "a"), (abi.SCV_U32, 1)),
                ((abi.SCV_SYMBOL, "b"), (abi.SCV_U32, 2)),
            ],
        )
        abi.check_value(types, "Packet", good, "Packet")
        reordered = (abi.SCV_MAP, list(reversed(good[1])))
        with self.assertRaises(ValueError):
            abi.check_value(types, "Packet", reordered, "Packet")
        non_symbol = (
            abi.SCV_MAP,
            [
                ((abi.SCV_U32, 1), (abi.SCV_U32, 1)),
                ((abi.SCV_SYMBOL, "b"), (abi.SCV_U32, 2)),
            ],
        )
        with self.assertRaises(ValueError):
            abi.check_value(types, "Packet", non_symbol, "Packet")


if __name__ == "__main__":
    unittest.main()
