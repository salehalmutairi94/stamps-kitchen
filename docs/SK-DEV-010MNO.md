# SK-DEV-010MNO | Pack combinations and disclosed alternatives

Use validate.sh from the extracted folder after merging 010JKL. It runs the checked installer and disposable CI. The development migration and backup are separate. Use --resume after local fixes. The down migration removes acceptance records and the trigger. Historical job JSON can still contain old disclosures. Do not roll back a live acceptance ledger without a retention and reconciliation plan.

## Pricing and coverage

The current preview, background job and revision routes retain their existing defaults. Add these fields to a dated planning request to opt in.

    "mix_packs": true,
    "reducible_meals": [2, 4]

Meal positions are one-based in the ordered calendar. The example permits consideration of the second and fourth meals only. At least one meal always remains. Supply up to three distinct positions. A custom lock or replacement request cannot include reducible positions. Repeat templates and eligibility are computed for the full request. Demand and delivery are recalculated on the retained meals and full portions. The preview discloses every missing date, slot, meal type and party.

Mixed pricing evaluates single listings and pairs of eligible listings covering the same aggregate ingredient. It uses exact numeric division and remainder, minimizes required packs of the second offer for each first-offer count, and excludes pairs where one listing already covers the line. Each pack is billed once. Two receipt items may reference the same demand line. Minimums, fee waivers and delivery costs are recomputed across the basket. Explicit product extras remain separate. No inventory reservation or product allergen certification is implied.

Search is bounded to 24 offers and 32 required packs per multi-offer ingredient, 1024 candidate pairs per query and 4096 combinations per mixed basket, plus existing planning limits. It does not enumerate three-listing mixtures or deliberate extra purchases to meet a threshold. SEARCH_LIMIT is inconclusive.

The planner tries full demand first, then the existing explicitly optional product removal. Only a priced over-budget result can trigger meal omissions. The preview maximizes retained meal count first, then favors preserving optional purchases, then compares prices of eligible candidate previews. A limited partial search reports alternative_search as SEARCH_LIMIT. No partial proposal is ever automatically saved as a complete plan.

## Consent

1. Submit POST /api/v1/households/{id}/planning-jobs with an Idempotency-Key and the full request. Poll the job and read its result. Synchronous previews are illustrative. Only a successful job can supply a durable alternative ID, valid for 15 minutes.
2. Show requested and covered counts, every uncovered occasion, every proposed product reduction, remaining meals, basket, fees and total. Obtain explicit consent.
3. POST /api/v1/households/{id}/planning-jobs/{job_id}/accept-alternative with a fresh Idempotency-Key of 16–128 characters and the following body.

    {"alternative_id":"<id from the job alternative>","accept_disclosed_reductions":true}

4. The server rechecks the active author and household role, locks the job, reruns the full plan in a serializable transaction, compares the full disclosed result and checks expiry before inserting the immutable receipt. An unchanged accepted retry returns the job without accepting again. Refresh after a conflict. Never silently accept changed terms.
5. A successful 202 response carries PARTIAL_ACCEPTED. Read accepted_plan from the job result. The original preview remains available alongside it. This is an author-scoped acceptance record, separate from complete-plan revisions. No payment or purchase is made. Recheck current store data at shopping time.

## Regression coverage

The isolated synthetic fixture adds a 1 kg pack to the 500 g branch. At 1500 g the single-size total is 1375 fils and the mixed basket is 1305 including delivery. At 880 fils a single 750 g meal can be covered. The tests also exercise essential purchases, party isolation, declined consent, expiry, changed delivery fees, duplicate acceptance and the stored receipt.
