# Release status

The supported testnet flow is implemented: real wallet approval, funding, trustlines, issuance, deposits, guarded exits, receipts and recovery. Two strategy-free vaults have six pinned withdrawal output profiles and two migration profiles; see [position routes](POSITION_ROUTES.md) and [migration scope](MIGRATIONS.md). Public withdrawal readiness, receiving-target planning and durable in-app condition alerts are also implemented. Mainnet is disabled. Testnet tokens have no monetary value.

## Verification corpus vs. live and audit evidence

- **Automated suites (checked-in entry points):** Run `cargo test --workspace --locked` for the compiled-WASM fixture suite in [fixtures/src/tests.rs](../fixtures/src/tests.rs) and [fixtures/src/tests/](../fixtures/src/tests/), `python3 -B -m unittest discover -s scripts -p "test_*.py"` for release-gate and fixture-asset checks, and the sibling SDK, provider, PostgreSQL, frontend unit, and live browser suites in their respective repositories. Using suite entry points avoids stale hardcoded totals across documents.
- **Live testnet network evidence (kept separate from automated unit/host suites):** Genuine Freighter approvals (including an actual account switch during a pending prompt), process-kill recovery, API/RPC response loss, independent concurrent providers, historical lookup, and resource measurement are recorded separately in [public evidence](EVIDENCE.md). These historical observations do not guarantee remote CI passed or that testnet state remains live after ledger resets or entry expiry.
- **Audit and mainnet status (unreproduced / not claimed):** No independent third-party security audit, external partner deployment, or mainnet deployment has been reproduced.

## Machine-readable release gates

Remaining gates are tracked in [release-gates.json](release-gates.json) and validated by `python3 -B -m unittest discover -s scripts -p "test_release_gates.py"` (via [check_release_gates.py](../scripts/check_release_gates.py)) so `unknown` or `blocked` gates cannot be reported as complete.

## Remaining gates

- Independent review of the composed contracts, authorization and client policies.
- Genuine external partner acceptance and an independently operated compatible profile.
- Archived-to-live restoration after TTL expiry and cold/restored resource headroom.
- Actual full-network-reset recovery beyond tested epoch rejection. The four recorded response-loss/concurrency/process boundaries pass; further fault combinations remain review work.
- A separate mainnet decision, deployment review and authorization.

`reviewed` means source/profile integration verification, not an independent audit, partnership or mainnet readiness. Incident handling can stop new construction at the service boundary; it cannot upgrade or administratively pause the immutable guard. Continue public-hash reconciliation during an incident.

## Independent compatible profile requirements

No current external partner is claimed. Any independently operated compatible profile must demonstrate all three of the following before acceptance:

1. **External reproducibility:** Pin the documented toolchains (`1.91.0` for pinned upstream builds and `1.93.0` with Stellar CLI `28.1.0` for `guard/` and `migration/`), run `python3 scripts/build-upstream.py`, `./scripts/build-guard.sh`, and `cargo test --workspace --locked`, and reproduce the output recorded in [upstream-reproducible.json](../evidence/upstream-reproducible.json).
2. **Artifact provenance:** Publish the rebuilt `mierkhat_guard.wasm` and `mierkhat_migration.wasm` SHA-256 digests, source commit SHA, and `Cargo.lock` SHA-256, and pass `python3 scripts/verify-artifacts.py` and `python3 scripts/check-compatibility.py` across the contract, backend, and frontend deployment registries.
3. **Compatible route execution:** Provide public network receipts (never private keys) showing a valid `RouteProfile` / `AssetRoute` exit, minimum-output rollback (contract error `1012` with unchanged state digest), and replay rejection (contract error `1008`), verified alongside `python3 scripts/check_fixture_assets.py` for asset/share identifier consistency. Note: external third-party execution of this profile has not yet been reproduced.
