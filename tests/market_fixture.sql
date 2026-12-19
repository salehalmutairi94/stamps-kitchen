-- Synthetic data only. Refuse persistent database names and repeated imports.
BEGIN;
DO $$
DECLARE
 coop uuid; chain uuid; branch_a uuid; branch_b uuid; brand uuid; src uuid;
 lentil uuid; dry uuid; tissues uuid; gram uuid; kg uuid; piece uuid;
 p1 uuid; p2 uuid; p3 uuid; a uuid; b uuid; c uuid; d uuid; e uuid;
 t timestamptz:=statement_timestamp()-interval '2 minutes';
BEGIN
 IF current_database()<>'stamps_kitchen_009abc' OR EXISTS(SELECT FROM grocery.retailers)
 THEN RAISE EXCEPTION 'Disposable empty market required'; END IF;
 SELECT id INTO STRICT lentil FROM grocery.item_types WHERE code='LENTILS';
 SELECT id INTO STRICT dry FROM food.ingredients WHERE code='LENTILS_DRY';
 SELECT id INTO STRICT tissues FROM grocery.item_types WHERE code='TISSUES';
 SELECT id INTO STRICT gram FROM food.units WHERE code='G';
 SELECT id INTO STRICT kg FROM food.units WHERE code='KG';
 SELECT id INTO STRICT piece FROM food.units WHERE code='EA';
 INSERT INTO grocery.market_sources(code,evidence,permitted) VALUES('TEST','Synthetic CI observations',true) RETURNING id INTO src;
 INSERT INTO grocery.retailers(code,name_ar,name_en,retailer_type)
 VALUES('DEMO_COOP','جمعية تجريبية','Demo Co-op','COOPERATIVE') RETURNING id INTO coop;
 INSERT INTO grocery.retailers(code,name_ar,name_en,retailer_type)
 VALUES('DEMO_MARKET','سوق تجريبي','Demo Market','SUPERMARKET') RETURNING id INTO chain;
 INSERT INTO grocery.stores(retailer_id,external_code,name_ar,name_en,area_ar,area_en,store_type)
 VALUES(coop,'01','الفرع الأول','Demo A','حولي','Hawally','BRANCH') RETURNING id INTO branch_a;
 INSERT INTO grocery.stores(retailer_id,external_code,name_ar,name_en,area_ar,area_en,store_type)
 VALUES(chain,'01','الفرع الثاني','Demo B','السالمية','Salmiya','HYBRID') RETURNING id INTO branch_b;
 INSERT INTO grocery.brands(code,name_ar,name_en) VALUES('DEMO','عينة','Sample') RETURNING id INTO brand;
 INSERT INTO grocery.products(item_type_id,brand_id,name_ar,name_en,barcode,package_quantity,package_unit_id)
 VALUES(lentil,brand,'عدس ٥٠٠ غ','Lentils 500 g','2000000000015',500,gram) RETURNING id INTO p1;
 INSERT INTO grocery.products(item_type_id,brand_id,name_ar,name_en,package_quantity,package_unit_id)
 VALUES(lentil,brand,'عدس كيلو','Lentils 1 kg',1,kg) RETURNING id INTO p2;
 INSERT INTO grocery.products(item_type_id,name_ar,name_en,package_quantity,package_count,package_unit_id)
 VALUES(tissues,'مناديل ٤ علب','Tissues 4 packs',1,4,piece) RETURNING id INTO p3;
 INSERT INTO grocery.product_mappings VALUES
 (p1,lentil,dry,'MASS',500,gram,'DIRECT',src,true),(p2,lentil,dry,'MASS',1000,gram,'DIRECT',src,true);
 INSERT INTO grocery.offers(store_id,product_id,store_sku) VALUES(branch_a,p1,'A500') RETURNING id INTO a;
 INSERT INTO grocery.offers(store_id,product_id,store_sku) VALUES(branch_b,p2,'B1000') RETURNING id INTO b;
 INSERT INTO grocery.offers(store_id,product_id,store_sku) VALUES(branch_b,p1,'B500') RETURNING id INTO c;
 INSERT INTO grocery.offers(store_id,product_id,store_sku) VALUES(branch_a,p3,'A4') RETURNING id INTO d;
 INSERT INTO grocery.offers(store_id,product_id,store_sku) VALUES(branch_b,p3,'B4') RETURNING id INTO e;
 INSERT INTO grocery.price_snapshots(offer_id,source_id,external_ref,price_fils,observed_at,stock_status,stock_observed_at,
 promotion_code,promotion_fils,starts_at,ends_at)
 VALUES(a,src,'a2',550,t,'IN_STOCK',t,'DEMO',425,t-interval '1 hour',t+interval '4 hours'),
 (b,src,'b1',780,t,'IN_STOCK',t,'ENDED',650,t-interval '2 hours',t+interval '1 minute');
 INSERT INTO grocery.price_snapshots(offer_id,source_id,external_ref,price_fils,observed_at,stock_status,stock_observed_at)
 VALUES(a,src,'a1',500,t-interval '3 days','IN_STOCK',t-interval '3 days'),
 (c,src,'c1',310,t-interval '1 hour','IN_STOCK',t-interval '1 hour'),
 (c,src,'c2',300,t,'OUT_OF_STOCK',t),
 (d,src,'d1',1000,t-interval '4 days','IN_STOCK',t-interval '4 days'),
 (e,src,'e1',950,t-interval '30 hours','UNKNOWN',NULL);
END $$;
COMMIT;
