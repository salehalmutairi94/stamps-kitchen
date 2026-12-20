DO $$
BEGIN
 IF EXISTS(SELECT FROM household.trip_events) THEN
 RAISE EXCEPTION 'Reconcile trip events before removing settlement history';
 END IF;
END $$;
DROP VIEW household.net_purchases;
DROP TABLE household.trip_events;
DROP INDEX household.trip_purchase_page;
ALTER TABLE household.shopping_purchases DROP CONSTRAINT purchase_list_scope;
