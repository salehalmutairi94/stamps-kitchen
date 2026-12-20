# SK-DEV-010PQR | Planning review

Run validate.sh with clean main after 010MNO. It creates feat/planning-review, applies seven files and runs the workspace and disposable integration suite. After correcting a local failure, run validate.sh --resume from the same branch. There is no new database migration. No development data load or worker is required.

## P • Basket pricing

The standard search precomputes the cheapest item cost in each row. A partial basket's lower bound equals its chosen item costs plus these minima for every remaining row. Store restrictions and minimum orders can only narrow feasible assignments. Delivery charges are nonnegative and can disappear at a threshold, so the lower bound excludes them. Replacing a row minimum with a chosen price updates the bound in constant time. Input size and price limits keep the sum within i64.

Skip a branch only above a completed feasible price. Equal totals still compete on fewer stores and original traversal order. The budget is never used as a cutoff because the least expensive over-budget result is needed for shortfalls. The cap remains 100,000 visited candidates. Mixed-pack enumeration has separate limits.

| Check | Expected result |
| --- | --- |
| 512 deterministic baskets, one to seven rows, both store modes | 1,024 scores including infeasibility match independent exhaustive enumeration |
| 18 rows priced at 500 or 450 with a fee waiver | 8,100 fils from one store |
| 18 tied rows | SEARCH_LIMIT remains observable |
| 12 rows, cheapest first | 24 candidate visits out of 8,190 |
| 12 rows, tied | All 8,190 visits preserved |

Run the benchmark alone with the following command.

    cargo test --locked --release -p sk-api auth::diners::basket::performance::pricing_benchmark -- --ignored --exact --nocapture

CI uses the test profile. Each case excludes one warm-up and reports the median and nearest-rank 95th percentile of 31 solver samples. Only scores and visit counts gate CI. Record the commit, profile, CPU and printed output when comparing runs. These samples exclude SQL, network, full menu generation and worker contention. Measure those separately before setting production latency targets.

## Q • Stale consent regression

An isolated household requests two dinners. The fixture expects 1,375 fils for both and 880 for one, with the second date explicitly reducible. Unknown declarations require review. A different account cannot read the job. After the worker finishes, the household excludes the only ingredient. The old acceptance must return HTTP 409, leave zero receipts and preserve the historical job result. A fresh preview must report NO_ELIGIBLE_METHOD without a reduction. The fixture exercises a committed change before consent. Concurrent transaction races need separate load tests.

## R • Handoff

Review SK-DEV-010PQR-API.md before building shopping lists. Keep the existing acceptance ledger and saved revisions distinct. Use the full disposable suite to check regression coverage on every change.
