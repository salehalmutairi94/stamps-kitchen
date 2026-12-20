-- Count inconsistent lots in the disposable database. Metadata edits can skip revisions.
WITH events AS (
 SELECT m.*, lag(balance) OVER (PARTITION BY stock_id ORDER BY revision) AS previous
 FROM household.pantry_movements m
), broken AS (
 SELECT DISTINCT e.stock_id
 FROM events e JOIN household.pantry_stock s ON s.id=e.stock_id
 WHERE e.household_id<>s.household_id OR e.unit_id<>s.unit_id OR e.revision>s.revision
 OR (e.previous IS NULL AND (e.kind NOT IN ('OPENING','BASELINE') OR e.prior<>0))
 OR (e.previous IS NOT NULL AND (e.kind IN ('OPENING','BASELINE') OR e.prior<>e.previous))
 UNION
 SELECT stock_id FROM household.pantry_audit WHERE NOT balanced
)
SELECT count(*) FROM broken
