# Replacing a profile without an upgrade

The guard and migration contracts store their profile once, in `__constructor`.
There is no upgrade entrypoint, no `set_profile`, no proxy and no admin that can
rewrite the pinned code or the routes at a live address. `docs/ERROR_CODES.md`
lists the exported entrypoints and the fixture suite fails if that surface
changes (`fixtures/src/tests/abi.rs`), so the immutability is checked, not just
documented.

That is deliberate: a profile is a set of code pins, a router, a factory and a
settlement asset. If any of those change, every receipt the old address issued
was issued under a profile that no longer describes the world. Replacing the
profile means deploying a new contract, and leaving the old one as the immutable
record of what it did.

## What replacement looks like

1. Build the WASM reproducibly (see REPRODUCIBLE_BUILDS.md) and deploy a new
   contract instance with the new profile as the only constructor argument.
   Nothing is reused from the old address except the code hash, if the code
   itself did not change.
2. Record the new contract id next to the wasm hash in the release artifact.
   The old and new ids are two different subjects; a receipt is only meaningful
   against the contract id that emitted it.
3. Confirm the deployment before moving traffic: `profile()` returns the profile
   that was passed, `profile_hash()` returns its digest, and `extend_life()`
   succeeds. A client compares `profile_hash()` against the digest it expects
   and refuses to sign anything else.
4. Point clients and documentation at the new id (`docs/exit-route-index.json`,
   the route table a wallet reads). The old id keeps answering `profile()` and
   `profile_hash()` with its original values forever, which is what makes old
   receipts checkable.
5. Leave the old address in place. There is nothing to drain and nothing to
   pause: an intent that names the old guard and the old profile hash still
   executes there if it is still valid, and an intent built for the new profile
   is rejected there with `WrongDomain`.

## What does not carry over

- Replay markers. `Key::Used(owner, intent_id)` is temporary storage at the
  contract that executed the intent. A new deployment starts with no markers, so
  an intent id that was spent at the old address is unknown at the new one.
  Intent ids are bound to a guard address and a profile hash, so this is not a
  replay path: an intent carrying the new guard cannot be replayed at the old
  address either, because the guard field and the profile hash are both checked
  before any balance moves.
- Balances. A guard holds nothing between calls. Tokens sent to a guard outside
  an execution stay there: there is no sweep entrypoint, and a new deployment
  does not inherit them. Fund the new address the way the old one was funded,
  which is to say not at all.
- TTL. Instance storage expires independently per contract. Call `extend_life()`
  on the new address as part of the rollout and keep the old address alive only
  as long as its receipts are being queried.

## Receipt history

Receipts are published as `exit_v1` and `migrate_v1` events on the contract that
produced them, not stored in contract storage. So there is no lookup to migrate
and no table to rewrite: historical receipts stay attributed to the old contract
id and are queried from that id's event stream, filtered by intent id. A new
deployment cannot alter, re-emit or hide them.

## Contract effects, fees and sequence numbers

A deployment is a transaction: it burns a fee, consumes one sequence number of
the deploying account and produces a contract effect (a new contract id plus its
instance storage). Those are separate facts and should be recorded separately.
The sequence number is only meaningful for ordering that account's transactions;
it is not evidence that a deployment took effect and it does not bind a receipt,
which records the ledger sequence and timestamp of its own execution. When you
report a replacement, report the contract id and the wasm hash from the
deployment result, not the transaction's sequence number.

## When a replacement is not the answer

If only the deadline bounds, the minimum amounts or the recipient policy changed,
a caller can express that in the `ExitIntent` or `MigrationIntent` it builds
against the same profile. A replacement is for a change the profile actually
pins: the vault, router, factory or settlement assets, their code hashes, or the
asset routes. Renumbering error codes is never a reason to replace a profile;
codes are append only (see ERROR_CODES.md).
