# Migration receipt reference

Source of truth: `migration/src/types.rs` (`MigrationReceipt`). The migration contract emits this struct as the data of the `migrate_v1` event and returns it from `execute_migration`. Independent clients must encode and decode the same field names, types and order.

This sheet is checked against `migration/src/types.rs` and the committed public receipt vector in [migration-host-fixture.json](../evidence/migration-host-fixture.json) via `python3 -B scripts/check_migration_receipt.py` and `python3 -B scripts/check_migration_host_fixture.py`. The contract surface is unchanged; any incompatible change must be recorded separately rather than silently made here. This reference describes the pinned executable layout; it does not imply that an already deployed immutable contract can be upgraded.

## Fields

| Field | Type | Units / meaning |
| --- | --- | --- |
| `destination` | `Address` | Destination vault contract address. Not a token amount. |
| `destination_shares` | `i128` | Destination vault share units newly minted and delivered to the owner. At least the signed `MigrationIntent.min_destination_shares`. |
| `deposited` | `Vec<i128>` | Raw token units of each destination asset actually transferred into the destination vault, indexed by `MigrationProfile.destination_assets` order. Each entry is at least the signed `min_deposit[i]`. |
| `converted` | `Vec<i128>` | Raw token units of each destination asset received from converting the settlement token, indexed by `MigrationProfile.destination_assets` order. The entry is `0` when the destination asset is the settlement token; otherwise it equals `deposited[i]` plus the refund for that asset. |
| `refund_assets` | `Vec<Address>` | Ordered tracked token addresses. The order is the source assets, then the settlement token if it was not a source asset, then any destination-only assets. The vector is unique and parallel to `refunds`. |
| `refunds` | `Vec<i128>` | Raw token units returned to the owner, parallel to `refund_assets`. Each entry is the residual tracked balance after destination conversion and deposit. |
| `intent_id` | `BytesN<32>` | Signed intent identity, copied from `MigrationIntent.exit.intent_id`. It is the replay key, not a hash of the whole intent. |
| `intent_hash` | `BytesN<32>` | SHA-256 over the XDR encoding of the full signed `MigrationIntent`, including its nested `ExitIntent`. |
| `profile_hash` | `BytesN<32>` | SHA-256 over the XDR encoding of the pinned `MigrationProfile` stored as `Key::Digest`. It must equal `MigrationIntent.exit.profile_hash`; it is not the source `RouteProfile` hash. |
| `owner` | `Address` | Owner and recipient of the migration. The executable requires the signed recipient to equal the owner and delivers shares and refunds only to this address. |
| `shares_spent` | `i128` | Source vault share units transferred from the owner and redeemed in the source vault. Equals the signed `MigrationIntent.exit.shares`. |
| `received` | `i128` | Raw settlement-token units newly received by the migration contract from the source stage. It equals the source settlement withdrawal when the settlement token is a source asset plus the sum of `swapped_out`. This is an internal intermediary quantity, not the owner payout and not the destination deposit. It is at least the signed `exit.min_receive`. |
| `withdrawn` | `Vec<i128>` | Raw source token units released by the source vault withdrawal, indexed by source `RouteProfile.assets` order. |
| `swapped_out` | `Vec<i128>` | Raw settlement-token units produced by converting each source asset, indexed by source `RouteProfile.assets` order. The entry is `0` for the settlement token itself. |
| `ledger` | `u32` | Ledger sequence at execution. |
| `timestamp` | `u64` | Ledger timestamp at execution, in seconds. |

## Asset indexing and refund order

`withdrawn[i]` and `swapped_out[i]` correspond to source `RouteProfile.assets[i]`. `converted[i]` and `deposited[i]` correspond to `MigrationProfile.destination_assets[i]`. A vector length mismatch is `BadSchema`.

`refund_assets` and `refunds` are parallel vectors. The executable starts with the source assets in source order, appends the settlement token if it is not already present, and then appends every destination-only asset in destination order. Each asset appears once. The owner's token balance delta for every refund asset equals the corresponding `refunds` entry, while the migration contract returns to its starting tracked-token balances.

## Signed inputs versus receipt outputs

The signed `MigrationIntent` carries limits and reviewed inputs: `exit.shares`, `exit.min_withdraw`, `exit.min_swap`, `exit.min_receive`, `convert_inputs`, `min_deposit`, `min_destination_shares`, the owner, recipient, guard, profile hash, intent ID and deadlines. The receipt records what the host observed, not the signed floors. In particular, `deposited`, `converted`, `destination_shares`, `withdrawn`, `swapped_out` and `received` are measured outputs. Consumers must compare those outputs with the signed intent themselves; the executable also enforces the floors before returning.

The two conversion stages are distinct. Source assets other than the settlement token are fully swapped into the settlement token; the results are `swapped_out`. The `received` intermediary settlement quantity then funds the reviewed destination conversions `convert_inputs`; the resulting destination assets are `converted`. Free residual tokens after the proportional destination deposit are returned as `refunds`.

## Hashes, event and verified return data

