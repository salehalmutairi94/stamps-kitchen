DROP TABLE household.preferred_stores,household.store_settings;
DROP VIEW grocery.current_terms;
DROP TABLE grocery.delivery_terms;
DROP FUNCTION grocery.import_prices(uuid,text,jsonb);
ALTER TABLE grocery.price_snapshots DROP COLUMN batch_id;
DROP TABLE grocery.import_batches,grocery.provider_stores,grocery.providers;
