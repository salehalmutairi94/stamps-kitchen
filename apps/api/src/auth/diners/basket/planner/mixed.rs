//! Pair two approved offers for one aggregate ingredient requirement.
//! Planner amounts are already normalized to base units with factor 1.
use super::*;
const PAIRS: &str = r"
WITH supply AS MATERIALIZED (
 SELECT d.n,d.idx,d.need,d.packs,m.usable_quantity*u.factor_to_base AS size
 FROM jsonb_to_recordset($1::text::jsonb) d(n int,idx int,need numeric,packs bigint,ingredient uuid,product uuid)
 JOIN grocery.market_matches m ON m.ingredient_id=d.ingredient AND m.product_id=d.product
 JOIN food.units u ON u.id=m.usable_unit_id
), split AS (
 SELECT a.n,a.idx AS first_idx,b.idx AS second_idx,k,a.need-k*a.size AS remainder,b.size
 FROM supply a JOIN supply b ON a.n=b.n AND a.idx<b.idx
 CROSS JOIN LATERAL generate_series(1::bigint,a.packs-1) k
 WHERE a.need>k*a.size
), filled AS (
 SELECT *,div(remainder,size)+CASE WHEN mod(remainder,size)>0 THEN 1 ELSE 0 END AS other FROM split
)
SELECT n,first_idx,second_idx,k,other::bigint FROM filled
WHERE other BETWEEN 1 AND 32
ORDER BY n,first_idx,second_idx,k LIMIT 1025";

type Pair = (i32, i32, i32, i64, i64);
pub(super) type Pairs = Vec<Vec<[Pick; 2]>>;
fn resize(mut p: Pick, n: i64) -> Pick {
    p.cost = p.cost / p.packs * n;
    p.packs = n;
    p
}
pub(super) async fn load_pairs(
    tx: &mut Tx,
    unique: &[Value],
    choices: &[Vec<Pick>],
) -> Result<Option<Pairs>, Failure> {
    let mut out = vec![Vec::new(); choices.len()];
    let mut rows = Vec::new();
    for (n, line) in choices.iter().enumerate() {
        if line.len() < 2 || unique[n].get("ingredient").is_none() {
            continue;
        }
        if line.len() > 24 || line.iter().any(|p| p.packs > 32) {
            return Ok(None);
        }
        for (idx, p) in line.iter().enumerate() {
            rows.push(
                json!({"n":n,"idx":idx,"need":unique[n]["amount"],"packs":p.packs,
 "ingredient":unique[n]["ingredient"],"product":p.product.to_string()}),
            );
        }
    }
    if rows.is_empty() {
        return Ok(Some(out));
    }
    let pairs = sqlx::query_as::<_, Pair>(PAIRS)
        .bind(Value::Array(rows).to_string())
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
    if pairs.len() > 1024 {
        return Ok(None);
    }
    for (n, a, b, k, m) in pairs {
        let i = n as usize;
        let x = choices[i][a as usize];
        let y = choices[i][b as usize];
        if m < y.packs {
            out[i].push([resize(x, k), resize(y, m)]);
        }
    }
    Ok(Some(out))
}

// Each pair is indivisible. Flatten only after choosing one option per line,
// then apply the existing minimums, waivers and per-store fees exactly once.
pub(super) fn quote(
    lines: &[Vec<Pick>],
    ids: &[usize],
    pairs: &Pairs,
    input: &InputPlan,
    capacity: &mut usize,
) -> Value {
    let single = input.strategy == "SINGLE_STORE";
    if !input.mix_packs || ids.iter().all(|&i| pairs[i].is_empty()) {
        return solve(lines, single, input.budget_fils);
    }
    let count = lines.iter().zip(ids).fold(1usize, |n, (line, &i)| {
        n.saturating_mul(line.len() + pairs[i].len())
    });
    let work = count.saturating_mul(lines.len() * 2);
    if count > 4096 || work > *capacity {
        return limit();
    }
    *capacity -= work;
    let mut answer = json!({"status":"NO_FEASIBLE_BASKET"});
    let mut best = (i64::MAX, usize::MAX, usize::MAX);
    for mut code in 0..count {
        let mut fixed = Vec::new();
        let mut positions = Vec::new();
        for (j, (line, &id)) in lines.iter().zip(ids).enumerate() {
            let radix = line.len() + pairs[id].len();
            let index = code % radix;
            code /= radix;
            if index < line.len() {
                fixed.push(vec![line[index]]);
                positions.push(j + 1);
            } else {
                for pick in pairs[id][index - line.len()] {
                    fixed.push(vec![pick]);
                    positions.push(j + 1);
                }
            }
        }
        let mut receipt = solve(&fixed, single, input.budget_fils);
        let Some(total) = receipt["total_fils"].as_i64() else {
            continue;
        };
        let rank = (
            total,
            receipt["stores"].as_array().map_or(0, Vec::len),
            positions.len(),
        );
        if rank >= best {
            continue;
        }
        best = rank;
        if let Some(items) = receipt["items"].as_array_mut() {
            for (item, line) in items.iter_mut().zip(positions) {
                item["line"] = json!(line);
            }
        }
        answer = receipt;
    }
    answer
}
