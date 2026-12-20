//! Bounded household plan previews and author-scoped saved revisions.
mod acceptance;
mod calendar;
mod changes;
mod coverage;
mod defaults;
mod history;
mod inventory;
pub(in crate::auth) mod jobs;
mod mixed;
mod shopping;
use super::*;
use sk_nutrition_service::{ServiceError, recipe as engine};

pub(in crate::auth::diners) fn routes() -> Router<AppState> {
    Router::new()
        .merge(history::routes())
        .merge(shopping::routes())
        .merge(acceptance::routes())
        .merge(jobs::routes())
        .merge(defaults::routes())
        .route(
            "/api/v1/households/{id}/meal-plan-previews",
            axum::routing::post(generate),
        )
        .layer(axum::extract::DefaultBodyLimit::max(524288))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InputPlan {
    #[serde(default)]
    use_pantry: bool,
    #[serde(default)]
    mix_packs: bool,
    #[serde(default)]
    reducible_meals: Vec<usize>,
    #[serde(default)]
    changes: Option<changes::Changes>,
    #[serde(default)]
    start_date: Option<String>,
    #[serde(default)]
    snack_occasions_per_day: Option<usize>,
    #[serde(default)]
    occasions: Option<Vec<calendar::Occasion>>,
    #[serde(default)]
    repeat_every_days: Option<usize>,
    days: usize,
    meal_types: Vec<String>,
    diner_ids: Vec<String>,
    language: String,
    allergy_declaration: String,
    budget_fils: i64,
    strategy: String,
    #[serde(default)]
    extras: Vec<Extra>,
    #[serde(default)]
    prefer_variety: bool,
    #[serde(default)]
    max_per_recipe: Option<usize>,
    #[serde(default)]
    optional_product_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Extra {
    product_id: String,
    packages: i64,
}
impl InputPlan {
    fn validate(&self) -> Result<Vec<Uuid>, Failure> {
        let diners = self
            .diner_ids
            .iter()
            .map(|id| parse_id(id))
            .collect::<Result<Vec<_>, _>>()?;
        if !(1..=30).contains(&self.days)
            || !(1..=4).contains(&self.meal_types.len())
            || self.meal_types.iter().collect::<BTreeSet<_>>().len() != self.meal_types.len()
            || self
                .meal_types
                .iter()
                .any(|s| !matches!(s.as_str(), "BREAKFAST" | "LUNCH" | "DINNER" | "SNACK"))
            || !(1..=20).contains(&diners.len())
            || diners.iter().collect::<BTreeSet<_>>().len() != diners.len()
            || !matches!(self.language.as_str(), "ar-KW" | "en")
            || !matches!(
                self.strategy.as_str(),
                "CHEAPEST_BASKET" | "SINGLE_STORE" | "SELECTED_STORES"
            )
            || !(0..=MAX).contains(&self.budget_fils)
            || self.extras.len() > 16
        {
            return Err(Failure::Invalid);
        }
        let mut products = BTreeSet::new();
        for e in &self.extras {
            if !(1..=10000).contains(&e.packages) || !products.insert(parse_id(&e.product_id)?) {
                return Err(Failure::Invalid);
            }
        }
        if self.max_per_recipe.is_some_and(|n| n == 0 || n > 180) {
            return Err(Failure::Invalid);
        }
        if let Some(id) = &self.optional_product_id {
            let target = parse_id(id)?;
            if !products.contains(&target) {
                return Err(Failure::Invalid);
            }
        }
        if let Some(c) = &self.changes {
            c.validate()?;
        }
        if self.reducible_meals.len() > 3
            || self.reducible_meals.iter().collect::<BTreeSet<_>>().len()
                != self.reducible_meals.len()
            || (!self.reducible_meals.is_empty()
                && (self.start_date.is_none() || self.changes.is_some()))
        {
            return Err(Failure::Invalid);
        }
        Ok(diners)
    }
}

async fn generate(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    payload: Result<Json<InputPlan>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let input = body(payload)?;
    let diners = input.validate()?;
    let mut tx = state.db.begin().await.map_err(db)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let actor = user.account_id();
    sk_identity::resolve(&mut tx, user.credential())
        .await
        .map_err(service::map_error)?
        .filter(|p| p.account_id == actor)
        .ok_or(Failure::Denied)?;
    let role = sqlx::query_scalar::<_, String>(
        "SELECT role FROM household.memberships WHERE household_id=$1 AND user_id=$2",
    )
    .bind(h)
    .bind(actor)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or_else(missing)?;
    if !matches!(role.as_str(), "OWNER" | "EDITOR") {
        return Err(Failure::Household(StatusCode::FORBIDDEN, "FORBIDDEN"));
    }
    let result = plan(&mut tx, h, actor, &input, diners).await?;
    tx.commit().await.map_err(db)?;
    Ok(finish(
        Json(result).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

const METHODS: &str = r"
SELECT k.code,c.id,v.id,m.id,v.title,
 ARRAY(SELECT t.equipment_id::text FROM food.recipe_tools t WHERE t.method_id=m.id AND t.required ORDER BY t.equipment_id)
 FROM food.v_recipe_summaries s JOIN food.recipe_cards c ON s.id=c.id
 JOIN food.recipe_versions v ON v.id=s.version_id JOIN food.recipe_methods m ON m.version_id=v.id
 JOIN food.recipe_tags g ON g.version_id=v.id JOIN food.recipe_categories k ON k.id=g.category_id
 WHERE k.kind='MEAL_TYPE' AND k.code=ANY($1::text[]) AND v.language=$2
 AND (c.visibility='PUBLIC' OR c.household_id=$3) AND food.recipe_version_visible(c,v,$4)
 AND food.method_equipment_compatible($3,m.id)
 ORDER BY k.code,c.id,m.id LIMIT 25";
type Method = (String, Uuid, Uuid, Uuid, String, Vec<String>);
#[derive(Clone)]
struct Meal {
    details: Value,
    ingredients: Vec<Value>,
}
async fn plan(
    tx: &mut Tx,
    h: Uuid,
    actor: Uuid,
    input: &InputPlan,
    diners: Vec<Uuid>,
) -> Result<Value, Failure> {
    let declaration = match input.allergy_declaration.as_str() {
        "NONE_DECLARED" => engine::Declaration::NoneDeclared,
        "DECLARED" => engine::Declaration::Declared,
        "UNKNOWN" => return Ok(json!({"status":"DECLARATION_REVIEW"})),
        _ => return Err(Failure::Invalid),
    };
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM household.diners WHERE household_id=$1 AND id=ANY($2::uuid[])",
    )
    .bind(h)
    .bind(&diners[..])
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    if count != diners.len() as i64 {
        return Err(Failure::Invalid);
    }
    let allergic = sqlx::query_scalar::<_, Option<Uuid>>(
        "SELECT DISTINCT diner_id FROM household.diet_entries WHERE household_id=$1
 AND kind='ALLERGEN' AND (diner_id IS NULL OR diner_id=ANY($2::uuid[]))",
    )
    .bind(h)
    .bind(&diners[..])
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    if !matches!(
        (declaration, allergic.is_empty()),
        (engine::Declaration::Declared, false) | (engine::Declaration::NoneDeclared, true)
    ) {
        return Ok(json!({"status":"DECLARATION_REVIEW"}));
    }
    let slots = calendar::expand(tx, input, diners).await?;
    let methods = sqlx::query_as::<_, Method>(METHODS)
        .bind(&input.meal_types[..])
        .bind(&input.language)
        .bind(h)
        .bind(actor)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
    if methods.len() > 24 {
        return Ok(limit());
    }
    let mut groups: Vec<Vec<Meal>> = Vec::new();
    let mut keys = std::collections::BTreeMap::new();
    let mut positions = Vec::new();
    let mut examined = 0;
    let mut blocked = 0;
    let mut unsupported = 0;
    for slot in &slots {
        let key = (&slot.kind, &slot.party);
        if let Some(&p) = keys.get(&key) {
            positions.push(p);
            continue;
        }
        let position = groups.len();
        keys.insert(key, position);
        positions.push(position);
        groups.push(Vec::new());
        let has_rule = allergic
            .iter()
            .any(|who| who.is_none_or(|id| slot.party.contains(&id)));
        let declaration = if has_rule {
            engine::Declaration::Declared
        } else {
            engine::Declaration::NoneDeclared
        };
        for (kind, recipe, version, method, title, tools) in &methods {
            if kind != &slot.kind {
                continue;
            }
            examined += 1;
            if examined > 96 {
                return Ok(limit());
            }
            let request = engine::Request {
                household: h,
                version: *version,
                method: *method,
                diners: slot.party.clone(),
                declaration,
                nutrients: vec!["ENERGY_KCAL".into()],
            };
            use engine::Error as E;
            let result = match engine::evaluate_for_actor(tx, &request, actor).await {
                Ok(v) => v,
                Err(
                    E::Database(_)
                    | E::Nutrition(
                        ServiceError::Database(_)
                        | ServiceError::Conversion(sk_conversions::ConversionError::Database(_)),
                    ),
                ) => return Err(Failure::Unavailable),
                Err(E::InvalidParty) => return Err(Failure::Invalid),
                Err(E::DeclarationReview) => return Ok(json!({"status":"DECLARATION_REVIEW"})),
                Err(E::InfantReview) => return Ok(json!({"status":"INFANT_REVIEW"})),
                Err(E::MissingFactor) => return Ok(json!({"status":"PORTION_REQUIRED"})),
                Err(E::Blocked(_)) => {
                    blocked += 1;
                    continue;
                }
                Err(_) => {
                    unsupported += 1;
                    continue;
                }
            };
            if result
                .findings
                .iter()
                .any(|f| matches!(f.policy, engine::Policy::Avoid))
            {
                blocked += 1;
                continue;
            }
            let likes = result
                .findings
                .iter()
                .filter(|f| matches!(f.policy, engine::Policy::Like))
                .count();
            let ingredients=result.ingredients.iter().map(|i|json!({"ingredient":i.ingredient_id.to_string(),"unit":i.unit_id.to_string(),"amount":i.quantity})).collect();

            groups[position].push(Meal {
                ingredients,
                details: json!({"likes":likes,"meal_type":kind,"recipe_id":recipe.to_string(),
 "version_id":version.to_string(),"method_id":method.to_string(),"title":title,
 "required_equipment_ids":tools,"servings":result.servings.to_string()}),
            });
        }
    }
    let missing_types: BTreeSet<_> = slots
        .iter()
        .zip(&positions)
        .filter(|(_, p)| groups[**p].is_empty())
        .map(|(s, _)| &s.kind)
        .collect();
    if !missing_types.is_empty() {
        return Ok(
            json!({"status":"NO_ELIGIBLE_METHOD","meal_types":missing_types,
 "diet_filtered":blocked,"evaluation_skipped":unsupported}),
        );
    }
    let mut layout = Vec::new();
    let mut variables = Vec::new();
    let mut patterns = std::collections::BTreeMap::new();
    for (slot, p) in slots.iter().zip(positions) {
        let cycle = (slot.day - 1) % input.repeat_every_days.unwrap_or(input.days);
        let variable = *patterns.entry((cycle, p, slot.index)).or_insert_with(|| {
            variables.push(groups[p].as_slice());
            variables.len() - 1
        });
        layout.push(variable);
    }
    let mut filtered;
    if let Some(changes) = &input.changes {
        let work: usize = variables
            .iter()
            .flat_map(|group| group.iter())
            .map(|m| m.ingredients.len())
            .sum();
        if work > 8192 {
            return Ok(limit());
        }
        filtered = variables
            .iter()
            .map(|group| group.to_vec())
            .collect::<Vec<_>>();
        changes
            .constrain(tx, h, actor, &slots, &layout, &mut filtered)
            .await?;
        if filtered.iter().any(Vec::is_empty) {
            return Ok(json!({"status":"CHANGE_UNAVAILABLE"}));
        }
        variables = filtered.iter().map(Vec::as_slice).collect();
    }
    let expanded = input.changes.is_some()
        || input.prefer_variety
        || input.max_per_recipe.is_some()
        || input.optional_product_id.is_some()
        || input.start_date.is_some()
        || input.repeat_every_days.is_some();
    let Some(options) = menus(&variables, &layout, if expanded { 256 } else { 64 }) else {
        return Ok(limit());
    };
    let mut result = coverage::search(tx, h, input, options, &slots).await?;
    if let Some(period) = input.repeat_every_days {
        result["repeat_every_days"] = json!(period);
    }
    if input.start_date.is_some() {
        result["requested_occasions"] = json!(slots.len());
    }
    result["diet_filtered"] = json!(blocked);
    result["evaluation_skipped"] = json!(unsupported);
    Ok(result)
}
fn limit() -> Value {
    json!({"status":"SEARCH_LIMIT"})
}

// Aggregate before pack rounding. Never convert across dimensions implicitly.
// Missing unit data leaves a null requirement and invalidates the entire menu.
const TOTALS: &str = r"
WITH lines AS (
 SELECT p.n,(x->>'ingredient')::uuid ingredient,(x->>'unit')::uuid unit,(x->>'amount')::numeric amount
 FROM jsonb_array_elements($1::text::jsonb) WITH ORDINALITY p(doc,n)
 CROSS JOIN LATERAL jsonb_array_elements(p.doc) x
)
SELECT l.n,l.ingredient,i.base_unit_id,
 CASE WHEN bool_and(u.id IS NOT NULL AND b.id IS NOT NULL AND b.factor_to_base=1 AND u.dimension=b.dimension)
 THEN trim_scale(sum(l.amount*u.factor_to_base))::text END
 FROM lines l JOIN food.ingredients i ON i.id=l.ingredient
 LEFT JOIN food.units u ON u.id=l.unit AND u.active LEFT JOIN food.units b ON b.id=i.base_unit_id AND b.active
 GROUP BY l.n,l.ingredient,i.base_unit_id ORDER BY l.n,l.ingredient";
type Total = (i64, Uuid, Uuid, Option<String>);
fn menus<'a>(
    variables: &[&'a [Meal]],
    layout: &[usize],
    bound: usize,
) -> Option<Vec<Vec<&'a Meal>>> {
    let count = variables
        .iter()
        .fold(1usize, |n, g| n.saturating_mul(g.len()));
    if count > bound {
        return None;
    }
    Some(
        (0..count)
            .map(|mut key| {
                let choices: Vec<_> = variables
                    .iter()
                    .map(|&g| {
                        let choice = key % g.len();
                        key /= g.len();
                        &g[choice]
                    })
                    .collect();
                layout.iter().map(|&i| choices[i]).collect()
            })
            .collect(),
    )
}
fn frequency(menu: &[&Meal]) -> (usize, usize, u64) {
    let mut counts = std::collections::BTreeMap::new();
    let mut likes = 0;
    for m in menu {
        *counts
            .entry(m.details["recipe_id"].as_str().unwrap_or_default())
            .or_insert(0usize) += 1;
        likes += m.details["likes"].as_u64().unwrap_or_default();
    }
    (
        counts.values().copied().max().unwrap_or_default(),
        counts.len(),
        likes,
    )
}
type Score = (
    bool,
    usize,
    std::cmp::Reverse<usize>,
    std::cmp::Reverse<u64>,
    i64,
);
fn score(menu: &[&Meal], cost: i64, budget: i64, variety: bool) -> Score {
    let (peak, distinct, likes) = if variety && cost <= budget {
        frequency(menu)
    } else {
        (0, 0, 0)
    };
    (
        cost > budget,
        peak,
        std::cmp::Reverse(distinct),
        std::cmp::Reverse(likes),
        cost,
    )
}
fn schedule(menu: &[&Meal], slots: &[calendar::Slot]) -> Vec<Value> {
    menu.iter()
        .zip(slots)
        .map(|(m, slot)| {
            let mut line = m.details.clone();
            line["day"] = json!(slot.day);
            if let Some(date) = &slot.date {
                line["date"] = json!(date);
                line["diner_ids"] =
                    json!(slot.party.iter().map(Uuid::to_string).collect::<Vec<_>>());
            }
            if slot.date.is_some() || slot.kind == "SNACK" {
                line["slot_index"] = json!(slot.index);
            }
            line
        })
        .collect()
}
async fn compare_plans(
    tx: &mut Tx,
    h: Uuid,
    input: &InputPlan,
    mut menus: Vec<Vec<&Meal>>,
    slots: &[calendar::Slot],
) -> Result<Value, Failure> {
    if let Some(cap) = input.max_per_recipe {
        menus.retain(|menu| frequency(menu).0 <= cap);
        if menus.is_empty() {
            return Ok(json!({"status":"REPETITION_LIMIT"}));
        }
    }
    let size: usize = menus.iter().flatten().map(|m| m.ingredients.len()).sum();
    if size > 8192 {
        return Ok(limit());
    }
    let raw: Vec<Vec<_>> = menus
        .iter()
        .map(|menu| menu.iter().flat_map(|m| m.ingredients.iter()).collect())
        .collect();
    let totals = sqlx::query_as::<_, Total>(TOTALS)
        .bind(json!(raw).to_string())
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
    let mut requirements = vec![Vec::new(); menus.len()];
    let mut supported = vec![true; menus.len()];
    for (n, id, unit, amount) in totals {
        let index = n as usize - 1;
        if let Some(q) = amount {
            requirements[index]
                .push(json!({"ingredient":id.to_string(),"unit":unit.to_string(),"amount":q}));
        } else {
            supported[index] = false;
        }
    }
    let mut options = if input.use_pantry {
        let Some(v) =
            inventory::candidates(tx, h, &menus, slots, &requirements, &supported).await?
        else {
            return Ok(limit());
        };
        v
    } else {
        requirements
            .into_iter()
            .enumerate()
            .filter(|(index, r)| supported[*index] && !r.is_empty())
            .map(|(index, needs)| inventory::OptionSet {
                index,
                needs,
                report: Value::Null,
            })
            .collect::<Vec<_>>()
    };
    let mut unique = Vec::new();
    let mut indexes = Vec::new();
    for option in &mut options {
        let required = &mut option.needs;
        for e in &input.extras {
            required.push(json!({"product":e.product_id,"packs":e.packages}));
        }
        if required.len() > 32 {
            return Ok(limit());
        }
        let mut map = Vec::new();
        for item in required.iter() {
            let index = unique
                .iter()
                .position(|x: &Value| x == item)
                .unwrap_or_else(|| {
                    unique.push(item.clone());
                    unique.len() - 1
                });
            map.push(index);
        }
        indexes.push(map);
    }
    if unique.len() > 256 {
        return Ok(limit());
    }
    let count = unique.len();
    let rows = sqlx::query_as::<_, Candidate>(OPTIONS)
        .bind(json!(unique).to_string())
        .bind(input.strategy == "SELECTED_STORES")
        .bind(h)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
    if rows.len() > 1024 {
        return Ok(limit());
    }
    let mut choices = vec![Vec::new(); count];
    for (n, store, offer, snapshot, packs, cost, min, fee, waiver, terms, product) in rows {
        choices[n as usize - 1].push(Pick {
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
    let pairs = if input.mix_packs {
        let Some(p) = mixed::load_pairs(tx, &unique, &choices).await? else {
            return Ok(limit());
        };
        p
    } else {
        Vec::new()
    };
    let mut capacity = 250_000usize;
    let mut best: Option<(Score, usize, Value)> = None;
    let mut cheapest: Option<(i64, usize, Value)> = None;
    let mut priced = BTreeSet::new();
    for (i, map) in indexes.iter().enumerate() {
        if map.iter().any(|&j| choices[j].is_empty()) {
            continue;
        }
        let lines: Vec<_> = map.iter().map(|&j| choices[j].clone()).collect();
        let mut width = 1usize;
        for line in &lines {
            width = width.saturating_mul(line.len());
            if width > capacity {
                return Ok(limit());
            }
            capacity -= width;
        }
        let quote = mixed::quote(&lines, map, &pairs, input, &mut capacity);
        if quote["status"] == "SEARCH_LIMIT" {
            return Ok(limit());
        }
        let Some(cost) = quote["total_fils"].as_i64() else {
            continue;
        };
        priced.insert(options[i].index);
        if cheapest.as_ref().is_none_or(|(old, _, _)| cost < *old) {
            cheapest = Some((cost, i, quote.clone()));
        }
        let rank = score(
            &menus[options[i].index],
            cost,
            input.budget_fils,
            input.prefer_variety,
        );
        if best.as_ref().is_none_or(|(old, _, _)| rank < *old) {
            best = Some((rank, i, quote));
        }
    }
    let mut result = json!({"status":"NO_PRICED_PLAN","menus_checked":menus.len(),"menus_priced":priced.len(),"preview_only":true});
    if let Some((_, index, basket)) = best {
        let affordable = basket["status"] == "OK";
        result["status"] = json!(if affordable {
            "WITHIN_BUDGET"
        } else {
            "OVER_BUDGET"
        });
        result["meals"] = json!(schedule(&menus[options[index].index], slots));
        result["requirements"] = json!(options[index].needs);
        result["basket"] = basket;
        if input.use_pantry {
            result["pantry"] = options[index].report.clone();
        }
        if affordable {
            if let Some((_, other, quote)) = cheapest.filter(|(_, j, _)| *j != index) {
                result["lowest_cost_option"] = json!({"meals":schedule(&menus[options[other].index],slots),
 "requirements":options[other].needs,"basket":quote});
                if input.use_pantry {
                    result["lowest_cost_option"]["pantry"] = options[other].report.clone();
                }
            }
            return Ok(result);
        }
    }
    // Only after every full menu has been tried. Never omit a meal or an ingredient.
    let Some(raw) = &input.optional_product_id else {
        return Ok(result);
    };
    let target = parse_id(raw)?;
    let Some(pos) = input
        .extras
        .iter()
        .position(|e| Uuid::parse_str(&e.product_id).ok() == Some(target))
    else {
        return Err(Failure::Invalid);
    };
    let mut alternative: Option<(i64, usize, Value, Vec<Value>)> = None;
    for (i, map) in indexes.iter().enumerate() {
        if map.is_empty() {
            continue;
        }
        let skip = map.len() - input.extras.len() + pos;
        let mut lines = Vec::new();
        let mut kept = Vec::new();
        let mut width = 1usize;
        for (j, &key) in map.iter().enumerate() {
            if j == skip {
                continue;
            }
            width = width.saturating_mul(choices[key].len());
            if width > capacity {
                return Ok(limit());
            }
            capacity -= width;
            kept.push(key);
            lines.push(choices[key].clone());
        }
        let quote = mixed::quote(&lines, &kept, &pairs, input, &mut capacity);
        if quote["status"] == "SEARCH_LIMIT" {
            return Ok(limit());
        }
        if quote["status"] != "OK" {
            continue;
        }
        let cost = quote["total_fils"].as_i64().ok_or(Failure::Unavailable)?;
        if alternative
            .as_ref()
            .is_none_or(|(old, _, _, _)| cost < *old)
        {
            let mut demand = options[i].needs.clone();
            demand.remove(skip);
            alternative = Some((cost, i, quote, demand));
        }
    }
    if let Some((_, index, quote, demand)) = alternative {
        result["alternative"] = json!({"requires_acceptance":true,"meals":schedule(&menus[options[index].index],slots),
 "requirements":demand,"basket":quote,"optional_reductions":[{"product_id":raw,
 "requested_packages":input.extras[pos].packages,"proposed_packages":0}]});
        if input.use_pantry {
            result["alternative"]["pantry"] = options[index].report.clone();
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn meal(n: i32) -> Meal {
        Meal {
            details: json!(n),
            ingredients: Vec::new(),
        }
    }
    #[test]
    fn variety_never_overrides_budget() {
        let a = Meal {
            details: json!({"recipe_id":"a","likes":2}),
            ingredients: vec![],
        };
        let b = Meal {
            details: json!({"recipe_id":"b","likes":1}),
            ingredients: vec![],
        };
        let c = Meal {
            details: json!({"recipe_id":"c","likes":0}),
            ingredients: vec![],
        };
        assert!(score(&[&a, &b], 900, 900, true) < score(&[&a, &a], 525, 900, true));
        assert!(score(&[&a, &b], 901, 900, true) > score(&[&a, &a], 525, 900, true));
        assert!(score(&[&a, &b], 880, 900, true) < score(&[&a, &c], 880, 900, true));
    }
    #[test]
    fn enumerate_complete_days() {
        let first = [meal(1), meal(2)];
        let second = [meal(3)];
        let groups = [first.as_slice(), second.as_slice(), first.as_slice()];
        let all = menus(&groups, &[0, 1, 2, 1], 64).unwrap();
        assert_eq!(all.len(), 4);
        assert_eq!(all[1][0].details, 2);
        assert_eq!(all[1][2].details, 1);
        assert!(all.iter().all(|m| m.len() == 4));
        let repeated = menus(&groups, &[0, 1, 0, 1], 64).unwrap();
        assert!(repeated.iter().all(|m| m[0].details == m[2].details));
        assert!(menus(&[first.as_slice(); 7], &[0, 1, 2, 3, 4, 5, 6], 64).is_none());
    }
}
