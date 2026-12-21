#!/usr/bin/env python3
"""Fail on unreviewed ABI drift between the guard and migration contract types.

Both executables expose independently compiled `#[contracttype]` / `#[contracterror]`
definitions that clients encode against. Shared definitions must stay identical in
field names, field types, field order and error codes. Intentional differences are
listed below; anything else fails. The check also decodes the committed public XDR
vectors in evidence/host-fixture.json and evidence/migration-host-fixture.json and
compares their map keys and value kinds with the declared guard and migration
types.
"""
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]

# Reviewed differences. Changing any of these is a contract-surface change that
# must be recorded separately, not absorbed by editing this file silently.
GUARD_ONLY_TYPES = {"ExitReceipt"}
MIGRATION_ONLY_TYPES = {"MigrationReceipt", "MigrationProfile", "MigrationIntent"}
MIGRATION_EXTRA_ERRORS = {"DepositMismatch": 1016}
# MigrationReceipt reuses these ExitReceipt fields; their types must agree.
RECEIPT_SHARED_FIELDS = (
    "intent_id", "intent_hash", "profile_hash", "owner", "shares_spent",
    "received", "withdrawn", "swapped_out", "ledger", "timestamp",
)
# Public vector names mapped to the declared type each one encodes.
VECTORS = {"profile_xdr_hex": "RouteProfile", "intent_xdr_hex": "ExitIntent", "receipt_xdr_hex": "ExitReceipt"}
MIGRATION_VECTORS = {
    "profile_xdr_hex": "MigrationProfile",
    "intent_xdr_hex": "MigrationIntent",
    "receipt_xdr_hex": "MigrationReceipt",
}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def parse_types(source):
    """Return {name: ("struct", [(field, type)]) | ("error", {variant: code}) | ("enum", [variant])}."""
    source = re.sub(r"//[^\n]*", "", source)
    found = {}
    pattern = re.compile(r"#\[(contracttype|contracterror)\]((?:\s*#\[[^\]]*\])*)\s*pub\s+(struct|enum)\s+(\w+)\s*\{(.*?)\n\}", re.S)
    for attribute, _, kind, name, body in pattern.findall(source):
        check(name not in found, f"Duplicate type {name}")
        body = " ".join(body.split())
        if kind == "struct":
            fields = []
            for match in re.finditer(r"pub\s+(\w+)\s*:\s*(.+?)\s*(?:,\s*(?=pub\s)|,?\s*$)", body):
                fields.append((match[1], re.sub(r"\s+", "", match[2])))
            check(fields, f"No fields parsed for {name}")
            found[name] = ("struct", fields)
        elif attribute == "contracterror":
            codes = {m[1]: int(m[2]) for m in re.finditer(r"(\w+)\s*=\s*(\d+)", body)}
            check(codes, f"No error codes parsed for {name}")
            found[name] = ("error", codes)
        else:
            found[name] = ("enum", [re.sub(r"\s+", "", v) for v in re.findall(r"\w+(?:\([^)]*\))?", body)])
    return found


def compare_shapes(guard, migration):
    """Return nothing; raise ValueError on any unreviewed difference."""
    check(set(guard) - set(migration) == GUARD_ONLY_TYPES, f"Unreviewed guard-only types: {sorted(set(guard) - set(migration) - GUARD_ONLY_TYPES)}")
    check(set(migration) - set(guard) == MIGRATION_ONLY_TYPES, f"Unreviewed migration-only types: {sorted(set(migration) - set(guard) - MIGRATION_ONLY_TYPES)}")
    for name in sorted(set(guard) & set(migration)):
        g, m = guard[name], migration[name]
        if name == "Error":
            check(g[0] == m[0] == "error", "Error must be a contract error in both specs")
            check(len(set(g[1].values())) == len(g[1]) and len(set(m[1].values())) == len(m[1]), "Duplicate error code")
            extra = {k: v for k, v in m[1].items() if k not in g[1]}
            check(extra == MIGRATION_EXTRA_ERRORS, f"Unreviewed migration error codes: {extra}")
            changed = {k for k in g[1] if m[1].get(k) != g[1][k]}
            check(not changed, f"Shared error codes changed or removed: {sorted(changed)}")
            continue
        check(g == m, f"ABI drift in shared type {name}: guard={g[1]} migration={m[1]}")
    exit_fields = dict(guard["ExitReceipt"][1])
    receipt_fields = dict(migration["MigrationReceipt"][1])
    for field in RECEIPT_SHARED_FIELDS:
        check(field in exit_fields and field in receipt_fields, f"Receipt field {field} missing")
        check(exit_fields[field] == receipt_fields[field], f"Receipt field {field} type differs: {exit_fields[field]} vs {receipt_fields[field]}")
    check(set(exit_fields) == set(RECEIPT_SHARED_FIELDS), "ExitReceipt gained or lost an unreviewed field")


# Minimal XDR ScVal decoder, enough for the committed vectors.
SCV_BOOL, SCV_VOID, SCV_U32, SCV_I32, SCV_U64, SCV_I64 = 0, 1, 3, 4, 5, 6
SCV_I128, SCV_BYTES, SCV_STRING, SCV_SYMBOL, SCV_VEC, SCV_MAP, SCV_ADDRESS = 10, 13, 14, 15, 16, 17, 18
SCALAR_KINDS = {"u32": SCV_U32, "i32": SCV_I32, "u64": SCV_U64, "i64": SCV_I64,
                "i128": SCV_I128, "Address": SCV_ADDRESS, "String": SCV_STRING}


