# Phase 1: can a read-only feed survive irregular imports?

**Decision: proceed with the offline design only. Do not activate a provider.**
The experiment models a single debit account in memory. It does not connect to
Kutxabank, verify merchant descriptions or authorize a sandbox. Phase 2 (local
storage) can proceed independently of banking.

## Acceptance contract

Run `cargo test --test banking_feasibility` offline from `src-tauri`, then
`cargo test`. The [test target](../../src-tauri/tests/banking_feasibility.rs)
owns the entire model. Removing that target removes the experiment. No production
commands, UI, configuration, workbooks or dependencies change.

| Synthetic event | Required result |
| --- | --- |
| Missing key handle, mismatched callback destination or state, refusal, replay | No new session. No key material enters the model. |
| Expired or revoked consent; protected handle unavailable | Stop fetching. Preserve history and permit manual entry. |
| First page succeeds, second is unavailable | Discard staged rows; retry from the previous confirmed boundary. |
| Page cursor repeats or pagination exceeds the local safety cap | Stop without publishing a partial batch. |
| Identical purchases, different stable references | Keep both; repeated references must not duplicate charges or hide conflicting data. |
| Provider cannot prove continuous coverage | Keep the old watermark. Never infer completeness from a purchase date or an empty page. |

## Assumptions and next gate

- [Enable Banking API](https://enablebanking.com/docs/api/reference/): model the
  registered redirect, session expiry, booked entries and continuation keys.
  Never embed a shared private key in a distributed client. A simulated key
  handle is **not** evidence of secure storage or provider acceptance.
- Use synthetic time and day numbers, signed EUR cents, stable single-account
  references and an explicit coverage window. These are **test inputs**, not
  promises that the API supplies reliable history bounds or identifiers.
  Reject ambiguous references for review. The in-memory commit is not a
  crash-safe transaction. Manual versus bank reconciliation remains future work.
- Before any external test, obtain explicit permission. Validate the private
  desktop signing and callback design, [own-account eligibility](https://enablebanking.com/docs/api/linked-accounts)
  and [Kutxabank mobile confirmation](https://enablebanking.com/docs/markets/es/).
  Validate lookback, quotas, reference stability, descriptions and incomplete
  periods before considering live use. Recheck privacy and obtain separate
  approval for a real connection. Never access the official workbook.
