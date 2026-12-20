WITH current_lot AS (
 SELECT s.id,s.quantity,s.dimension,s.unit_id,s.expires_on,
 trim_scale($4::text::numeric*u.factor_to_base) AS amount
 FROM household.pantry_stock s JOIN food.units u ON u.id=$3 AND u.active AND u.dimension=s.dimension
 JOIN food.units b ON b.id=s.unit_id AND b.factor_to_base=1
 WHERE s.household_id=$1 AND s.id=$2
 FOR UPDATE OF s
), proposed AS (
 SELECT *,CASE $5::text WHEN 'ADD' THEN quantity+amount WHEN 'CORRECT' THEN amount
 ELSE quantity-amount END AS next_value FROM current_lot
 WHERE scale(amount)<=6 AND amount<1000000000000 AND (amount>0 OR $5='CORRECT')
 AND (dimension<>'COUNT' OR amount=trunc(amount))
 AND ($5 NOT IN ('ADD','CONSUME') OR expires_on IS NULL OR expires_on>=(statement_timestamp() AT TIME ZONE 'Asia/Kuwait')::date)
), changed AS (
 UPDATE household.pantry_stock s SET quantity=trim_scale(p.next_value),revision=s.revision+1
 FROM proposed p WHERE s.id=p.id AND p.next_value>=0 AND p.next_value<1000000000000 AND p.next_value<>p.quantity
 RETURNING s.household_id,s.id,s.revision,s.unit_id,p.quantity AS old_qty,s.quantity AS new_qty
)
INSERT INTO household.pantry_movements(household_id,stock_id,revision,actor_id,kind,unit_id,prior,balance)
SELECT household_id,id,revision,$6,$5,unit_id,old_qty,new_qty FROM changed
