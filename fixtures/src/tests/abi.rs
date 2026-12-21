//! #43: the error table is a stable, published vector and it is checked against
//! the ABI that was actually built.
//!
//! The test decodes the `contractspecv0` custom section of the compiled guard and
//! migration WASM, so a renamed, renumbered or inserted `Err` value fails here
//! before it can reach a caller that decodes `Error` by number. The same ABI is
//! used to prove the exported surface is frozen: there is no upgrade entrypoint
//! and no profile setter (see docs/ERROR_CODES.md and #47).
//!
//! `MIERKHAT_WRITE_ERROR_CODES=1 cargo test -p mierkhat-fixtures guard_error_table`
//! regenerates docs/ERROR_CODES.md from the built WASM.

use soroban_sdk::xdr::{Limited, Limits, ReadXdr, ScSpecEntry};

const GUARD_WASM: &[u8] =
    include_bytes!("../../../target/wasm32v1-none/release/mierkhat_guard.wasm");
const MIGRATION_WASM: &[u8] =
    include_bytes!("../../../target/wasm32v1-none/release/mierkhat_migration.wasm");

// The exported surface is frozen. A profile is written once, in the constructor,
// and nothing in the ABI can replace it, so a new profile is always a new
// contract address rather than an upgrade of an existing one.
const GUARD_ENTRYPOINTS: [&str; 5] = [
    "__constructor",
    "execute_exit",
    "extend_life",
    "profile",
    "profile_hash",
];
const MIGRATION_ENTRYPOINTS: [&str; 5] = [
    "__constructor",
    "execute_migration",
    "extend_life",
    "profile",
    "profile_hash",
];

struct Abi {
    entrypoints: std::vec::Vec<std::string::String>,
    errors: std::vec::Vec<(u32, std::string::String)>,
}

fn leb(wasm: &[u8], mut at: usize) -> (usize, usize) {
    let mut value = 0usize;
    let mut shift = 0;
    loop {
        let byte = wasm[at];
        at += 1;
        value |= ((byte & 0x7f) as usize) << shift;
        if byte & 0x80 == 0 {
            return (value, at);
        }
        shift += 7;
    }
}

fn spec_section(wasm: &[u8]) -> &[u8] {
    assert!(wasm.len() > 8, "not a wasm module");
    assert_eq!(&wasm[0..4], b"\0asm", "not a wasm module");
    let mut at = 8usize;
    let mut found: Option<&[u8]> = None;
    while at < wasm.len() {
        let id = wasm[at];
        at += 1;
        let (size, next) = leb(wasm, at);
        at = next;
        let end = at + size;
        assert!(end <= wasm.len(), "truncated wasm section");
        if id == 0 {
            let (name_len, name_at) = leb(wasm, at);
            let name_end = name_at + name_len;
            assert!(name_end <= end, "truncated custom section name");
            if &wasm[name_at..name_end] == b"contractspecv0" {
                found = Some(&wasm[name_end..end]);
            }
        }
        at = end;
    }
    found.expect("compiled WASM has no contractspecv0 section")
}

fn abi(wasm: &[u8]) -> Abi {
    let mut payload = spec_section(wasm);
    let mut entrypoints = std::vec::Vec::new();
    let mut errors = std::vec::Vec::new();
    while !payload.is_empty() {
        let entry = {
            let mut limited = Limited::new(&mut payload, Limits::none());
            ScSpecEntry::read_xdr(&mut limited).expect("decode contractspecv0")
        };
        match entry {
            ScSpecEntry::FunctionV0(f) => entrypoints.push(f.name.0.to_utf8_string_lossy()),
            ScSpecEntry::UdtErrorEnumV0(e) => {
                assert_eq!(
                    e.name.to_utf8_string_lossy(),
                    "Error",
                    "an error enum other than `Error` changes the numeric table"
                );
                for case in e.cases.iter() {
                    errors.push((case.value, case.name.to_utf8_string_lossy()));
                }
            }
            _ => {}
        }
    }
    Abi {
        entrypoints,
        errors,
    }
}

fn sorted(mut names: std::vec::Vec<std::string::String>) -> std::vec::Vec<std::string::String> {
    names.sort();
    names
}

fn frozen(names: &[&str]) -> std::vec::Vec<std::string::String> {
    sorted(names.iter().map(|n| n.to_string()).collect())
}

fn check_error_table(abi: &Abi, contract: &str) {
    assert!(!abi.errors.is_empty(), "{contract}: empty error table");
    let mut codes = std::vec::Vec::new();
    let mut names = std::vec::Vec::new();
    for (code, name) in abi.errors.iter() {
        assert!(
            !codes.contains(code),
            "{contract}: error code {code} used twice"
        );
        assert!(
            !names.contains(name),
            "{contract}: error name {name} used twice"
        );
        codes.push(*code);
        names.push(name.clone());
    }
    // Codes are numbered from 1001 with no gaps: a caller may rely on the range.
    for (offset, code) in abi.errors.iter().enumerate() {
        assert_eq!(
            code.0,
            1001 + offset as u32,
            "{contract}: error table has a gap or an out of order entry at {offset}"
        );
    }
}

