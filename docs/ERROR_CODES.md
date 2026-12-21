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

| code | guard | migration |
| --- | --- | --- |
| 1001 | `BadSchema` | `BadSchema` |
| 1002 | `WrongDomain` | `WrongDomain` |
| 1003 | `Expired` | `Expired` |
| 1004 | `DeadlineTooFar` | `DeadlineTooFar` |
| 1005 | `BadAmount` | `BadAmount` |
| 1006 | `UnsupportedRecipient` | `UnsupportedRecipient` |
| 1007 | `DependencyChanged` | `DependencyChanged` |
| 1008 | `AlreadyExecuted` | `AlreadyExecuted` |
| 1009 | `InsufficientShares` | `InsufficientShares` |
| 1010 | `WithdrawalMismatch` | `WithdrawalMismatch` |
| 1011 | `SwapMismatch` | `SwapMismatch` |
| 1012 | `OutcomeBelowMinimum` | `OutcomeBelowMinimum` |
| 1013 | `UnexpectedBalance` | `UnexpectedBalance` |
| 1014 | `Arithmetic` | `Arithmetic` |
| 1015 | `UnsupportedIdentity` | `UnsupportedIdentity` |
| 1016 | `not used` | `DepositMismatch` |

## Exported entrypoints

The compiled guard ABI exports exactly the functions below, and the compiled
migration ABI exports exactly its own five. Neither ABI exposes an upgrade
entrypoint or a setter for the stored profile, which is why a new profile is
a new deployment: see PROFILE_REPLACEMENT.md.

| contract | entrypoints |
| --- | --- |
| guard | `__constructor`, `execute_exit`, `extend_life`, `profile`, `profile_hash` |
| migration | `__constructor`, `execute_migration`, `extend_life`, `profile`, `profile_hash` |
