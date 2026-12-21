# Nutrition expansion · SK-DEV-014DEF

## D · Source and scope

This batch proposes eight generic reference matches per 100 g edible portion. Garlic, onion and red ripe tomato are raw. Apple includes skin, cucumber includes peel, chickpeas are mature dry seeds, oats are dry and cinnamon is ground. Review these assumptions before applying. Keep branded foods, cooked variants and volume conversions separate.

The extractor reuses the SHA-256 recorded during 003E for USDA FoodData Central SR Legacy April 2018. It searches the user cache, Downloads and project data directory for matching CSV ZIPs. If missing, it attempts the USDA archive at https://fdc.nal.usda.gov/fdc-datasets/FoodData_Central_sr_legacy_food_csv_2018-04.zip and caches only matching bytes. A checksum match proves consistency with the earlier local file. It cannot independently certify origin. Supply --archive with an explicit path when needed.

## E · Validate before publishing

Run python3 -B scripts/expand_nutrition.py from the repository root. The default transaction rolls back. Review the JSON file in ~/stamps-kitchen-backups for descriptions, FDC IDs, units, row identifiers, source amounts and derivation codes. No raw archive belongs in Git. Missing amounts remain unknown, recorded zero is preserved, alternate sugar is excluded and vitamin K1 is withheld from the generic vitamin K field under the pilot policy. COMPLETE means a reference value exists. Do not infer allergen safety.

A batch requires the permitted pilot source, the 34 active nutrient definitions, exact preparation and edible gram basis, matching units and complete energy, protein, fat and carbohydrate. One failure aborts the transaction. There are 272 candidate pairs, including unknowns. CI exercises synthetic data in a disposable database and performs no external fetch.

## F · Review and revisions

Back up the local development database before applying. Once the source and mappings are reviewed, python3 -B scripts/expand_nutrition.py --apply commits new profiles. The default expected revision is zero. Exact repeats are no-ops. A changed version requires an explicit --expected-revision N against the current selected revision and the same source record. Unchanged profiles are retained. The transaction deselects a predecessor only when it can append a complete new revision. No historical values are overwritten. Source remapping and mixed revision conflicts require separate review.

Run tests/nutrition_gaps.sql after import. Keep the original 003E script for fresh pilot databases only because its global count checks intentionally reject expanded data. This package changes no schema and leaves CI's five-profile baseline intact.