class Reader:
    def __init__(self, data):
        self.data, self.pos = data, 0

    def take(self, n):
        check(self.pos + n <= len(self.data), "Truncated XDR")
        chunk = self.data[self.pos:self.pos + n]
        self.pos += n
        return chunk

    def u32(self):
        return int.from_bytes(self.take(4), "big")

    def opaque(self):
        n = self.u32()
        value = self.take(n)
        self.take((-n) % 4)
        return value

    def value(self):
        kind = self.u32()
        if kind == SCV_BOOL:
            encoded = self.u32()
            check(encoded in (0, 1), "Non-boolean bool payload")
            return kind, bool(encoded)
        if kind == SCV_VOID:
            return kind, None
        if kind == SCV_U32:
            return kind, self.u32()
        if kind == SCV_I32:
            return kind, int.from_bytes(self.take(4), "big", signed=True)
        if kind == SCV_U64:
            return kind, int.from_bytes(self.take(8), "big")
        if kind == SCV_I64:
            return kind, int.from_bytes(self.take(8), "big", signed=True)
        elif kind == SCV_I128:
            return kind, int.from_bytes(self.take(16), "big", signed=True)
        elif kind in (SCV_BYTES, SCV_STRING, SCV_SYMBOL):
            payload = self.opaque()
            return kind, payload.decode() if kind in (SCV_STRING, SCV_SYMBOL) else payload
        elif kind == SCV_VEC:
            check(self.u32() == 1, "Absent vec")
            return kind, [self.value() for _ in range(self.u32())]
        elif kind == SCV_MAP:
            check(self.u32() == 1, "Absent map")
            return kind, [(self.value(), self.value()) for _ in range(self.u32())]
        elif kind == SCV_ADDRESS:
            address_type = self.u32()
            check(address_type in (0, 1), "Unsupported address type in vector")
            if address_type == 0:
                check(self.u32() == 0, "Unsupported account key type")
            key = self.take(32).hex()
            return kind, ("contract:" if address_type == 1 else "account:") + key
        else:
            raise ValueError(f"Unsupported ScVal kind {kind}")
        return kind, None


def check_value(types, type_name, value, path):
    """Match a decoded value to a declared Rust type, recursing through structs and Vecs."""
    kind, payload = value
    vec = re.fullmatch(r"Vec<(.+)>", type_name)
    if vec:
        check(kind == SCV_VEC, f"{path}: expected Vec")
        for index, item in enumerate(payload):
            check_value(types, vec[1], item, f"{path}[{index}]")
    elif type_name.startswith("BytesN<"):
        match = re.fullmatch(r"BytesN<(\d+)>", type_name)
        check(match is not None, f"{path}: unsupported fixed bytes type {type_name}")
        check(kind == SCV_BYTES and len(payload) == int(match[1]),
              f"{path}: expected {type_name}")
    elif type_name == "bool":
        check(kind == SCV_BOOL, f"{path}: expected bool")
    elif type_name in SCALAR_KINDS:
        check(kind == SCALAR_KINDS[type_name], f"{path}: expected {type_name}")
    else:
        check(type_name in types and types[type_name][0] == "struct", f"{path}: undeclared type {type_name}")
        check(kind == SCV_MAP, f"{path}: expected struct map")
        keys = [k[1] for k, _ in payload]
        fields = types[type_name][1]
        check(all(key[0] == SCV_SYMBOL for key, _ in payload),
              f"{path}: struct keys must be symbols")
        check(keys == sorted(keys), f"{path}: struct keys are not in canonical order")
        check(sorted(keys) == sorted(name for name, _ in fields), f"{path}: field set differs from {type_name}: {keys}")
        decoded = {k[1]: v for k, v in payload}
        for name, field_type in fields:
            check_value(types, field_type, decoded[name], f"{path}.{name}")


def decode_typed(types, type_name, value):
    """Decode a checked value into exact Python JSON values."""
    kind, payload = value
    vec = re.fullmatch(r"Vec<(.+)>", type_name)
    if vec:
        return [decode_typed(types, vec[1], item) for item in payload]
    if type_name.startswith("BytesN<"):
        return payload.hex()
    if type_name in SCALAR_KINDS or type_name == "bool":
        return payload
    check(type_name in types and types[type_name][0] == "struct", f"undeclared type {type_name}")
    fields = dict(types[type_name][1])
    return {name[1]: decode_typed(types, fields[name[1]], value) for name, value in payload}


def decode_vector(types, hex_string, type_name, label=None):
    name = label or type_name
    reader = Reader(bytes.fromhex(hex_string))
    value = reader.value()
    check_value(types, type_name, value, name)
    check(reader.pos == len(reader.data), f"{name}: trailing bytes")
    return decode_typed(types, type_name, value)


def check_vectors(types, vectors, mapping=None):
    decoded = {}
    for key, type_name in (mapping or VECTORS).items():
        check(key in vectors, f"Public vector {key} missing")
        decoded[key] = decode_vector(types, vectors[key], type_name, key)
    return decoded


def main():
    guard = parse_types((ROOT / "guard/src/types.rs").read_text())
    migration = parse_types((ROOT / "migration/src/types.rs").read_text())
    compare_shapes(guard, migration)
    check_vectors(guard, json.loads((ROOT / "evidence/host-fixture.json").read_text()))
    check_vectors(
        migration,
        json.loads((ROOT / "evidence/migration-host-fixture.json").read_text()),
        MIGRATION_VECTORS,
    )
    print(f"PASS: {len(set(guard) & set(migration))} shared ABI types identical, reviewed differences only, guard and migration vectors match")


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        sys.exit(f"FAIL: {error}")
