# SK-DEV-008D–F · Recipe evaluation

Base e341237. Run bash ~/Downloads/SK-DEV-008DEF/validate.sh from a clean checkout.
The installer creates feat/recipe-evaluation via the validation script and applies
five files. No schema, dependencies, public routes or persistent data change.
Use --resume with validate.sh only after installation if fixing a validation failure.

## Internal service contract

Call sk_nutrition_service::recipe::evaluate only after authorizing the caller for
the household and recipe version. The query accepts sealed family methods in the
same household and public methods. Private cards are unavailable. Public visibility
alone does not establish moderation approval. The caller must enforce publication
state and provide the current allergy declaration for the selected party.
Results are a snapshot. Recheck before committing a plan.

D. Select 1–20 distinct diners from the same household. Each needs a stored
positive portion factor. The service rejects infants for automatic evaluation.
It preserves diner order and ingredient line order. Each line uses its original
unit and quantity × factor / base servings. Calculate the batch with the sum of
factors. Checked integers preserve six decimal places. A nonrepresentable individual
or batch returns PrecisionLoss. Use a finer source unit in a new version if needed.
No automatic resizing, unit substitution or age-based defaults.

E. The same repeatable-read transaction resolves equipment, inputs, dietary
rules and approved nutrient sources. Nutrition uses the existing service and
its coverage, provenance, conversion and rounding rules. Per serving means
one standard portion. The denominator is the sum of factors, not diner count.
No cooked yield or nutrient retention is inferred. Unknown values remain unknown.
An unsupported conversion fails evaluation. Missing evidence never becomes zero.

F. Unknown declarations and mismatches with the presence of applicable allergen
entries require review. This check cannot establish that all allergies have been
entered. Household rules apply to everyone selected. Each diner also receives
their own rules. Exclude or unresolved blocks the whole method and returns line
findings without nutrition. Avoid and like are soft signals under the existing
policy precedence. No cross-contact or medical safety guarantee is made.

## Verification

The disposable integration test follows pilot import. A rollback-only fixture
checks the missing knife, missing factor, unknown declaration, ordered portions,
calories, unknown vitamin K, a soft preference, a custom rule and an exclusion.
The local test port is 5434. Only hosted Actions can also use 5433.
Unit tests cover fractional scaling, bounds, precision loss and duplicate diners.
Review git status and the validation output before committing.
