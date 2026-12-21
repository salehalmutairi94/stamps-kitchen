-- Account for activity on the date it was recorded in Kuwait.
WITH period AS (
 SELECT make_date($3,$4,1)::timestamp AS start_local
), bounds AS (
 SELECT (CASE WHEN $3=1 AND $4=1 THEN start_local ELSE start_local - interval '1 month' END)
        AT TIME ZONE 'Asia/Kuwait' AS scan_lo,
 start_local AT TIME ZONE 'Asia/Kuwait' AS lo,
 (start_local + interval '1 month') AT TIME ZONE 'Asia/Kuwait' AS hi FROM period
), visible AS (
 SELECT id FROM household.shopping_lists WHERE household_id=$1 AND (author_id=$2 OR shared)
), activity AS (
 SELECT p.list_id,p.recorded_at,'PURCHASE' AS kind,p.paid_fils AS goods,coalesce(p.delivery_fils,0) AS delivery
 FROM visible l JOIN household.shopping_purchases p ON p.list_id=l.id
 CROSS JOIN bounds b WHERE p.recorded_at>=b.scan_lo AND p.recorded_at<b.hi
 UNION ALL
 -- Adjustment rows store resulting balances. Look back across the period boundary.
 SELECT e.list_id,e.recorded_at,e.kind,e.paid_fils-coalesce(prev.paid_fils,p.paid_fils),
 e.delivery_fils-coalesce(prev.delivery_fils,p.delivery_fils,0)
 FROM visible l JOIN household.trip_events e ON e.list_id=l.id
 JOIN household.shopping_purchases p ON p.id=e.purchase_id AND p.list_id=e.list_id
 LEFT JOIN LATERAL (
 SELECT x.paid_fils,x.delivery_fils FROM household.trip_events x
 WHERE x.purchase_id=e.purchase_id AND x.list_id=e.list_id AND x.list_version<e.list_version
 ORDER BY x.list_version DESC LIMIT 1
 ) prev ON true
 CROSS JOIN bounds b WHERE e.kind IN ('CORRECTION','REFUND') AND e.recorded_at>=b.scan_lo AND e.recorded_at<b.hi
), two_months AS (
 SELECT *,goods::numeric+delivery AS delta,(recorded_at AT TIME ZONE 'Asia/Kuwait')::date AS day FROM activity
), previous_totals AS (
 SELECT count(*) AS entries, coalesce(sum(delta),0) AS net,
        coalesce(sum(goods),0) AS goods_net, coalesce(sum(delivery),0) AS delivery_net
 FROM two_months CROSS JOIN bounds WHERE recorded_at < lo
), ledger AS (
 -- Keep all existing budget and weekly calculations within the requested month.
 SELECT m.* FROM two_months m CROSS JOIN bounds WHERE recorded_at >= lo
), daily AS (
 SELECT day,sum(delta) AS net FROM ledger GROUP BY day
), calendar AS (
 SELECT start_local::date AS first_day,
        (start_local + interval '1 month')::date - 1 AS last_day
 FROM period
), comparison_dates AS (
 SELECT first_day, (first_day - interval '1 month')::date AS prior_start,
        last_day, (statement_timestamp() AT TIME ZONE 'Asia/Kuwait')::date AS today
 FROM calendar
 WHERE first_day > date '0001-01-01'
), matched_window AS (
 -- Compare only complete calendar days present in both months.
 SELECT first_day, prior_start,
        least(today - first_day, last_day - first_day + 1, first_day - prior_start) AS n
 FROM comparison_dates WHERE today > first_day
), matched AS (
 SELECT w.first_day, w.prior_start, w.n,
        count(m.day) FILTER (WHERE m.day >= w.first_day) AS entries,
        count(m.day) FILTER (WHERE m.day < w.first_day) AS prior_entries,
        coalesce(sum(m.delta) FILTER (WHERE m.day >= w.first_day),0) AS current_net,
        coalesce(sum(m.delta) FILTER (WHERE m.day < w.first_day),0) AS prior_net
 FROM matched_window w LEFT JOIN two_months m
   ON (m.day >= w.first_day AND m.day < w.first_day + w.n)
   OR (m.day >= w.prior_start AND m.day < w.prior_start + w.n)
 GROUP BY w.first_day,w.prior_start,w.n
), running AS (
 -- Inactive dates do not change the closing balance.
 SELECT day, net, sum(net) OVER (ORDER BY day) AS spent
 FROM daily
), weekly AS (
 -- Anchor to Sunday, clipping partial weeks to this month.
 SELECT greatest(first_day, anchor) AS starts,
        least(last_day, anchor + 6) AS ends,
        coalesce(sum(d.net), 0) AS net
 FROM calendar
 CROSS JOIN LATERAL generate_series(0, 5) AS offsets(n)
 CROSS JOIN LATERAL (
   SELECT first_day - extract(dow FROM first_day)::int + n * 7 AS anchor
 ) AS week_start
 LEFT JOIN daily d ON d.day BETWEEN anchor AND anchor + 6
 WHERE anchor <= last_day
 GROUP BY 1, 2
), balances AS (
 SELECT starts, ends, net, sum(net) OVER (ORDER BY starts) AS spent
 FROM weekly
), totals AS (
 SELECT count(DISTINCT list_id) AS lists,count(*) AS entries,
 coalesce(sum(delta) FILTER(WHERE kind='PURCHASE'),0) AS gross,
 coalesce(sum(delta) FILTER(WHERE kind='CORRECTION'),0) AS corrections,
 coalesce(-sum(delta) FILTER(WHERE kind='REFUND'),0) AS refunds,
 coalesce(sum(goods),0) AS goods_net,coalesce(sum(delivery),0) AS delivery_net,
 coalesce(sum(delta),0) AS net FROM ledger
), guide AS (
 -- Today's recorded spending is already included in the monthly net.
 SELECT today, last_day, last_day - today + 1 AS days_left,
        greatest($5::bigint - totals.net, 0) AS available
 FROM comparison_dates CROSS JOIN totals
 WHERE today BETWEEN first_day AND last_day
)
SELECT jsonb_build_object('year',$3,'month',$4,'time_zone','Asia/Kuwait','currency','KWD',
 'daily_guide',(SELECT jsonb_build_object(
   'as_of_date',to_char(today,'YYYY-MM-DD'),
   'end_date',to_char(last_day,'YYYY-MM-DD'),
   'days_left',days_left,
   'available_fils',available::text,
   'per_day_fils',div(available,days_left)::text,
   'remainder_fils',mod(available,days_left)::text) FROM guide),
 'matched_period',(SELECT jsonb_build_object(
   'day_count',n,
   'start_date',to_char(first_day,'YYYY-MM-DD'),
   'end_date',to_char(first_day+n-1,'YYYY-MM-DD'),
   'previous_start_date',to_char(prior_start,'YYYY-MM-DD'),
   'previous_end_date',to_char(prior_start+n-1,'YYYY-MM-DD'),
   'entry_count',entries,'previous_entry_count',prior_entries,
   'net_fils',current_net::text,'previous_net_fils',prior_net::text,
   'change_fils',(current_net-prior_net)::text) FROM matched),
 'previous_month',CASE WHEN $3=1 AND $4=1 THEN NULL ELSE (
   SELECT jsonb_build_object(
     'year',CASE WHEN $4=1 THEN $3-1 ELSE $3 END,
     'month',CASE WHEN $4=1 THEN 12 ELSE $4-1 END,
     'entry_count',p.entries,'net_fils',p.net::text,
     'goods_net_fils',p.goods_net::text,'delivery_net_fils',p.delivery_net::text,
     'change_fils',(totals.net-p.net)::text)
   FROM previous_totals p
 ) END,
 'scope','OWN_AND_SHARED','active_lists',lists,'entry_count',entries,
 'budget_fils',$5::bigint::text,'gross_fils',gross::text,'correction_delta_fils',corrections::text,
 'refund_fils',refunds::text,'goods_net_fils',goods_net::text,'delivery_net_fils',delivery_net::text,
 'net_fils',net::text,'balance_fils',($5::bigint-net)::text,
 'status',CASE WHEN net>$5::bigint THEN 'OVER' WHEN net=$5::bigint THEN 'AT_LIMIT' ELSE 'UNDER' END,
 'first_over_budget_date',(SELECT to_char(min(day),'YYYY-MM-DD') FROM running WHERE spent > $5::bigint),
 'weeks',(SELECT jsonb_agg(jsonb_build_object(
   'start_date',to_char(starts,'YYYY-MM-DD'),'end_date',to_char(ends,'YYYY-MM-DD'),
   'net_fils',net::text,'cumulative_net_fils',spent::text,
   'balance_fils',($5::bigint-spent)::text) ORDER BY starts) FROM balances),
 'days',coalesce((SELECT jsonb_agg(jsonb_build_object('date',to_char(day,'YYYY-MM-DD'),
 'net_fils',net::text) ORDER BY day) FROM daily),'[]'::jsonb))::text FROM totals
