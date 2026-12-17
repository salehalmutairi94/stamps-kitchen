//! The same planner guard and household lock as restrictions.
use super::*;
use std::collections::BTreeSet;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    mode: String,
    equipment_ids: Vec<String>,
}
impl Selection {
    fn ids(&self) -> Result<Vec<Uuid>, Failure> {
        let ids = self
            .equipment_ids
            .iter()
            .map(|s| Uuid::parse_str(s).map_err(|_| Failure::Invalid))
            .collect::<Result<BTreeSet<_>, _>>()?;
        if ids.len() != self.equipment_ids.len()
            || !matches!(
                (self.mode.as_str(), ids.is_empty()),
                ("SELECTED_ONLY", false) | ("AUTOMATIC" | "NO_APPLIANCES", true)
            )
        {
            return Err(Failure::Invalid);
        }
        Ok(ids.into_iter().collect())
    }
}
pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/households/{id}/equipment", get(read).put(save))
}
type Home = Result<Path<String>, PathRejection>;
fn home(path: Home) -> Result<Uuid, Failure> {
    let Path(s) = path.map_err(|_| bad())?;
    Uuid::parse_str(&s).map_err(|_| bad())
}
fn validator(h: Uuid, v: i64) -> String {
    format!(r#""eq1.{h}.{v}""#)
}
async fn current(tx: &mut Tx, h: Uuid) -> Result<(String, i64), Failure> {
    Ok(sqlx::query_as::<_, (String, i64)>(
        "SELECT mode,revision FROM household.equipment_settings WHERE household_id=$1",
    )
    .bind(h)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    .unwrap_or_else(|| ("AUTOMATIC".to_owned(), 0)))
}
async fn response(mut tx: Tx, h: Uuid) -> Result<Response, Failure> {
    let (mode, v) = current(&mut tx, h).await?;
    let ids = sqlx::query_scalar::<_, String>(
        "SELECT equipment_id::text FROM household.equipment_items
 WHERE household_id=$1 ORDER BY equipment_id",
    )
    .bind(h)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let mut out = Json(json!({"mode":mode,"equipment_ids":ids})).into_response();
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
    let ids = input.ids()?;
    let mut tx = open(&state.db, &user, h).await?;
    let (_, v) = current(&mut tx, h).await?;
    if expected != validator(h, v) {
        return Err(Failure::Household(
            StatusCode::PRECONDITION_FAILED,
            "PRECONDITION_FAILED",
        ));
    }
    let valid = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM food.equipment WHERE active AND id=ANY($1::uuid[]) ORDER BY id FOR SHARE",
    )
    .bind(&ids[..])
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    if valid != ids {
        return Err(Failure::Invalid);
    }
    sqlx::query(
        "INSERT INTO household.equipment_settings AS s(household_id,mode,revision) VALUES($1,$2,1)
 ON CONFLICT(household_id) DO UPDATE SET mode=excluded.mode,revision=s.revision+1",
    )
    .bind(h)
    .bind(input.mode)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    sqlx::query("DELETE FROM household.equipment_items WHERE household_id=$1")
        .bind(h)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    sqlx::query("INSERT INTO household.equipment_items(household_id,equipment_id) SELECT $1,unnest($2::uuid[])")
 .bind(h).bind(&ids[..]).execute(&mut *tx).await.map_err(db)?;
    response(tx, h).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mode_contract() {
        for (mode, count, ok) in [
            ("AUTOMATIC", 0, true),
            ("AUTOMATIC", 1, false),
            ("SELECTED_ONLY", 0, false),
            ("SELECTED_ONLY", 1, true),
            ("SELECTED_ONLY", 2, false),
            ("NO_APPLIANCES", 0, true),
            ("NO_APPLIANCES", 1, false),
            ("OTHER", 0, false),
        ] {
            let s = Selection {
                mode: mode.into(),
                equipment_ids: vec![Uuid::new_v4().to_string(); count],
            };
            assert_eq!(s.ids().is_ok(), ok);
        }
    }
}
