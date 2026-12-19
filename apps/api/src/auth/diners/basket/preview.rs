//! Read-only previews. Each product price is fetched per pack so that
//! smaller alternatives are priced from exactly the same observation.
use super::*;

pub(in crate::auth::diners) fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/v1/households/{id}/basket-previews",
        axum::routing::post(preview),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preview {
    strategy: String,
    budget_fils: i64,
    lines: Vec<Demand>,
    optional_product_ids: Vec<String>,
}
struct Plan {
    request: RequestBody,
    optional: Vec<(usize, i64)>,
}
impl Preview {
    fn prepare(self) -> Result<Plan, Failure> {
        let mut ids = self
            .optional_product_ids
            .iter()
            .map(|s| parse_id(s))
            .collect::<Result<BTreeSet<_>, _>>()?;
        if ids.len() != self.optional_product_ids.len() {
            return Err(Failure::Invalid);
        }
        let mut request = RequestBody {
            strategy: self.strategy,
            budget_fils: self.budget_fils,
            lines: self.lines,
        };
        request.normalized()?;
        let mut optional = Vec::new();
        for (index, line) in request.lines.iter_mut().enumerate() {
            let Demand::Product {
                product_id,
                packages,
            } = line
            else {
                continue;
            };
            if ids.remove(&parse_id(product_id)?) {
                optional.push((index, *packages));
                *packages = 1;
            }
        }
        if !ids.is_empty() || optional.len() == request.lines.len() {
            return Err(Failure::Invalid);
        }
        Ok(Plan { request, optional })
    }
}
async fn preview(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    payload: Result<Json<Preview>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let plan = body(payload)?.prepare()?;
    let mut tx = open(&state.db, &user, h).await?;
    let rows = sqlx::query_as::<_, Candidate>(OPTIONS)
        .bind(plan.request.normalized()?)
        .bind(plan.request.strategy == "SELECTED_STORES")
        .bind(h)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    let result = if rows.len() > 1024 {
        json!({"status":"SEARCH_LIMIT"})
    } else {
        let mut lines = vec![Vec::new(); plan.request.lines.len()];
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
        plan.compare(&lines)
    };
    Ok(finish(
        Json(result).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

type Variant = (Vec<Vec<Pick>>, Vec<usize>, Vec<Value>, i64);
impl Plan {
    // Mixed-radix enumeration visits full quantities first, including zero
    // as an explicit omission for optional products only.
    fn variant(&self, base: &[Vec<Pick>], mut key: usize) -> Variant {
        let mut lines = Vec::new();
        let mut original = Vec::new();
        let mut changes = Vec::new();
        let mut removed = 0;
        for (i, offers) in base.iter().enumerate() {
            if let Some(&(_, count)) = self.optional.iter().find(|&&(index, _)| index == i) {
                let radix = count as usize + 1;
                let cut = (key % radix) as i64;
                key /= radix;
                let keep = count - cut;
                if cut > 0 {
                    let Demand::Product { product_id, .. } = &self.request.lines[i] else {
                        unreachable!()
                    };
                    changes.push(json!({"line":i+1,"product_id":product_id,"requested_packages":count,"proposed_packages":keep}));
                    removed += cut;
                }
                if keep == 0 {
                    continue;
                }
                lines.push(
                    offers
                        .iter()
                        .filter_map(|p| {
                            let cost = p.cost.checked_mul(keep)?;
                            (cost <= MAX).then_some(Pick {
                                packs: keep,
                                cost,
                                ..*p
                            })
                        })
                        .collect(),
                );
            } else {
                lines.push(offers.clone());
            }
            original.push(i + 1);
        }
        (lines, original, changes, removed)
    }
    fn compare(&self, base: &[Vec<Pick>]) -> Value {
        let single = self.request.strategy == "SINGLE_STORE";
        let budget = self.request.budget_fils;
        let combinations = self.optional.iter().fold(1usize, |n, (_, count)| {
            n.saturating_mul(*count as usize + 1)
        });
        let mut full = Value::Null;
        let mut best: Option<(i64, usize, i64)> = None;
        let mut proposal = Value::Null;
        let mut capacity = 250_000usize;
        for key in 0..combinations.min(256) {
            let (lines, original, changes, removed) = self.variant(base, key);
            if key > 0 {
                // Bound aggregate work as well as the underlying per-quote limit.
                let mut width = 1usize;
                for line in &lines {
                    width = width.saturating_mul(line.len());
                    if width > capacity {
                        return json!({"status":"SEARCH_LIMIT","full":full});
                    }
                    capacity -= width;
                }
            }
            let mut quote = solve(&lines, single, budget);
            if key == 0 {
                full = quote;
                if full["status"] == "OK" {
                    return json!({"status":"COMPLETE","full":full});
                }
                if full["lines"].as_array().is_some_and(|missing| {
                    missing.iter().any(|line| {
                        !self
                            .optional
                            .iter()
                            .any(|(i, _)| line.as_u64() == Some(*i as u64 + 1))
                    })
                }) {
                    return json!({"status":"ESSENTIAL_UNAVAILABLE","full":full});
                }
                if full["status"] == "SEARCH_LIMIT" || combinations > 256 {
                    return json!({"status":"SEARCH_LIMIT","full":full});
                }
                continue;
            }
            if quote["status"] == "SEARCH_LIMIT" {
                return json!({"status":"SEARCH_LIMIT","full":full});
            }
            if quote["status"] != "OK" {
                continue;
            }
            let Some(cost) = quote["total_fils"].as_i64() else {
                return json!({"status":"SEARCH_LIMIT","full":full});
            };
            let score = (removed, changes.len(), cost);
            if best.is_some_and(|old| old <= score) {
                continue;
            }
            best = Some(score);
            if let Some(items) = quote["items"].as_array_mut() {
                for (item, index) in items.iter_mut().zip(original) {
                    item["line"] = json!(index);
                }
            }
            proposal =
                json!({"quote":quote,"optional_reductions":changes,"requires_acceptance":true});
        }
        if best.is_some() {
            json!({"status":"PREVIEW_ONLY","full":full,"alternative":proposal})
        } else {
            json!({"status":"NO_AFFORDABLE_ALTERNATIVE","full":full})
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_more_packs_then_choose_lower_cost() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let c = Uuid::from_u128(3);
        let product = |id: Uuid| Demand::Product {
            product_id: id.to_string(),
            packages: 1,
        };
        let plan = Plan {
            request: RequestBody {
                strategy: "CHEAPEST_BASKET".into(),
                budget_fils: 800,
                lines: vec![product(a), product(b), product(c)],
            },
            optional: vec![(0, 1), (1, 1)],
        };
        let offer = |id, cost| {
            vec![Pick {
                store: a,
                offer: id,
                snapshot: id,
                packs: 1,
                cost,
                min: 0,
                fee: 0,
                waiver: None,
                terms: a,
                product: id,
            }]
        };
        let result = plan.compare(&[offer(a, 300), offer(b, 200), offer(c, 500)]);
        assert_eq!(result["alternative"]["quote"]["total_fils"], 700);
        assert_eq!(result["alternative"]["optional_reductions"][0]["line"], 1);
        assert_eq!(result["alternative"]["quote"]["items"][1]["line"], 3);
    }
}
