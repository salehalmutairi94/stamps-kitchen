# Provider ingestion · SK-DEV-013DEF

## D · Operator controls

This migration adds PostgreSQL operations for trusted operators. The functions run with caller privileges. PUBLIC receives no grants. Keep these operations and raw payloads outside household APIs. No live retailer is enabled or contacted. Register the existing market source with documented permission, expiry and branch scope before enabling a provider. Use a separate operator identity for attributable events.

- grocery.set_feed_enabled(provider_uuid, true, 'Reviewed branch scope') checks permission and at least one active linked branch. False pauses future submissions. A pause preserves previously approved observations.
- grocery.withdraw_feed_source(source_uuid, 'Permission withdrawn') disables every linked provider and removes that source from the existing eligible market views on subsequent reads. It preserves historical data. Review retention and deletion obligations separately. Restoration requires a new permission review.
- Provision provider and provider_stores records through the existing database tables. Restrict direct writes and access to the legacy import function to trusted roles. Calls to the legacy function bypass this monitoring layer.

## E · Import a batch

Use grocery.submit_feed(provider_uuid, batch_key, payload_jsonb) and commit. Read the returned UUID in grocery.feed_runs to determine the outcome. A UUID alone does not mean success. Keep batch keys unique per provider, up to 128 characters. Use up to 500 rows and 1 MiB of normalized JSON. Supply only the five fields below. Do not send secrets or customer data.

    [{"offer_id":"<offer UUID>","external_ref":"branch-001-price-1","price_fils":425,"observed_at":"2026-12-01T09:00:00Z","stock_status":"IN_STOCK"}]

Use integer fils and an observation time with an explicit offset. The legacy importer checks scope, dates, duplicates, stock and price constraints. Invalid rows roll back all prices for that batch. The wrapper records a quarantine reason and the original JSON when the enclosing transaction commits. Unauthorized requests, key conflicts, SQL null bodies, oversized envelopes and unexpected database errors fail directly. Never place credentials in payloads or decision notes.

## F · Monitor and retry

    SELECT * FROM grocery.feed_health ORDER BY code;
    SELECT id, provider_id, batch_key, attempts, reason, updated_at
    FROM grocery.feed_runs WHERE status='QUARANTINED' ORDER BY updated_at DESC;
    SELECT action, detail, operator_name, happened_at
    FROM grocery.feed_events ORDER BY happened_at DESC LIMIT 50;

An ordinary replay returns the same run. After reviewing a recoverable cause, retry the original JSON with the observed attempt number. For example, use this parameterized statement with run ID and observed attempt count.

    SELECT grocery.submit_feed(provider_id,batch_key,payload,$2::integer)
    FROM grocery.feed_runs WHERE id=$1::uuid AND status='QUARANTINED';

Stale attempts or completed runs return the existing ID without another import. The maximum is five total attempts including the first. A corrected payload requires a new key. The original quarantine remains visible. Exhausted counts are a subset of quarantined runs. The dashboard covers wrapper submissions only. Automated scheduling, redaction and retention jobs are separate work.

## Validation

Run validate.sh after 013ABC. It applies the package to a feature branch and exercises migrations in disposable CI. The integration test uses a synthetic provider and rolls back its changes. Apply the development migration separately after backup. The down migration refuses to discard run or decision history.
