BEGIN;
DO $$
DECLARE
 src uuid; pid uuid; a uuid; b uuid; data jsonb; receipt uuid; t timestamptz:=statement_timestamp()-interval '1 second';
BEGIN
 IF current_database()<>'stamps_kitchen_009abc' THEN RAISE EXCEPTION 'Disposable clone required'; END IF;
 SELECT id INTO STRICT src FROM grocery.market_sources WHERE code='TEST';
 SELECT id INTO STRICT a FROM grocery.offers WHERE store_sku='A4';
 SELECT id INTO STRICT b FROM grocery.offers WHERE store_sku='B4';
 INSERT INTO grocery.providers(code,source_id,enabled) VALUES('DEMO',src,true) RETURNING id INTO pid;
 INSERT INTO grocery.provider_stores SELECT pid,store_id FROM grocery.offers WHERE id=a;
 data:=jsonb_build_array(
 jsonb_build_object('offer_id',a,'price_fils',1100,'external_ref','a4new','observed_at',t,'stock_status','IN_STOCK'),
 jsonb_build_object('offer_id',b,'price_fils',800,'external_ref','b4new','observed_at',t,'stock_status','IN_STOCK'));
 BEGIN
 PERFORM grocery.import_prices(pid,'test',data);
 RAISE EXCEPTION 'Cross-store batch accepted';
 EXCEPTION WHEN check_violation THEN NULL; END;
 IF EXISTS(SELECT FROM grocery.price_snapshots WHERE external_ref='a4new') THEN RAISE EXCEPTION 'Partial import'; END IF;
 INSERT INTO grocery.provider_stores SELECT pid,store_id FROM grocery.offers WHERE id=b;
 BEGIN
 PERFORM grocery.import_prices(pid,'fraction',jsonb_set(data,'{1,price_fils}','1.5'));
 RAISE EXCEPTION 'Fractional fils accepted';
 EXCEPTION WHEN check_violation THEN NULL; END;
 receipt:=grocery.import_prices(pid,'test',data);
 IF grocery.import_prices(pid,'test',data)<>receipt OR (SELECT count(*) FROM grocery.price_snapshots WHERE batch_id=receipt)<>2
 THEN RAISE EXCEPTION 'Replay failed'; END IF;
 BEGIN
 PERFORM grocery.import_prices(pid,'test',jsonb_set(data,'{0,price_fils}','9'));
 RAISE EXCEPTION 'Batch key reused';
 EXCEPTION WHEN unique_violation THEN NULL; END;
 BEGIN
 PERFORM grocery.import_prices(pid,'duplicate',data);
 RAISE EXCEPTION 'Duplicate observations accepted';
 EXCEPTION WHEN unique_violation THEN NULL; END;
 INSERT INTO grocery.delivery_terms(store_id,source_id,minimum_fils,fee_fils,waive_at_fils,starts_at,ends_at)
 SELECT store_id,src,400,100,1500,t,t+interval '1 day' FROM grocery.offers WHERE id IN(a,b);
 IF (SELECT count(*) FROM grocery.current_terms)<>2 THEN RAISE EXCEPTION 'Terms missing'; END IF;
END $$;
COMMIT;
