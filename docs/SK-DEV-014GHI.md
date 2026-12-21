# Cooking yields and retention

This PostgreSQL 18 migration adds a computation layer for one edible ingredient and one method per trial. No production factors are supplied. The existing profile, planning, recipe and shopping APIs remain unchanged. No raw data or estimated profiles are published.

## G · Yield
Pin a selected eligible RAW or DRY gram profile per 100 g and a method code. Store paired positive raw and cooked edible gram weights for the same trial. Exclude separately added oil or other ingredients. Use the ratio cooked / raw for UNCOOKED input and its inverse for COOKED input. A dry ingredient can gain weight. The mass difference alone does not establish moisture change.

## H · Nutrients
Retention is a JSON object keyed by active nutrient code with numeric fractions from zero to one. Use only reviewed total-amount retention factors for the same trial. Omit unsupported factors. Do not enter percentages, apparent concentration ratios or WATER factors. The retained amount is raw grams × raw amount per 100 g × retention / 100. Per 100 g cooked is the total × 100 / cooked grams. Zero is preserved. Missing factors or incomplete raw values give UNKNOWN. WATER uses separately measured grams per 100 g cooked. Water change requires both water measurements. Return values are rounded to six decimals. Use unrounded inputs for subsequent calculations.

## I · Evidence and use
Only trusted data maintainers should insert evidence. Confirm method, quantities, reviewer identity, exact source record, terms and version before entry. The database checks source metadata and permissions. It cannot authenticate a reviewer or verify the experiment. Use a source with no retention deadline. Trial changes require a new revision. Select the reviewed UUID explicitly. Prior revisions remain addressable while their source and input profile remain eligible. Revoke reuse to block a source. No automatic fallback or latest revision selection.

    SELECT * FROM nutrition.cooking_estimate($1::uuid, 150, 'COOKED');

Output repeats raw, cooked, mass change and water change in grams per nutrient row. Never sum repeated weights. The nutrient unit applies to total and per_100g. Calculated values are ESTIMATED. This function does not create a cooked ingredient or modify a raw profile.

The CI test inserts synthetic evidence and rolls back. The down migration refuses to discard populated trials. Back up before applying to development. Run validate.sh from the extracted bundle, or validate.sh --resume after an interrupted validation on the installed branch.
