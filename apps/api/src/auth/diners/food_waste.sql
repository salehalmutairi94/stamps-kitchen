WITH period AS (
 SELECT make_date($2,$3,1)::timestamp AS starts
), ingredients AS (
 SELECT m.unit_id,s.ingredient_id,count(*) AS events,
   coalesce(sum(-m.delta) FILTER (WHERE m.kind='CONSUME'),0) AS consumed,
   coalesce(sum(-m.delta) FILTER (WHERE m.kind='WASTE'),0) AS wasted,
   coalesce(sum(-m.delta) FILTER (WHERE m.kind='SPOILAGE'),0) AS spoiled
 FROM household.pantry_movements m
 JOIN household.pantry_stock s ON s.id=m.stock_id AND s.household_id=m.household_id
 CROSS JOIN period p
 WHERE m.household_id=$1 AND s.edible AND m.kind IN ('CONSUME','WASTE','SPOILAGE')
 AND m.recorded_at >= (p.starts AT TIME ZONE 'Asia/Kuwait')
 AND m.recorded_at < ((p.starts + interval '1 month') AT TIME ZONE 'Asia/Kuwait')
 GROUP BY m.unit_id,s.ingredient_id
), ranked AS (
 SELECT *,wasted+spoiled AS lost,
 row_number() OVER (PARTITION BY unit_id ORDER BY wasted+spoiled DESC,ingredient_id) AS pos
 FROM ingredients
), summary AS (
 SELECT unit_id,sum(events) AS entries,
 trim_scale(sum(consumed))::text AS consumed,trim_scale(sum(wasted))::text AS wasted,
 trim_scale(sum(spoiled))::text AS spoiled,trim_scale(sum(lost))::text AS discarded,
 count(*) FILTER (WHERE lost>0) AS affected,
 coalesce(jsonb_agg(jsonb_build_object('ingredient_id',ingredient_id,
 'wasted',trim_scale(wasted)::text,'spoiled',trim_scale(spoiled)::text,
 'discarded',trim_scale(lost)::text) ORDER BY pos)
 FILTER (WHERE pos<=5 AND lost>0),'[]'::jsonb) AS top_losses
 FROM ranked GROUP BY unit_id
)
SELECT jsonb_build_object('year',$2,'month',$3,'time_zone','Asia/Kuwait',
 'units',coalesce(jsonb_agg(jsonb_build_object('unit_id',s.unit_id,'unit',u.code,
 'entry_count',s.entries,'consumed',s.consumed,'wasted',s.wasted,'spoiled',s.spoiled,
 'discarded',s.discarded,'affected_ingredients',s.affected,'top_losses',s.top_losses)
 ORDER BY u.code,s.unit_id),'[]'::jsonb))::text
FROM summary s JOIN food.units u ON u.id=s.unit_id
