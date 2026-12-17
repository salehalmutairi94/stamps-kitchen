# SK-DEV-007 · Household equipment

Base 7d21e2f. Migration 16 adds a 28-item bilingual starter catalogue,
household equipment settings and selected item links. The catalogue contains
18 powered appliances and 10 manual tools. The classification treats a
stovetop as powered regardless of fuel. Pots and pans alone do not heat food.

## App behavior

After restrictions, show equipment selection before generating the plan.
Use the following labels as suggestions for the future mobile screen.

| Stored mode | English | Arabic | Rule |
| --- | --- | --- | --- |
| AUTOMATIC | No equipment limits | بدون تحديد الأجهزة | Default if no saved row. No selection applies no device filter. |
| SELECTED_ONLY | Use selected equipment | استخدم اللي اخترته بس | Require every mandatory item, including tools, to be selected. |
| NO_APPLIANCES | No appliances | بدون أجهزة | Explicit choice. Only manual tools may be required. |

Clearing the last selection in the UI should send AUTOMATIC and an empty
array. A contradictory SELECTED_ONLY request with no IDs is rejected.
Never infer NO_APPLIANCES from an empty selection.

## API v1.1

Use /api/v1 as the prefix. Public GET /equipment accepts q, cursor and
limit (1–100, default 20). Keep the same search term when paging. GET
/equipment/{equipment_id} returns one active record with an ETag. The
first Accept-Language tag selects Arabic for ar or ar-KW and otherwise
English. Equipment IDs come from the current database. Codes are stable.

GET /households/{id}/equipment returns the selection and a strong ETag.
Owners and editors can GET or PUT through the existing development bearer
guard. Copy the ETag including quotes to If-Match for a full replacement.
The response lists IDs in UUID order. An empty default reads as follows.

```json
{"mode":"AUTOMATIC","equipment_ids":[]}
```

PUT rejects duplicate, malformed, unknown and inactive IDs. Missing
If-Match gives 428, stale validators give 412, invalid input gives 422.
Other household roles receive 403 and nonmembers receive 404. Updates
use the shared planner lock. Deferred triggers check mode and link counts
at commit. An inactive saved ID remains visible to the household until
edited but cannot qualify a recipe or be resubmitted.

## Recipe integration contract

Call household.equipment_compatible(household_id, required_ids) with one
variant's required UUID array. Optional equipment is excluded from the
argument. A known household accepts an empty requirement array. Unknown
households, missing arrays, null elements and inactive or unknown required
items fail closed even under AUTOMATIC. Evaluate alternatives separately.
A compatible capability label is not an automatic substitution. A stovetop
recipe must list the stovetop along with any required pan or pot.

For example, selecting an oven and knife permits a variant requiring only
the oven. A variant requiring the oven and a tray fails unless the tray
is selected too. An alternative with no equipment can qualify separately.
No recipe storage, menu generation, nutrition eligibility or mobile screen
is included here. Those integrations belong to later work.

## Verification

Run validate.sh from the extracted bundle with Docker running. The branch
is feat/household-equipment. After a local fix use validate.sh --resume.
Look for mode_contract and equipment_journey in the output. The latter
runs on a disposable database and checks Arabic lookup, paging, editing,
roles, default behavior and compatibility. Back up development before
applying the migration. The down script blocks saved settings and changes
to the catalogue count. It cannot detect label edits with the same count.
