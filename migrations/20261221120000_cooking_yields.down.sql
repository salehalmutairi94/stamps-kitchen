DO $$
BEGIN
 LOCK TABLE nutrition.cooking_trials IN ACCESS EXCLUSIVE MODE;
 IF EXISTS(SELECT FROM nutrition.cooking_trials) THEN
 RAISE EXCEPTION 'Refusing to discard cooking evidence'; END IF;
END $$;
DROP FUNCTION nutrition.cooking_estimate(uuid,numeric,text);
DROP TABLE nutrition.cooking_trials;
DROP FUNCTION nutrition.check_cooking_trial();
