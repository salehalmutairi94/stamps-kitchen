//! A recipient may read exactly one sealed document. A link never adds membership.
use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Share {
    expires_at: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Resolve {
    token: String,
}

pub(super) async fn issue(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    Extension(secret): Extension<Arc<Option<LinkKey>>>,
    path: One,
    headers: HeaderMap,
    payload: Result<Json<Share>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let r = id(&raw)?;
    let k = key(&headers)?;
    let actor = user.account_id();
    let secret = secret.as_ref().as_ref().ok_or(Failure::Unavailable)?;
    let expiry = body(payload)?.expires_at;
    let h=sqlx::query_scalar::<_,Uuid>("SELECT household_id FROM food.recipe_cards WHERE id=$1 AND creator_id=$2 AND household_id IS NOT NULL")
 .bind(r).bind(actor).fetch_optional(&state.db).await.map_err(db)?.ok_or_else(absent)?;
    let mut tx = open(&state.db, &user, h).await?;
    serialize_key(&mut tx, actor, k).await?;
    let v=sqlx::query_scalar::<_,Uuid>("SELECT s.version_id FROM food.recipe_cards c JOIN food.v_recipe_summaries s ON s.id=c.id
 JOIN household.households h ON h.id=c.household_id WHERE c.id=$1 AND c.creator_id=$2 AND c.household_id=$3
 AND c.source='COMMUNITY' AND (c.visibility='PRIVATE' OR (c.visibility='FAMILY' AND h.owner_user_id=$2))
 AND c.review_id IS NULL AND food.recipe_visible(c,$2) FOR UPDATE OF c")
 .bind(r).bind(actor).bind(h).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    let prior=sqlx::query_as::<_,(Uuid,bool)>("SELECT id,recipe_id=$3 AND version_id=$4 AND (requested_expiry IS NOT DISTINCT FROM $5::text)
 AND revoked_at IS NULL AND expires_at>clock_timestamp() FROM food.recipe_links
 WHERE issuer=$1 AND key_hash=sha256(convert_to($2::text,'UTF8')) FOR UPDATE")
 .bind(actor).bind(k).bind(r).bind(v).bind(&expiry).fetch_optional(&mut *tx).await.map_err(db)?;
    let link = match prior {
        Some((_, false)) => return Err(conflict()),
        Some((x, true)) => x,
        None => Uuid::new_v4(),
    };
    let token = secret.issue(link.as_bytes());
    let hash = digest(&token);
    if prior.is_none() {
        let inserted=sqlx::query("INSERT INTO food.recipe_links(id,issuer,recipe_id,version_id,key_hash,digest,requested_expiry,expires_at)
 SELECT $1,$2,$3,$4,sha256(convert_to($5::text,'UTF8')),$6,$7::text,
 coalesce($7::text::timestamptz,statement_timestamp()+interval '168 hours')
 WHERE $7::text IS NULL OR $7::text ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}([.][0-9]{1,6})?(Z|[+-][0-9]{2}:[0-9]{2})$'")
 .bind(link).bind(actor).bind(r).bind(v).bind(k).bind(&hash[..]).bind(&expiry)
 .execute(&mut *tx).await.map_err(invalid)?;
        if inserted.rows_affected() != 1 {
            return Err(Failure::Invalid);
        }
    }
    let expires=sqlx::query_scalar::<_,String>(r#"SELECT to_char(expires_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')
 FROM food.recipe_links WHERE id=$1 AND digest=$2 AND revoked_at IS NULL AND expires_at>clock_timestamp()"#)
 .bind(link).bind(&hash[..]).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(conflict)?;
    tx.commit().await.map_err(db)?;
    Ok(created(
        json!({"id":link.to_string(),"url":format!("/shared-recipe#{}",token.as_str()),"expires_at":expires}),
    ))
}
pub(super) async fn revoke(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Pair,
) -> Result<Response, Failure> {
    let Path((recipe, link)) = path.map_err(|_| bad())?;
    sqlx::query("UPDATE food.recipe_links SET revoked_at=coalesce(revoked_at,clock_timestamp()) WHERE id=$1 AND recipe_id=$2 AND issuer=$3 RETURNING id")
 .bind(id(&link)?).bind(id(&recipe)?).bind(user.account_id()).fetch_optional(&state.db).await.map_err(db)?.ok_or_else(absent)?;
    Ok(empty())
}
pub(super) async fn resolve(
    State(state): State<AppState>,
    Extension(_user): Extension<Registered>,
    payload: Result<Json<Resolve>, JsonRejection>,
) -> Result<Response, Failure> {
    let token = body(payload)?.token;
    if token.len() != 49 || !token.starts_with("skrl1_") {
        return Err(absent());
    }
    let hash = digest(&token);
    let doc=sqlx::query_scalar::<_,String>("SELECT food.recipe_document(l.version_id)::text FROM food.recipe_links l
 JOIN food.recipe_cards c ON c.id=l.recipe_id JOIN food.recipe_versions v ON v.id=l.version_id AND v.recipe_id=c.id
 JOIN food.v_recipe_summaries s ON s.id=c.id AND s.version_id=v.id
 JOIN identity.accounts a ON a.id=l.issuer JOIN household.households h ON h.id=c.household_id
 WHERE l.digest=$1 AND l.revoked_at IS NULL AND l.expires_at>clock_timestamp()
 AND c.creator_id=l.issuer AND a.disabled_at IS NULL AND a.verified_at IS NOT NULL AND c.review_id IS NULL
 AND (c.visibility='PRIVATE' OR (c.visibility='FAMILY' AND h.owner_user_id=l.issuer))
 AND food.recipe_version_visible(c,v,l.issuer)")
 .bind(&hash[..]).fetch_optional(&state.db).await.map_err(db)?.ok_or_else(absent)?;
    Ok(reply(decode(&doc)?))
}
