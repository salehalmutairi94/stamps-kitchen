-- One reviewed experiment per revision. The input profile pins the food and version.
CREATE TABLE nutrition.cooking_trials (
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 profile_id uuid NOT NULL REFERENCES nutrition.nutrition_profiles(id),
 method_code text NOT NULL CHECK(method_code ~ '^[A-Z][A-Z0-9_]{0,63}$'),
 revision integer NOT NULL CHECK(revision>0),
 raw_g numeric NOT NULL CHECK(raw_g>0 AND raw_g<=1000000 AND scale(raw_g)<=6),
 cooked_g numeric NOT NULL CHECK(cooked_g>0 AND cooked_g<=1000000 AND scale(cooked_g)<=6),
 cooked_water_per_100g numeric CHECK(cooked_water_per_100g BETWEEN 0 AND 100 AND scale(cooked_water_per_100g)<=6),
 retention jsonb NOT NULL CHECK(jsonb_typeof(retention)='object'),
 source_id uuid NOT NULL,
 storage_ok boolean GENERATED ALWAYS AS (true) STORED,
 source_ref text NOT NULL CHECK(source_ref ~ '[^[:space:]]'),
 reviewed_by text NOT NULL CHECK(reviewed_by ~ '[^[:space:]]'),
 reviewed_at timestamptz NOT NULL DEFAULT now(),
 FOREIGN KEY(source_id,storage_ok) REFERENCES nutrition.data_sources(id,storage_allowed),
 UNIQUE(profile_id,method_code,revision)
);

CREATE FUNCTION nutrition.check_cooking_trial() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF TG_OP <> 'INSERT' THEN RAISE EXCEPTION 'Append a new cooking revision instead'; END IF;
 IF NOT isfinite(NEW.reviewed_at) OR NEW.reviewed_at>now() OR NOT EXISTS (
 SELECT FROM nutrition.data_sources s WHERE s.id=NEW.source_id
 AND s.verified_at<=NEW.reviewed_at AND s.reuse_allowed AND s.retention_days IS NULL
 ) THEN RAISE EXCEPTION 'Unverified or restricted cooking source' USING ERRCODE='23514'; END IF;
 IF EXISTS (SELECT FROM jsonb_each(NEW.retention) f
 LEFT JOIN nutrition.nutrients n ON n.code=f.key AND n.active
 WHERE n.id IS NULL OR f.key='WATER' OR CASE WHEN jsonb_typeof(f.value)='number'
 THEN (f.value::numeric NOT BETWEEN 0 AND 1 OR scale(f.value::numeric)>6) ELSE true END)
 THEN RAISE EXCEPTION 'Invalid nutrient retention' USING ERRCODE='23514'; END IF;
 IF NOT EXISTS (
 SELECT FROM nutrition.v_eligible_profiles p JOIN food.ingredients i ON i.id=p.ingredient_id
 JOIN food.units u ON u.id=p.basis_unit_id
 WHERE p.id=NEW.profile_id AND i.preparation_state IN ('RAW','DRY')
 AND i.measurement_basis='EDIBLE_WEIGHT' AND u.code='G' AND p.basis_quantity=100
 ) THEN RAISE EXCEPTION 'Expected eligible raw or dry profile per 100 g' USING ERRCODE='23514'; END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER cooking_guard BEFORE INSERT OR UPDATE OR DELETE ON nutrition.cooking_trials
FOR EACH ROW EXECUTE FUNCTION nutrition.check_cooking_trial();

-- Evaluate an explicitly pinned revision. Recheck both sources on every read.
CREATE FUNCTION nutrition.cooking_estimate(trial uuid, grams numeric, input_state text)
RETURNS TABLE(raw_g numeric,cooked_g numeric,mass_delta_g numeric,water_delta_g numeric,
 nutrient text,unit text,total numeric,per_100g numeric,coverage text)
LANGUAGE plpgsql STABLE AS $$
DECLARE t nutrition.cooking_trials%ROWTYPE; r numeric; c numeric; w numeric;
BEGIN
 IF grams IS NULL OR grams<=0 OR grams>1000000 OR scale(grams)>6
 OR input_state IS NULL OR input_state NOT IN ('UNCOOKED','COOKED')
 THEN RAISE EXCEPTION 'Invalid mass or state' USING ERRCODE='22023'; END IF;
 SELECT a.* INTO t FROM nutrition.cooking_trials a
 JOIN nutrition.v_eligible_profiles p ON p.id=a.profile_id
 JOIN food.ingredients i ON i.id=p.ingredient_id
 JOIN food.units b ON b.id=p.basis_unit_id
 JOIN nutrition.data_sources s ON s.id=a.source_id
 WHERE a.id=trial AND s.storage_allowed AND s.reuse_allowed AND s.verified_at<=now()
 AND s.retention_days IS NULL AND i.preparation_state IN ('RAW','DRY')
 AND i.measurement_basis='EDIBLE_WEIGHT' AND b.code='G' AND p.basis_quantity=100;
 IF NOT FOUND THEN RAISE EXCEPTION 'Unavailable cooking trial' USING ERRCODE='22023'; END IF;
 r:=CASE WHEN input_state='UNCOOKED' THEN grams ELSE grams*t.raw_g/t.cooked_g END;
 c:=CASE WHEN input_state='COOKED' THEN grams ELSE grams*t.cooked_g/t.raw_g END;
 SELECT v.amount INTO w FROM nutrition.nutrient_values v JOIN nutrition.nutrients n ON n.id=v.nutrient_id
 JOIN food.units u ON u.id=v.unit_id WHERE v.profile_id=t.profile_id AND n.code='WATER'
 AND n.active AND u.active AND u.code='G' AND v.coverage='COMPLETE';
 RETURN QUERY
 WITH amounts AS (
 SELECT n.code AS key,u.code AS symbol,
 CASE WHEN n.code='WATER' AND u.code='G' THEN c*t.cooked_water_per_100g/100
 WHEN n.code<>'WATER' AND v.coverage='COMPLETE'
 THEN r*v.amount*(t.retention->>n.code)::numeric/100 END AS qty
 FROM nutrition.nutrients n JOIN food.units u ON u.id=n.canonical_unit_id AND u.active
 LEFT JOIN nutrition.nutrient_values v ON v.profile_id=t.profile_id AND v.nutrient_id=n.id AND v.unit_id=u.id
 WHERE n.active)
 SELECT round(r,6),round(c,6),round(c-r,6),round((c*t.cooked_water_per_100g-r*w)/100,6),
 key,symbol,round(qty,6),round(qty*100/c,6),
 CASE WHEN qty IS NULL THEN 'UNKNOWN' ELSE 'ESTIMATED' END FROM amounts ORDER BY key;
END $$;
