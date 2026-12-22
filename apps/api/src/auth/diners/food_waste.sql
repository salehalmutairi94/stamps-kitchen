WITH period AS (
 SELECT make_date($2,$3,1) AS starts,
        (statement_timestamp() AT TIME ZONE 'Asia/Kuwait')::date AS today
), bounds AS (
 SELECT starts,today,(starts + interval '1 month')::date AS ends,
 CASE WHEN starts>date '0001-01-01' THEN (starts - interval '1 month')::date ELSE starts END AS prior
 FROM period
), windows AS (
 SELECT *,least(today-starts,ends-starts,starts-prior) AS n FROM bounds
), activity AS (
 SELECT m.unit_id,s.ingredient_id,m.kind,-m.delta AS amount,
        (m.recorded_at AT TIME ZONE 'Asia/Kuwait')::date AS day
 FROM household.pantry_movements m
 JOIN household.pantry_stock s ON s.id=m.stock_id AND s.household_id=m.household_id
 CROSS JOIN windows w
 WHERE m.household_id=$1 AND s.edible AND m.kind IN ('CONSUME','WASTE','SPOILAGE')
 AND m.recorded_at >= ((CASE WHEN w.n>0 THEN w.prior ELSE w.starts END)::timestamp AT TIME ZONE 'Asia/Kuwait')
 AND m.recorded_at < (w.ends::timestamp AT TIME ZONE 'Asia/Kuwait')
), comparison AS (
 SELECT a.unit_id,a.ingredient_id,day>=starts AS is_current,count(*) AS entries,
 coalesce(sum(amount) FILTER (WHERE kind='CONSUME'),0) AS consumed,
 coalesce(sum(amount) FILTER (WHERE kind='WASTE'),0) AS wasted,
 coalesce(sum(amount) FILTER (WHERE kind='SPOILAGE'),0) AS spoiled
 FROM activity a CROSS JOIN windows
 WHERE n>0 AND ((day>=prior AND day<prior+n) OR (day>=starts AND day<starts+n))
 GROUP BY a.unit_id,a.ingredient_id,day>=starts
), ingredient_pairs AS (
 SELECT unit_id,ingredient_id,
 coalesce(sum(entries) FILTER (WHERE is_current),0) AS entries,
 coalesce(sum(entries) FILTER (WHERE NOT is_current),0) AS prior_entries,
 coalesce(sum(consumed) FILTER (WHERE is_current),0) AS consumed,
 coalesce(sum(consumed) FILTER (WHERE NOT is_current),0) AS prev_consumed,
 coalesce(sum(wasted) FILTER (WHERE is_current),0) AS wasted,
 coalesce(sum(wasted) FILTER (WHERE NOT is_current),0) AS prev_waste,
 coalesce(sum(spoiled) FILTER (WHERE is_current),0) AS spoiled,
 coalesce(sum(spoiled) FILTER (WHERE NOT is_current),0) AS prev_spoil
 FROM comparison GROUP BY unit_id,ingredient_id
), changes AS (
 SELECT *,wasted+spoiled-prev_waste-prev_spoil AS difference
 FROM ingredient_pairs
), ordered_changes AS (
 SELECT *,row_number() OVER (
   PARTITION BY unit_id ORDER BY abs(difference) DESC,ingredient_id
 ) AS position_in_unit
 FROM changes
), paired AS (
 SELECT unit_id,sum(entries) AS entries,sum(prior_entries) AS prior_entries,
 sum(consumed) AS consumed,sum(prev_consumed) AS prev_consumed,
 sum(wasted) AS wasted,sum(prev_waste) AS prev_waste,
 sum(spoiled) AS spoiled,sum(prev_spoil) AS prev_spoil,
 count(*) FILTER (WHERE difference<>0) AS changed_count,
 trim_scale(coalesce(sum(difference) FILTER (WHERE position_in_unit>5),0))::text AS remaining_change,
 coalesce(jsonb_agg(jsonb_build_object(
   'ingredient_id',ingredient_id,'entry_count',entries,'previous_entry_count',prior_entries,
   'discarded',trim_scale(wasted+spoiled)::text,
   'previous_discarded',trim_scale(prev_waste+prev_spoil)::text,
   'wasted_change',trim_scale(wasted-prev_waste)::text,
   'spoiled_change',trim_scale(spoiled-prev_spoil)::text,
   'discarded_change',trim_scale(difference)::text
 ) ORDER BY position_in_unit) FILTER (WHERE position_in_unit<=5 AND difference<>0),'[]'::jsonb) AS top_changes
 FROM ordered_changes GROUP BY unit_id
), share_totals AS (
 SELECT *,wasted+spoiled AS loss,prev_waste+prev_spoil AS prev_loss
 FROM paired
), shares AS (
 -- Exact nearest basis point, including half ties. Missing observations stay null.
 SELECT *,
 div(20000*loss+(consumed+loss),nullif(2*(consumed+loss),0))::int AS current_bps,
 div(20000*prev_loss+(prev_consumed+prev_loss),nullif(2*(prev_consumed+prev_loss),0))::int AS previous_bps
 FROM share_totals
), daily AS (
 SELECT unit_id,day,count(*) AS entries,
 coalesce(sum(amount) FILTER (WHERE kind='CONSUME'),0) AS consumed,
 coalesce(sum(amount) FILTER (WHERE kind='WASTE'),0) AS wasted,
 coalesce(sum(amount) FILTER (WHERE kind='SPOILAGE'),0) AS spoiled
 FROM activity CROSS JOIN windows WHERE day>=starts
 GROUP BY unit_id,day
), day_totals AS (
 SELECT *,wasted+spoiled AS lost,
 sum(wasted+spoiled) OVER (PARTITION BY unit_id ORDER BY day) AS running_loss
 FROM daily
), timeline AS (
 SELECT unit_id,count(*) FILTER (WHERE lost>0) AS loss_days,
 jsonb_agg(jsonb_build_object(
   'date',to_char(day,'YYYY-MM-DD'),'entry_count',entries,
   'consumed',trim_scale(consumed)::text,'wasted',trim_scale(wasted)::text,
   'spoiled',trim_scale(spoiled)::text,'discarded',trim_scale(lost)::text,
   'cumulative_discarded',trim_scale(running_loss)::text,
   'discarded_share_bps',div(20000*lost+(consumed+lost),nullif(2*(consumed+lost),0))::int
 ) ORDER BY day) AS days
 FROM day_totals GROUP BY unit_id
), ingredients AS (
 SELECT unit_id,ingredient_id,count(*) AS events,
 coalesce(sum(amount) FILTER (WHERE kind='CONSUME'),0) AS consumed,
 coalesce(sum(amount) FILTER (WHERE kind='WASTE'),0) AS wasted,
 coalesce(sum(amount) FILTER (WHERE kind='SPOILAGE'),0) AS spoiled
 FROM activity CROSS JOIN windows WHERE day>=starts
 GROUP BY unit_id,ingredient_id
), ranked AS (
 SELECT *,wasted+spoiled AS lost,
 row_number() OVER (PARTITION BY unit_id ORDER BY wasted+spoiled DESC,ingredient_id) AS pos
 FROM ingredients
), summary AS (
 SELECT unit_id,sum(events) AS entries,
 trim_scale(sum(consumed))::text AS consumed,trim_scale(sum(wasted))::text AS wasted,
 trim_scale(sum(spoiled))::text AS spoiled,trim_scale(sum(lost))::text AS discarded,
 div(20000*sum(lost)+sum(consumed+lost),nullif(2*sum(consumed+lost),0))::int AS share_bps,
 count(*) FILTER (WHERE lost>0) AS affected,
 coalesce(jsonb_agg(jsonb_build_object('ingredient_id',ingredient_id,
 'wasted',trim_scale(wasted)::text,'spoiled',trim_scale(spoiled)::text,
 'discarded',trim_scale(lost)::text) ORDER BY pos)
 FILTER (WHERE pos<=5 AND lost>0),'[]'::jsonb) AS top_losses
 FROM ranked GROUP BY unit_id
)
SELECT jsonb_build_object('year',$2,'month',$3,'time_zone','Asia/Kuwait',
 'matched_period',(SELECT jsonb_build_object('day_count',n,
 'start_date',to_char(starts,'YYYY-MM-DD'),'end_date',to_char(starts+n-1,'YYYY-MM-DD'),
 'previous_start_date',to_char(prior,'YYYY-MM-DD'),'previous_end_date',to_char(prior+n-1,'YYYY-MM-DD'),
 'units',(SELECT coalesce(jsonb_agg(jsonb_build_object(
 'consumed',trim_scale(p.consumed)::text,'previous_consumed',trim_scale(p.prev_consumed)::text,
 'discarded_share_bps',p.current_bps,'previous_discarded_share_bps',p.previous_bps,
 'share_change_bps',p.current_bps-p.previous_bps,
 'top_changes',p.top_changes,'changed_ingredients',p.changed_count,
 'other_discarded_change',p.remaining_change,
 'unit_id',p.unit_id,'unit',v.code,'entry_count',p.entries,'previous_entry_count',p.prior_entries,
 'wasted',trim_scale(p.wasted)::text,'previous_wasted',trim_scale(p.prev_waste)::text,
 'spoiled',trim_scale(p.spoiled)::text,'previous_spoiled',trim_scale(p.prev_spoil)::text,
 'discarded',trim_scale(p.wasted+p.spoiled)::text,
 'previous_discarded',trim_scale(p.prev_waste+p.prev_spoil)::text,
 'discarded_change',trim_scale(p.wasted+p.spoiled-p.prev_waste-p.prev_spoil)::text)
 ORDER BY v.code,p.unit_id),'[]'::jsonb) FROM shares p JOIN food.units v ON v.id=p.unit_id))
 FROM windows WHERE n>0),
 'units',coalesce(jsonb_agg(jsonb_build_object('unit_id',s.unit_id,'unit',u.code,
 'days',t.days,'loss_days',t.loss_days,
 'discarded_share_bps',s.share_bps,'entry_count',s.entries,'consumed',s.consumed,'wasted',s.wasted,'spoiled',s.spoiled,
 'discarded',s.discarded,'affected_ingredients',s.affected,'top_losses',s.top_losses)
 ORDER BY u.code,s.unit_id),'[]'::jsonb))::text
FROM summary s JOIN timeline t ON t.unit_id=s.unit_id JOIN food.units u ON u.id=s.unit_id