fn render(guard: &Abi, migration: &Abi) -> std::string::String {
    let mut out = std::string::String::new();
    out.push_str(PROSE);
    out.push_str("| code | guard | migration |\n");
    out.push_str("| --- | --- | --- |\n");
    let guard_names: std::vec::Vec<Option<&std::string::String>> = (0..guard.errors.len())
        .map(|i| guard.errors.get(i).map(|e| &e.1))
        .collect();
    let migration_names: std::vec::Vec<Option<&std::string::String>> = (0..migration.errors.len())
        .map(|i| migration.errors.get(i).map(|e| &e.1))
        .collect();
    let mut shared = guard_names.clone();
    for name in migration_names.iter() {
        if !shared.contains(name) {
            shared.push(*name);
        }
    }
    for (offset, name) in shared.iter().enumerate() {
        let code = 1001 + offset as u32;
        let g = if guard_names.contains(name) {
            name.as_ref().unwrap().to_string()
        } else {
            "not used".to_string()
        };
        let m = if migration_names.contains(name) {
            name.as_ref().unwrap().to_string()
        } else {
            "not used".to_string()
        };
        out.push_str(&format!("| {code} | `{g}` | `{m}` |\n"));
    }
    out.push_str("\n## Exported entrypoints\n\n");
    out.push_str(
        "The compiled guard ABI exports exactly the functions below, and the compiled\n\
         migration ABI exports exactly its own five. Neither ABI exposes an upgrade\n\
         entrypoint or a setter for the stored profile, which is why a new profile is\n\
         a new deployment: see PROFILE_REPLACEMENT.md.\n\n",
    );
    out.push_str("| contract | entrypoints |\n| --- | --- |\n");
    out.push_str(&format!(
        "| guard | {} |\n",
        sorted(guard.entrypoints.clone())
            .iter()
            .map(|n| format!("`{n}`"))
            .collect::<std::vec::Vec<_>>()
            .join(", ")
    ));
    out.push_str(&format!(
        "| migration | {} |\n",
        sorted(migration.entrypoints.clone())
            .iter()
            .map(|n| format!("`{n}`"))
            .collect::<std::vec::Vec<_>>()
            .join(", ")
    ));
    out
}

const PROSE: &str = "\
# Error codes

Guard and migration failures are returned as the contract `Error` enum, so the
number in a rejected call is the contract's public error code. The table below is
generated from the `contractspecv0` section of the compiled WASM, not from the
sources, and the fixture suite fails if the two drift:

    MIERKHAT_WRITE_ERROR_CODES=1 cargo test -p mierkhat-fixtures guard_error_table

The codes are stable. A code is never renumbered, never reused and never removed:
a caller that decodes `Error` by number keeps working across releases. New
failures take the next free number, so ordering is append only.

Migration mirrors the guard table and may append its own codes, because the
migration path can fail where the exit path cannot (for example a destination
deposit that does not match the requested amounts).

";

#[test]
fn guard_error_table_matches_the_built_abi() {
    let guard = abi(GUARD_WASM);
    let migration = abi(MIGRATION_WASM);

    check_error_table(&guard, "guard");
    check_error_table(&migration, "migration");

    // The migration table is the guard table plus appended codes: the shared
    // prefix keeps one meaning per number across both contracts.
    assert!(
        migration.errors.len() >= guard.errors.len(),
        "migration dropped error codes the guard still returns"
    );
    for (offset, entry) in guard.errors.iter().enumerate() {
        let mirrored = migration.errors.get(offset).expect("migration table gap");
        assert_eq!(
            mirrored, entry,
            "error code {offset} means something different in migration"
        );
    }

    // No upgrade path: the exported surface is exactly the frozen list.
    assert_eq!(
        sorted(guard.entrypoints.clone()),
        frozen(&GUARD_ENTRYPOINTS),
        "the guard ABI gained or lost an entrypoint"
    );
    assert_eq!(
        sorted(migration.entrypoints.clone()),
        frozen(&MIGRATION_ENTRYPOINTS),
        "the migration ABI gained or lost an entrypoint"
    );

    let generated = render(&guard, &migration);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/ERROR_CODES.md");
    if std::env::var("MIERKHAT_WRITE_ERROR_CODES").is_ok() {
        std::fs::write(&path, &generated).expect("write docs/ERROR_CODES.md");
        return;
    }
    let committed = std::fs::read_to_string(&path).expect("read docs/ERROR_CODES.md");
    assert_eq!(
        committed, generated,
        "docs/ERROR_CODES.md does not match the built ABI; regenerate it with the command above"
    );
}
