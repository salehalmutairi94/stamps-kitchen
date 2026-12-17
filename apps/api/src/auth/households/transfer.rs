//! Only the registered session identifies the requesting owner.
use super::*;

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/households/{id}/ownership-transfer", post(transfer))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Transfer {
    new_owner_user_id: String,
}

async fn transfer(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
    payload: Result<Json<Transfer>, JsonRejection>,
) -> Result<Response, Failure> {
    let house = target(path)?;
    let key = single(&headers, "idempotency-key")?.ok_or_else(bad)?;
    let recipient =
        target(Ok(Path(body(payload)?.new_owner_user_id))).map_err(|_| Failure::Invalid)?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    let result = repo::transfer::transfer(&mut db, auth.credential(), house, recipient, key)
        .await
        .map_err(map)?;
    render(result, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caller_and_role_are_server_controlled() {
        let id = Uuid::new_v4().to_string();
        assert!(serde_json::from_value::<Transfer>(json!({"new_owner_user_id":id})).is_ok());
        for value in [
            json!({"new_owner_user_id":id,"owner_user_id":id}),
            json!({"new_owner_user_id":id,"role":"OWNER"}),
            json!({}),
        ] {
            assert!(serde_json::from_value::<Transfer>(value).is_err());
        }
    }
}
