# Nutrition and cooking lifecycle review

## M · Development snapshot

The validator reads the local development database inside a read-only transaction after disposable CI. The 014 baseline has 13 eligible USDA SR Legacy profiles with 34 canonical nutrient entries each, 410 complete amounts and 32 unknowns. Each profile must match its ingredient, source reference and 100 g basis. The report counts stored trials regardless of eligibility. Zero trials is expected before evidence review. The report checks metadata and counts, not every numeric value against the archive. It is a milestone snapshot. Future expansions require a revised baseline. Do not import expanded data into the five-profile CI pilot.

## N · Lifecycle regression

The CI harness embeds the shipped coverage and preview queries as temporary SQL functions alongside the expansion importer. It targets only the disposable market clone. The transaction rolls back on completion. Synthetic garlic values and cooking factors exercise identity, revision ordering, explicit selection, missing versus zero values, replay and independent source revocation. The existing HTTP suite checks authentication and household isolation.

A second trial revision leaves earlier evidence explicitly selectable. A replacement nutrition profile invalidates trials tied to the previous profile. New evidence must reference the replacement. Withdrawing cooking permissions hides estimates while preserving eligible raw data. Withdrawing the nutrition source hides both.

## O · Operational review

If validation fails, inspect the first error and run tests/nutrition_gaps.sql for missing coverage. Check source permissions, selected revisions and units before any data change. Do not restore permissions automatically or overwrite historical data. Resume validation with validate.sh --resume on the installed branch. No migration or evidence publication is included. Verified cooking measurements and integration into recipe planning remain separate work.
