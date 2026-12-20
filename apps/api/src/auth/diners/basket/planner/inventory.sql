-- Emit base-unit demand per meal, retaining twelve decimal places from the
-- product of two six-place inputs. Slot order has already been validated.
WITH lines AS (
 SELECT m.n,meal.slot,(x->>'ingredient')::uuid AS ingredient,
 (x->>'unit')::uuid AS unit_id,(x->>'amount')::numeric AS amount,
 coalesce((meal.doc->>'date')::date,(transaction_timestamp() AT TIME ZONE 'Asia/Kuwait')::date+
 ((meal.doc->>'day')::int-1)) AS planned
 FROM jsonb_array_elements($1::text::jsonb) WITH ORDINALITY m(doc,n)
 CROSS JOIN LATERAL jsonb_array_elements(m.doc) WITH ORDINALITY meal(doc,slot)
 CROSS JOIN LATERAL jsonb_array_elements(meal.doc->'ingredients') x
)
SELECT l.n,l.slot,l.ingredient,to_char(l.planned,'YYYY-MM-DD'),
 trim_scale(sum(l.amount*u.factor_to_base)*1000000000000)::text
FROM lines l JOIN food.units u ON u.id=l.unit_id
GROUP BY l.n,l.slot,l.ingredient,l.planned ORDER BY l.n,l.planned,l.slot,l.ingredient