`intent_hash` is computed from the full signed `MigrationIntent`. `profile_hash` is the stored digest of the pinned `MigrationProfile`, and the signed intent must carry the same digest. `intent_id` is supplied by the signer and is not derived from the other fields.

The root return value of `execute_migration` is the `MigrationReceipt`. The executable publishes the same receipt as the data of a contract event whose first topic is `migrate_v1`, immediately before returning it. The return value and event data must agree. A receipt is verified evidence only when the root call, pinned contract address and executable hash match the deployment pins and the decoded receipt carries the signed intent's `intent_id`, `intent_hash` and `profile_hash`.

## Units

All token amounts are raw integers in the smallest indivisible unit of the named SAC token. No decimal scaling is applied by the contract. Source and destination vault shares use their own vault share units and are not interchangeable. `ledger` is a ledger sequence and `timestamp` is Unix seconds recorded from the host ledger.

## Committed host fixture example

[migration-host-fixture.json](../evidence/migration-host-fixture.json) records the receipt produced by `migration_receipt_cross_language_host_fixture` in [migrations.rs](../fixtures/src/tests/migrations.rs). It is a Soroban host observation with mocked owner authorization, not a signed ledger transaction and not evidence about a deployed executable.

The fixture uses source assets `A` and `B`, settlement asset `S`, and destination assets `A` and `B`:

- `A`: `contract:692c360a04a982db02db346a106cbf008ad9e058c384bdaaf77bc0c48799b3a4`
- `B`: `contract:8011bbf4cdf04e5bc6ac886935b99aa4b2c0cabde133f9d7fb3e656799f0a896`
- `S`: `contract:d63a954726751a876d37290072af1ee723d7d761eec3bf4191849d2116acdc73`
- Destination vault: `contract:c63f6a915dcf9d488ccef36b2a20d0c4aff5e45be35582dc7bddd7c57a3a6dae`
- Owner: `contract:0000000000000000000000000000000000000000000000000000000000000002`

| Quantity | Amount | Denomination | Receipt field |
| --- | ---: | --- | --- |
| Source shares spent | 1,000,000,000 | source vault share units | `shares_spent` |
| Source withdrawal, `A` | 500,000,000 | `A` | `withdrawn[0]` |
| Source withdrawal, `B` | 500,000,000 | `B` | `withdrawn[1]` |
| `A` swapped into settlement | 496,027,303 | `S` | `swapped_out[0]` |
| `B` swapped into settlement | 496,027,303 | `S` | `swapped_out[1]` |
| Internal settlement quantity | 992,054,606 | `S` | `received` |
| Reviewed conversion input for `A` | 400,000,000 | `S` | signed `convert_inputs[0]` |
| Reviewed conversion input for `B` | 100,000,000 | `S` | signed `convert_inputs[1]` |
| Conversion output for `A` | 401,184,060 | `A` | `converted[0]` |
| Conversion output for `B` | 100,597,194 | `B` | `converted[1]` |
| Deposited `A` | 100,597,194 | `A` | `deposited[0]` |
| Deposited `B` | 100,597,194 | `B` | `deposited[1]` |
| Destination shares delivered | 201,194,388 | destination vault share units | `destination_shares` |
| Refund of `A` | 300,586,866 | `A` | `refunds[0]` |
| Refund of `B` | 0 | `B` | `refunds[1]` |
| Refund of `S` | 492,054,606 | `S` | `refunds[2]` |
| Ledger | 100 | ledger sequence | `ledger` |
| Timestamp | 1,000 | seconds | `timestamp` |

The refund assets in order are `A`, `B`, `S`, so the nonzero refunds are at indices 0 and 2. The fixture reconciles the exact host observations with these equations:

- `received = 496,027,303 + 496,027,303 = 992,054,606` because the settlement token is not a source asset.
- `converted[0] = deposited[0] + refunds[0] = 100,597,194 + 300,586,866 = 401,184,060`.
- `converted[1] = deposited[1] + refunds[1] = 100,597,194 + 0 = 100,597,194`.
- `received - sum(convert_inputs) = 992,054,606 - 500,000,000 = 492,054,606 = refunds[2]` because the settlement token is not a destination asset.
- Source shares move from 20,000,000,000 to 19,000,000,000, a delta of `shares_spent`.
- Destination shares move from 20,000,000,000 to 20,201,194,388, a delta of `destination_shares`.
- Owner token balances move by exactly the refunds: `A` from 880,000,000,000 to 880,300,586,866, `B` stays at 880,000,000,000 and `S` from 800,000,000,000 to 800,492,054,606. The migration contract's tracked-token balances do not change.
- Destination vault token balances move by exactly the deposits: `A` and `B` each from 10,000,000,000 to 10,100,597,194.

`python3 -B scripts/check_migration_host_fixture.py` decodes the receipt, profile and intent XDR vectors against `migration/src/types.rs`, recomputes their hashes, verifies every quantity, refund ordering, deposit/refund conservation and balance delta above, and confirms that this reference names every field, refund asset and nonzero refund amount. It proves cross-language encoding parity for the committed host observation; it does not replace the compiled-WASM host test or an independent audit.
