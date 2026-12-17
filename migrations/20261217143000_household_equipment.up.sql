CREATE TABLE food.equipment (
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 code text UNIQUE NOT NULL CHECK(code ~ '^[A-Z][A-Z0-9_]*$'),
 name_en text NOT NULL CHECK(btrim(name_en)<>''),
 name_ar text NOT NULL CHECK(btrim(name_ar)<>''),
 is_powered boolean NOT NULL,
 capabilities text[] NOT NULL CHECK(cardinality(capabilities)>0 AND array_position(capabilities,NULL) IS NULL),
 active boolean NOT NULL DEFAULT true
);
INSERT INTO food.equipment(code,name_en,name_ar,is_powered,capabilities) VALUES
('STOVETOP','Stovetop','طباخ',true,'{STOVETOP_HEAT}'),
('OVEN','Oven','فرن',true,'{BAKE,ROAST}'),
('MICROWAVE','Microwave','ميكروويف',true,'{MICROWAVE}'),
('AIR_FRYER','Air fryer','قلاية هوائية',true,'{AIR_FRY}'),
('ELECTRIC_GRILL','Electric grill','شواية كهربائية',true,'{GRILL}'),
('RICE_COOKER','Rice cooker','طباخة رز',true,'{COOK_RICE}'),
('ELECTRIC_PRESSURE_COOKER','Electric pressure cooker','قدر ضغط كهربائي',true,'{PRESSURE_COOK}'),
('SLOW_COOKER','Slow cooker','قدر طبخ بطيء',true,'{SLOW_COOK}'),
('ELECTRIC_STEAMER','Electric steamer','جهاز طبخ بالبخار',true,'{STEAM}'),
('KETTLE','Electric kettle','غلاية ماء كهربائية',true,'{BOIL_WATER}'),
('TOASTER','Toaster','محمصة خبز',true,'{TOAST}'),
('BLENDER','Blender','خلاط',true,'{BLEND}'),
('HAND_BLENDER','Hand blender','خلاط يدوي كهربائي',true,'{IMMERSION_BLEND}'),
('FOOD_PROCESSOR','Food processor','محضرة طعام',true,'{PROCESS,CHOP}'),
('STAND_MIXER','Stand mixer','عجانة كهربائية',true,'{MIX,KNEAD}'),
('JUICER','Electric juicer','عصارة كهربائية',true,'{JUICE}'),
('REFRIGERATOR','Refrigerator','ثلاجة',true,'{CHILL}'),
('FREEZER','Freezer','فريزر',true,'{FREEZE}'),
('KNIFE','Kitchen knife','سكين مطبخ',false,'{CUT,CHOP}'),
('CUTTING_BOARD','Cutting board','لوح تقطيع',false,'{CUTTING_SURFACE}'),
('BOWL','Mixing bowl','وعاء خلط',false,'{HOLD,MIX}'),
('WHISK','Manual whisk','مضرب يدوي',false,'{WHISK}'),
('GRATER','Grater','مبشرة',false,'{GRATE}'),
('PEELER','Peeler','مقشرة',false,'{PEEL}'),
('POT','Cooking pot','قدر طبخ',false,'{POT}'),
('PAN','Frying pan','مقلاة',false,'{PAN}'),
('BAKING_TRAY','Baking tray','صينية فرن',false,'{TRAY}'),
('STRAINER','Strainer','مصفاة',false,'{STRAIN}');
CREATE TABLE household.equipment_settings(
 household_id uuid PRIMARY KEY REFERENCES household.households(id),
 mode text NOT NULL CHECK(mode IN ('AUTOMATIC','SELECTED_ONLY','NO_APPLIANCES')),
 revision bigint NOT NULL CHECK(revision>0)
);
CREATE TABLE household.equipment_items(
 household_id uuid NOT NULL REFERENCES household.equipment_settings(household_id),
 equipment_id uuid NOT NULL REFERENCES food.equipment(id),
 PRIMARY KEY(household_id,equipment_id)
);

-- Validate the final transaction state so replacement can clear and refill.
CREATE FUNCTION household.check_equipment() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE h uuid;
BEGIN
 IF TG_OP='DELETE' THEN h:=OLD.household_id; ELSE h:=NEW.household_id; END IF;
 IF TG_OP='UPDATE' AND OLD.household_id<>NEW.household_id THEN
  RAISE EXCEPTION 'Equipment scope is immutable' USING ERRCODE='23514';
 END IF;
 IF EXISTS(SELECT FROM household.equipment_settings s WHERE s.household_id=h AND
 ((s.mode='SELECTED_ONLY') <> EXISTS(SELECT FROM household.equipment_items i WHERE i.household_id=h))) THEN
  RAISE EXCEPTION 'Equipment mode and selection disagree' USING ERRCODE='23514';
 END IF;
 RETURN NULL;
END $$;
CREATE CONSTRAINT TRIGGER equipment_mode_guard AFTER INSERT OR UPDATE ON household.equipment_settings
 DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION household.check_equipment();
CREATE CONSTRAINT TRIGGER equipment_item_guard AFTER INSERT OR UPDATE OR DELETE ON household.equipment_items
 DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION household.check_equipment();

-- Evaluate one variant at a time. Optional equipment is never passed here.
CREATE FUNCTION household.equipment_compatible(h uuid,required_ids uuid[]) RETURNS boolean
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 SELECT required_ids IS NOT NULL AND EXISTS(SELECT FROM household.households WHERE id=h)
 AND NOT EXISTS(
 SELECT FROM unnest(required_ids) AS req(id)
 LEFT JOIN food.equipment e ON e.id=req.id AND e.active
 LEFT JOIN household.equipment_settings s ON s.household_id=h
 LEFT JOIN household.equipment_items i ON i.household_id=h AND i.equipment_id=req.id
 WHERE e.id IS NULL OR (s.mode='NO_APPLIANCES' AND e.is_powered)
 OR (s.mode='SELECTED_ONLY' AND i.equipment_id IS NULL))
$$;
REVOKE ALL ON food.equipment,household.equipment_settings,household.equipment_items FROM PUBLIC;
REVOKE ALL ON FUNCTION household.equipment_compatible(uuid,uuid[]), household.check_equipment() FROM PUBLIC;
