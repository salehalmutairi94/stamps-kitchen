# Monthly household spending

## A · Scope

POST /api/v1/households/{id}/monthly-spending with a registered owner or editor session and JSON.

    {"year":2026,"month":12,"budget_fils":100000}

The budget is a comparison target for this request. It is never saved or inferred by adding list budgets. Supply integers for year (1–9999), month (1–12) and budget (0–9007199254740991). The body limit is 4096 bytes. Out-of-range fields return 422. Access checks use the household planner guard.

The report includes all purchases on lists authored by the caller or currently shared within that household. Sharing changes affect historical visibility. Two members may have different totals. Do not add their reports together. The report covers recorded food and household goods together. It excludes unrecorded spending, plan quotes and unpurchased items.

## B · Accounting

Use the Asia/Kuwait calendar month. Purchase amount and delivery count once, including open trips. Each correction or refund contributes the change from the previous receipt balance in list version order, even across months. Completion records do not move money. Dates reflect recording time. A later refund can make a month negative without changing an earlier month.

Every response field ending in _fils is a signed decimal integer string. Parse with integer arithmetic and display three fractional digits for KWD. Counts and calendar fields are JSON numbers.

- gross_fils includes original payments and delivery.
- net_fils equals gross_fils plus correction_delta_fils minus refund_fils.
- goods_net_fils plus delivery_net_fils also equals net_fils.
- balance_fils equals budget_fils minus net_fils. A negative balance means OVER. Equality gives AT_LIMIT. Otherwise the status is UNDER.
- active_lists counts lists with ledger activity during the period. entry_count counts purchases and adjustments.
- days contains active dates in ascending order. An empty period has no day rows and zero spending.

## C · Verification

The disposable SQL test uses temporary tables with synthetic events at the Kuwait midnight boundary, including prior-month corrections, a later delivery refund and sharing revocation. The settlement HTTP test compares totals across all months touched by its receipts. Only the owner sees the private partial purchase. The validator runs both through existing CI. No schema change, local data import or persistent monthly budget is included.
