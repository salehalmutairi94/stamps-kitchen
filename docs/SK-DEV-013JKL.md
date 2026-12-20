# Market review · SK-DEV-013JKL

## J · Product mapping decisions

Trusted operators review an existing product and ingredient pair. Retrieve the exact mapping before deciding.

    SELECT to_jsonb(m) FROM grocery.product_mappings m
    WHERE product_id=$1 AND ingredient_id=$2;

    SELECT grocery.review_mapping($1,$2,$3::jsonb,$4::boolean,$5::text);

Use the returned JSON as parameter three. Supply approval and an evidence reference. The function locks the row, compares its contents and records the prior mapping. Refresh after a mismatch. Approval must pass the existing market_matches criteria including source permission, active products, dimensions and yield limits. Rejection removes the pair from eligible mappings. Use the existing catalogue workflow to create or amend a mapping. The audit covers decisions made through this function.

## K · Customer report

A registered owner or editor uses POST /api/v1/households/{id}/price-reports with an observed snapshot UUID from a quote and a different nonnegative integer amount in fils.

    {"snapshot_id":"<observation UUID>","reported_fils":975}

HTTP 200 returns report_id. One report is allowed per household, author and snapshot. Identical retries return the same ID even after a decision. A changed amount conflicts with HTTP 409. An unchanged price or an unavailable observation returns 422. Refresh the quote before reporting a new price. The client cannot publish prices, choose a reviewer or assert stock. Reports do not change the active market.

GET the same path for the author's 50 newest reports in this household. Each item includes report_id, snapshot_id, reported_fils, submitted_at and status. Status is PENDING, APPROVED, REJECTED or SUPERSEDED. The response omits internal evidence and reviewer identity.

## L · Price review

Use separate trusted database operator credentials. Review the branch, product, package, time, promotion and permitted source independently. Keep personal details out of evidence references. Use one short transaction per decision at READ COMMITTED.

    SELECT r.id, x.offer_id, r.expected_fils, r.reported_fils, r.submitted_at
    FROM grocery.price_reports r JOIN grocery.price_snapshots x ON x.id=r.snapshot_id
    LEFT JOIN grocery.price_decisions d ON d.report_id=r.id
    WHERE d.report_id IS NULL ORDER BY r.id LIMIT 50;

    SELECT grocery.resolve_price_report($1,false,$2);
    SELECT grocery.resolve_price_report($1,true,$2,$3,$4,$5);

For rejection supply report ID and evidence reference. For approval also supply a permitted verification source UUID, actual verification timestamp and matching integer fils. Verification must follow submission, be within 24 hours and never be future-dated. Operators are responsible for authenticity. The database cannot independently authenticate a receipt. Use the source that actually verified the correction.

Approval creates a separate price snapshot and leaves the original intact. Stock becomes UNKNOWN, so the product needs fresh stock evidence before that offer returns to planning. A superseded or unavailable original observation closes the report as SUPERSEDED without publishing a correction. Invalid evidence leaves the report pending. Decisions and reports reject updates and deletes. Review access, retention and deletion requirements before launch.

All functions run under caller privileges. No public grants or operator HTTP endpoints are added. Restrict table access and resolution functions to appropriate roles. Development's shared database account is unsuitable for attributing individual production decisions.

## Validation

Run validate.sh on clean main after 013GHI. Disposable tests exercise concurrent replays, cross-household denial, mapping rejection and restoration, evidence checks, a later price, audit protection and customer-visible rejection. The correction and mapping cases roll back to preserve later fixtures. Back up before separately migrating development. The down migration refuses to remove review history.
