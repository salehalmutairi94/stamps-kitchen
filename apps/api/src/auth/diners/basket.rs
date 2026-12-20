//! The same planner guard and household lock as restrictions.
use super::*;
use std::collections::BTreeSet;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    store_ids: Vec<String>,
}
pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/preferred-stores",
            get(read).put(save),
        )
        .route(
            "/api/v1/households/{id}/basket-quotes",
            axum::routing::post(quote),
        )
}
type Home = Result<Path<String>, PathRejection>;
fn home(path: Home) -> Result<Uuid, Failure> {
    let Path(s) = path.map_err(|_| bad())?;
    Uuid::parse_str(&s).map_err(|_| bad())
}
fn validator(h: Uuid, v: i64) -> String {
    format!(r#""st1.{h}.{v}""#)
}
async fn current(tx: &mut Tx, h: Uuid) -> Result<(i64,), Failure> {
    Ok(sqlx::query_as::<_, (i64,)>(
        "SELECT revision FROM household.store_settings WHERE household_id=$1",
    )
    .bind(h)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    .unwrap_or((0,)))
}
async fn response(mut tx: Tx, h: Uuid) -> Result<Response, Failure> {
    let (v,) = current(&mut tx, h).await?;
    let ids = sqlx::query_scalar::<_, String>(
        "SELECT store_id::text FROM household.preferred_stores
 WHERE household_id=$1 ORDER BY store_id",
    )
    .bind(h)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let mut out = Json(json!({"store_ids":ids})).into_response();
    out.headers_mut().insert(
        header::ETAG,
        validator(h, v).parse().map_err(|_| Failure::Unavailable)?,
    );
    tx.commit().await.map_err(db)?;
    Ok(finish(out, Uuid::new_v4().to_string()))
}
async fn read(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
) -> Result<Response, Failure> {
    let h = home(path)?;
    response(open(&state.db, &user, h).await?, h).await
}
async fn save(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    headers: HeaderMap,
    payload: Result<Json<Selection>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let expected = single(&headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    if expected == "*" || expected.contains(',') {
        return Err(bad());
    }
    let input = body(payload)?;
    let ids = input
        .store_ids
        .iter()
        .map(|s| parse_id(s))
        .collect::<Result<BTreeSet<_>, _>>()?;
    if ids.len() != input.store_ids.len() || ids.len() > 50 {
        return Err(Failure::Invalid);
    }
    let ids: Vec<_> = ids.into_iter().collect();
    let mut tx = open(&state.db, &user, h).await?;
    let (v,) = current(&mut tx, h).await?;
    if expected != validator(h, v) {
        return Err(Failure::Household(
            StatusCode::PRECONDITION_FAILED,
            "PRECONDITION_FAILED",
        ));
    }
    let valid = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM grocery.market_stores WHERE id=ANY($1::uuid[]) ORDER BY id FOR SHARE",
    )
    .bind(&ids[..])
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    if valid != ids {
        return Err(Failure::Invalid);
    }
    sqlx::query(
        "INSERT INTO household.store_settings AS s(household_id,revision) VALUES($1,1)
 ON CONFLICT(household_id) DO UPDATE SET revision=s.revision+1",
    )
    .bind(h)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    sqlx::query("DELETE FROM household.preferred_stores WHERE household_id=$1")
        .bind(h)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    sqlx::query("INSERT INTO household.preferred_stores(household_id,store_id) SELECT $1,unnest($2::uuid[])")
 .bind(h).bind(&ids[..]).execute(&mut *tx).await.map_err(db)?;
    response(tx, h).await
}

const MAX: i64 = 9_007_199_254_740_991;
fn parse_id(s: &str) -> Result<Uuid, Failure> {
    Uuid::parse_str(s).map_err(|_| Failure::Invalid)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestBody {
    strategy: String,
    budget_fils: i64,
    lines: Vec<Demand>,
}
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Demand {
    Product {
        product_id: String,
        packages: i64,
    },
    Ingredient {
        ingredient_id: String,
        quantity: String,
        unit_id: String,
    },
}
impl RequestBody {
    fn normalized(&self) -> Result<String, Failure> {
        if !(1..=32).contains(&self.lines.len())
            || !(0..=MAX).contains(&self.budget_fils)
            || !matches!(
                self.strategy.as_str(),
                "SINGLE_STORE" | "CHEAPEST_BASKET" | "SELECTED_STORES"
            )
        {
            return Err(Failure::Invalid);
        }
        let mut seen = BTreeSet::new();
        let mut rows = Vec::new();
        for line in &self.lines {
            match line {
                Demand::Product {
                    product_id,
                    packages,
                } => {
                    let id = parse_id(product_id)?;
                    if !(1..=10000).contains(packages) || !seen.insert((0, id)) {
                        return Err(Failure::Invalid);
                    }
                    rows.push(json!({"product":id.to_string(),"packs":packages}));
                }
                Demand::Ingredient {
                    ingredient_id,
                    quantity,
                    unit_id,
                } => {
                    let id = parse_id(ingredient_id)?;
                    let (a, b) = quantity.split_once('.').unwrap_or((quantity, ""));
                    if a.is_empty()
                        || a.len() > 12
                        || b.len() > 6
                        || quantity.ends_with('.')
                        || !a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit())
                        || !quantity.bytes().any(|c| matches!(c, b'1'..=b'9'))
                        || !seen.insert((1, id))
                    {
                        return Err(Failure::Invalid);
                    }
                    rows.push(json!({"ingredient":id.to_string(),"amount":quantity,"unit":parse_id(unit_id)?.to_string()}));
                }
            }
        }
        Ok(Value::Array(rows).to_string())
    }
}
// Resolve all stock, pack, promotion and fee observations in one statement.
const OPTIONS: &str = r"
WITH demand AS (
 SELECT n, (x->>'product')::uuid product,(x->>'packs')::numeric packs,
 (x->>'ingredient')::uuid ingredient,(x->>'amount')::numeric amount,(x->>'unit')::uuid unit
 FROM jsonb_array_elements($1::text::jsonb) WITH ORDINALITY AS d(x,n)
), choices AS (
 SELECT d.n,o.store_id,o.offer_id,o.id snapshot_id,d.packs,d.packs*o.effective_fils cost
 FROM demand d JOIN grocery.planning_offers o ON o.product_id=d.product
 UNION ALL
 SELECT d.n,c.store_id,c.offer_id,c.snapshot_id,c.packages,c.cost_fils
 FROM demand d CROSS JOIN LATERAL grocery.compare_packs(d.ingredient,d.amount,d.unit) c
 WHERE d.ingredient IS NOT NULL
)
SELECT c.n,c.store_id,c.offer_id,c.snapshot_id,c.packs::bigint,c.cost::bigint,
 t.minimum_fils::bigint,t.fee_fils::bigint,t.waive_at_fils::bigint,t.id,o.product_id
 FROM choices c JOIN grocery.current_terms t ON t.store_id=c.store_id
 JOIN grocery.offers o ON o.id=c.offer_id
 WHERE c.cost<=9007199254740991 AND (NOT $2::boolean OR EXISTS(
 SELECT FROM household.preferred_stores p WHERE p.household_id=$3 AND p.store_id=c.store_id))
 ORDER BY c.n,c.store_id,c.offer_id LIMIT 1025";
type Candidate = (
    i64,
    Uuid,
    Uuid,
    Uuid,
    i64,
    i64,
    i64,
    i64,
    Option<i64>,
    Uuid,
    Uuid,
);
#[derive(Clone, Copy)]
struct Pick {
    store: Uuid,
    offer: Uuid,
    snapshot: Uuid,
    packs: i64,
    cost: i64,
    min: i64,
    fee: i64,
    waiver: Option<i64>,
    terms: Uuid,
    product: Uuid,
}
pub(super) mod market_coverage;
pub(in crate::auth) mod planner;
pub(super) mod preview;
pub(super) mod price_reports;
async fn quote(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    payload: Result<Json<RequestBody>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let req = body(payload)?;
    let input = req.normalized()?;
    let mut tx = open(&state.db, &user, h).await?;
    let rows = sqlx::query_as::<_, Candidate>(OPTIONS)
        .bind(input)
        .bind(req.strategy == "SELECTED_STORES")
        .bind(h)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    let mut lines = vec![Vec::new(); req.lines.len()];
    let result = if rows.len() > 1024 {
        json!({"status":"SEARCH_LIMIT"})
    } else {
        for (n, store, offer, snapshot, packs, cost, min, fee, waiver, terms, product) in rows {
            lines[n as usize - 1].push(Pick {
                store,
                offer,
                snapshot,
                packs,
                cost,
                min,
                fee,
                waiver,
                terms,
                product,
            });
        }
        solve(&lines, req.strategy == "SINGLE_STORE", req.budget_fils)
    };
    Ok(finish(
        Json(result).into_response(),
        Uuid::new_v4().to_string(),
    ))
}
// At most 32 line costs plus 32 delivery fees, each <= MAX, fit in i64.
#[derive(Default)]
struct Search {
    visited: usize,
    chosen: Vec<Pick>,
    best: Option<(i64, usize)>,
    winner: Vec<Pick>,
}
fn subtotals(picks: &[Pick]) -> std::collections::BTreeMap<Uuid, (i64, Pick)> {
    let mut stores = std::collections::BTreeMap::new();
    for p in picks {
        stores.entry(p.store).or_insert((0, *p)).0 += p.cost;
    }
    stores
}
fn delivery(p: Pick, subtotal: i64) -> i64 {
    if p.waiver.is_some_and(|w| subtotal >= w) {
        0
    } else {
        p.fee
    }
}
#[cfg(test)]
mod performance;
impl Search {
    fn visit(&mut self, lines: &[Vec<Pick>], single: bool) -> bool {
        let floors: Vec<i64> = lines
            .iter()
            .map(|line| line.iter().map(|p| p.cost).min().unwrap_or(0))
            .collect();
        self.bounded(lines, single, &floors, floors.iter().sum())
    }
    fn bounded(&mut self, lines: &[Vec<Pick>], single: bool, floors: &[i64], bound: i64) -> bool {
        if let Some((options, rest)) = lines.split_first() {
            for p in options {
                self.visited += 1;
                if self.visited > 100_000 {
                    return false;
                }
                if single
                    && self
                        .chosen
                        .first()
                        .is_some_and(|first| first.store != p.store)
                {
                    continue;
                }
                // Fees can disappear at a waiver threshold. Only item costs give a safe floor.
                let next = bound - floors[0] + p.cost;
                // Preserve price ties so a later basket with fewer stores can still win.
                if self.best.is_some_and(|(total, _)| next > total) {
                    continue;
                }
                self.chosen.push(*p);
                if !self.bounded(rest, single, &floors[1..], next) {
                    return false;
                }
                self.chosen.pop();
            }
        } else {
            let stores = subtotals(&self.chosen);
            let mut total = 0;
            for &(sub, p) in stores.values() {
                if sub < p.min {
                    return true;
                }
                total += sub + delivery(p, sub);
            }
            let score = (total, stores.len());
            // SQL order gives a stable final tie break.
            if self.best.is_none_or(|best| score < best) {
                self.best = Some(score);
                self.winner.clone_from(&self.chosen);
            }
        }
        true
    }
}
fn solve(lines: &[Vec<Pick>], single: bool, budget: i64) -> Value {
    let missing: Vec<_> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.is_empty())
        .map(|(n, _)| n + 1)
        .collect();
    if !missing.is_empty() {
        return json!({"status":"UNAVAILABLE","lines":missing});
    }
    let mut search = Search::default();
    if !search.visit(lines, single) {
        return json!({"status":"SEARCH_LIMIT"});
    }
    let Some((total, _)) = search.best else {
        return json!({"status":"NO_FEASIBLE_BASKET"});
    };
    if total > MAX {
        return json!({"status":"AMOUNT_LIMIT"});
    }
    let stores:Vec<_>=subtotals(&search.winner).into_iter().map(|(id,(sub,p))|
 json!({"store_id":id.to_string(),"terms_id":p.terms.to_string(),"subtotal_fils":sub,"delivery_fils":delivery(p,sub)})).collect();
    let items:Vec<_>=search.winner.iter().enumerate().map(|(n,p)|
 json!({"line":n+1,"product_id":p.product.to_string(),"store_id":p.store.to_string(),"offer_id":p.offer.to_string(),
 "snapshot_id":p.snapshot.to_string(),"packages":p.packs,"cost_fils":p.cost})).collect();
    json!({"status":if total<=budget{"OK"}else{"OVER_BUDGET"},"currency":"KWD","total_fils":total,
 "remaining_fils":(budget-total).max(0),"shortfall_fils":(total-budget).max(0),"items":items,"stores":stores})
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pick(id: u128, cost: i64) -> Pick {
        let store = Uuid::from_u128(id);
        Pick {
            store,
            offer: store,
            snapshot: store,
            product: store,
            terms: store,
            packs: 1,
            cost,
            min: 0,
            fee: 100,
            waiver: Some(1000),
        }
    }
    #[test]
    fn thresholds_and_limits() {
        let a = pick(1, 500);
        let b = pick(2, 450);
        let lines = vec![vec![a, b], vec![a]];
        assert_eq!(solve(&lines, false, 999)["shortfall_fils"], 1);
        assert_eq!(solve(&lines, false, 1000)["total_fils"], 1000);
        assert_eq!(
            solve(&[vec![Pick { min: 501, ..a }]], false, 1000)["status"],
            "NO_FEASIBLE_BASKET"
        );
        assert_eq!(
            solve(&[vec![a], vec![b]], true, 1000)["status"],
            "NO_FEASIBLE_BASKET"
        );
        assert_eq!(solve(&[vec![]], false, 1000)["status"], "UNAVAILABLE");
        assert_eq!(
            solve(&[vec![pick(1, MAX)], vec![a]], false, MAX)["status"],
            "AMOUNT_LIMIT"
        );
        assert_eq!(
            solve(&vec![vec![a, pick(2, 500)]; 18], false, MAX)["status"],
            "SEARCH_LIMIT"
        );
    }
}
