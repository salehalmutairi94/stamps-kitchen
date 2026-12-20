WITH target AS (
 SELECT i.id AS ingredient,i.item_type_id,i.base_unit_id
 FROM food.ingredients i JOIN food.v_active_ingredients a ON a.id=i.id WHERE i.id=$3 AND $4::uuid IS NULL
 UNION ALL
 SELECT NULL::uuid,t.id,t.base_unit_id
 FROM grocery.v_active_item_types t WHERE t.id=$4 AND NOT t.is_edible AND $3::uuid IS NULL
), resolved AS (
 SELECT t.*,b.dimension,trim_scale($5::text::numeric*u.factor_to_base) AS amount,
 CASE WHEN $7::text IS NOT NULL AND pg_input_is_valid($7::text,'date') THEN $7::text::date END AS expiry
 FROM target t JOIN food.units b ON b.id=t.base_unit_id AND b.active AND b.factor_to_base=1
 JOIN food.units u ON u.id=$6 AND u.active AND u.dimension=b.dimension
 WHERE $2::uuid IS NULL OR EXISTS(SELECT FROM household.pantry_locations l
 WHERE l.id=$2 AND l.household_id=$1 AND l.edible=(t.ingredient IS NOT NULL))
)
INSERT INTO household.pantry_stock(household_id,location_id,ingredient_id,item_type_id,unit_id,dimension,quantity,expires_on,created_by)
SELECT $1,$2,ingredient,item_type_id,base_unit_id,dimension,amount,expiry,$8 FROM resolved
WHERE amount>0 AND amount<1000000000000 AND scale(amount)<=6
AND (dimension<>'COUNT' OR amount=trunc(amount))
AND ($7::text IS NULL OR (expiry IS NOT NULL AND to_char(expiry,'YYYY-MM-DD')=$7::text))
RETURNING id
