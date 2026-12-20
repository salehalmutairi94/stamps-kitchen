-- Keep the branch isolated from the other synthetic stores and prices.
DO $$
DECLARE
 src uuid; branch uuid; pid uuid; listing uuid; job uuid; payload jsonb; at_time timestamptz;
BEGIN
 IF current_database()<>'stamps_kitchen_009abc' THEN RAISE EXCEPTION 'Disposable market required'; END IF;
 INSERT INTO grocery.market_sources(code,evidence,permitted)
 VALUES('LIFECYCLE013','Synthetic integration observations',true) RETURNING id INTO src;
 INSERT INTO grocery.stores(retailer_id,external_code,name_ar,name_en,area_ar,area_en,store_type)
 SELECT s.retailer_id,'REVIEW013','فرع تجريبي','Review branch','حولي','Hawally','BRANCH'
 FROM grocery.stores s JOIN grocery.offers o ON o.store_id=s.id WHERE o.store_sku='A4'
 RETURNING id INTO STRICT branch;
 INSERT INTO grocery.offers(store_id,product_id,store_sku)
 SELECT branch,product_id,'REVIEW013' FROM grocery.offers WHERE store_sku='A4' RETURNING id INTO STRICT listing;
 INSERT INTO grocery.providers(code,source_id) VALUES('LIFECYCLE013',src) RETURNING id INTO pid;
 INSERT INTO grocery.provider_stores VALUES(pid,branch);
 PERFORM grocery.set_feed_enabled(pid,true,'Synthetic scope');
 INSERT INTO grocery.delivery_terms(store_id,source_id,minimum_fils,fee_fils,waive_at_fils,starts_at,ends_at)
 VALUES(branch,src,400,100,1500,statement_timestamp()-interval '1 minute',statement_timestamp()+interval '1 day');
 at_time:=statement_timestamp()-interval '1 second';
 payload:=jsonb_build_array(jsonb_build_object('offer_id',listing,'external_ref','initial013',
 'price_fils',920,'stock_status','IN_STOCK','observed_at',at_time));
 job:=grocery.schedule_feed(pid,'initial013',payload,at_time);
 IF grocery.tick_feed() IS DISTINCT FROM job THEN RAISE EXCEPTION 'Wrong job claimed'; END IF;
 IF grocery.schedule_feed(pid,'initial013',payload,at_time)<>job THEN RAISE EXCEPTION 'Schedule changed'; END IF;
 IF NOT EXISTS(SELECT FROM grocery.feed_jobs j JOIN grocery.feed_runs r ON r.id=j.run_id
 JOIN grocery.price_snapshots x ON x.batch_id=r.batch_id JOIN grocery.planning_offers o ON o.id=x.id WHERE j.id=job AND j.tries=1
 AND j.state='IMPORTED' AND o.offer_id=listing AND o.effective_fils=920)
 THEN RAISE EXCEPTION 'Missing receipt chain'; END IF;
END $$;
