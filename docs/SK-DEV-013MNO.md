# Market data lifecycle review · SK-DEV-013MNO

## M · Integration regression

The disposable test creates a synthetic branch, scopes a provider to it and selects that branch for one household. It checks the relationship between the scheduled job, feed run, import batch, snapshot and planning offer. An identical scheduling request must reuse the job. The selected product is a household supply. All amounts below are integer fils and the budget is 1,000 fils.

| Stage | Expected availability | Expected quote |
|---|---|---|
| Initial scheduled import | COVERED | 920 plus 100 delivery, short by 20 |
| Customer reports 875 | Original offer retained | 1,020 |
| Operator verifies 875 | STOCK_UNKNOWN | UNAVAILABLE |
| Provider confirms stock at 875 | Eligible again | 975, leaving 25 |
| Source permission withdrawn | NO_ELIGIBLE_DATA | UNAVAILABLE |

The test also checks cross-household denial, a private report replay after withdrawal, three retained observations, two successful feed imports, zero pending jobs and removal of delivery terms. The fixture is restricted to the disposable market clone. Recreate that clone for each run.

## N · Contract review

See SK-DEV-013MNO-API.md for the customer and operator boundaries. Existing routes and schema are unchanged. The validator checks formatting, workspace compilation, linting, unit tests and disposable integration. The exact test name is checked before execution so an empty test selection fails CI.

## O · Completion criteria

Run validate.sh after 013JKL. Use --resume only after an installed package has been corrected locally. Commit after a local pass, require the Rust and integration jobs on the branch and main, and verify merge ancestry. No new development migration or worker start is needed.

The synthetic scenario verifies software behavior only. Before enabling a real branch, record provider permission, expiry, attribution and retention terms. Verify the branch, delivery area, package mapping, usable quantity, price and stock timestamps against real receipts. Confirm that withdrawal hides observations and terms. Assign access to distinct operator accounts, configure worker supervision and alerts, and define how quarantined data and customer reports are retained and resolved. Live coverage remains unverified.
