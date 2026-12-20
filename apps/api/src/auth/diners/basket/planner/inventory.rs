//! Each candidate has its own stock balance. No plan evaluation writes inventory.
use super::*;
use std::collections::BTreeMap;

const SCALE: i128 = 1_000_000_000_000;
fn decimal(n: i128) -> String {
    let text = format!("{}.{:012}", n / SCALE, n % SCALE);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
fn scaled(text: &str) -> Option<i128> {
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    if part.len() > 12
        || !whole
            .bytes()
            .chain(part.bytes())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    format!("{whole}{part:0<12}").parse().ok()
}
type Demand = (i64, i64, Uuid, String, String);
type Stock = (Uuid, Uuid, Uuid, String, Option<String>, i64);
struct Lot {
    id: Uuid,
    unit: Uuid,
    amount: i128,
    expires: Option<String>,
    revision: i64,
}
pub(super) struct OptionSet {
    pub index: usize,
    pub needs: Vec<Value>,
    pub report: Value,
}

fn report(gross: &[Value], allocations: &[Value], mode: &str) -> Value {
    json!({"mode":mode,"gross_requirements":gross,"allocations":allocations,"reserved":false})
}

pub(super) async fn candidates(
    tx: &mut Tx,
    h: Uuid,
    menus: &[Vec<&Meal>],
    slots: &[calendar::Slot],
    gross: &[Vec<Value>],
    supported: &[bool],
) -> Result<Option<Vec<OptionSet>>, Failure> {
    let raw: Vec<Vec<_>> = menus
        .iter()
        .map(|menu| {
            menu.iter()
                .zip(slots)
                .map(|(m, s)| json!({"day":s.day,"date":s.date,"ingredients":m.ingredients}))
                .collect()
        })
        .collect();
    let demand = sqlx::query_as::<_, Demand>(include_str!("inventory.sql"))
        .bind(json!(raw).to_string())
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
    let ids: Vec<_> = demand
        .iter()
        .map(|row| row.2)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let today = sqlx::query_scalar::<_, String>(
        "SELECT to_char(transaction_timestamp() AT TIME ZONE 'Asia/Kuwait','YYYY-MM-DD')",
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    let stock = sqlx::query_as::<_, Stock>(
        "SELECT s.ingredient_id,s.id,s.unit_id,trim_scale(s.quantity*1000000000000)::text,
 to_char(s.expires_on,'YYYY-MM-DD'),s.revision FROM household.pantry_stock s
 JOIN food.v_active_ingredients a ON a.id=s.ingredient_id
 WHERE s.household_id=$1 AND s.ingredient_id=ANY($2::uuid[]) AND s.quantity>0
 AND (s.expires_on IS NULL OR s.expires_on>=$3::text::date)
 AND NOT EXISTS(SELECT FROM household.pantry_imports i WHERE i.stock_id=s.id AND i.shortfall>0)
 ORDER BY s.ingredient_id,s.expires_on NULLS LAST,s.id LIMIT 2049",
    )
    .bind(h)
    .bind(ids)
    .bind(&today)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    if stock.len() > 2048 {
        return Ok(None);
    }
    let mut lots: BTreeMap<Uuid, Vec<Lot>> = BTreeMap::new();
    for (food, id, unit, raw, expires, revision) in stock {
        let amount = raw.parse().map_err(|_| Failure::Unavailable)?;
        lots.entry(food).or_default().push(Lot {
            id,
            unit,
            amount,
            expires,
            revision,
        });
    }
    let mut by_menu = vec![Vec::new(); menus.len()];
    for (n, slot, food, date, raw) in demand {
        let Ok(amount) = raw.parse::<i128>() else {
            return Ok(None);
        };
        by_menu[n as usize - 1].push((slot, food, date, amount));
    }
    let mut options = Vec::new();
    let mut work = 0usize;
    for (index, rows) in by_menu.into_iter().enumerate() {
        let all = &gross[index];
        if !supported[index] || all.is_empty() {
            continue;
        }
        let mut amounts = BTreeMap::new();
        for line in all {
            let food = parse_id(line["ingredient"].as_str().ok_or(Failure::Unavailable)?)?;
            let unit = parse_id(line["unit"].as_str().ok_or(Failure::Unavailable)?)?;
            let Some(amount) = line["amount"].as_str().and_then(scaled) else {
                return Ok(None);
            };
            amounts.insert(food, (unit, amount));
        }
        let mut used = BTreeMap::<Uuid, i128>::new();
        let mut allocations = Vec::new();
        for (slot, food, date, mut need) in rows {
            if date < today {
                continue;
            }
            let Some(available) = lots.get(&food) else {
                continue;
            };
            let (unit, balance) = amounts.get_mut(&food).ok_or(Failure::Unavailable)?;
            for lot in available {
                if need == 0 {
                    break;
                }
                work += 1;
                if work > 100_000 {
                    return Ok(None);
                }
                if lot.unit != *unit || lot.expires.as_ref().is_some_and(|end| end < &date) {
                    continue;
                }
                let taken = used.entry(lot.id).or_default();
                let share = need.min(lot.amount - *taken);
                if share <= 0 {
                    continue;
                }
                if share > *balance {
                    return Err(Failure::Unavailable);
                }
                *taken += share;
                *balance -= share;
                need -= share;
                allocations.push(
                    json!({"date":date,"meal_position":slot,"ingredient":food.to_string(),
 "unit":unit.to_string(),"amount":decimal(share),"stock_id":lot.id.to_string(),
 "revision":lot.revision,"expires_on":lot.expires}),
                );
            }
        }
        let net:Vec<_>=amounts.into_iter().filter(|(_,(_,q))|*q>0).map(|(food,(unit,q))|
 json!({"ingredient":food.to_string(),"unit":unit.to_string(),"amount":decimal(q)})).collect();
        let fallback = !allocations.is_empty();
        options.push(OptionSet {
            index,
            needs: net,
            report: report(all, &allocations, "PANTRY_FIRST"),
        });
        // Keeping the original demand can preserve a branch minimum or delivery waiver.
        if fallback {
            options.push(OptionSet {
                index,
                needs: all.clone(),
                report: report(all, &[], "BUY_FULL"),
            });
        }
    }
    Ok(Some(options))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_base_units() {
        for (amount, text) in [
            (0, "0"),
            (1, "0.000000000001"),
            (SCALE, "1"),
            (1250 * SCALE + 1_000_000_000, "1250.001"),
        ] {
            assert_eq!(decimal(amount), text);
            assert_eq!(scaled(text), Some(amount));
        }
        assert_eq!(scaled("1.0000000000001"), None);
    }
}
