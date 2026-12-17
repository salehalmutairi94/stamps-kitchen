//! Isolated HTTP membership and authorization checks with real registered sessions.
use super::*;

#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn member_http() {
    isolated(exercise_members).await;
}

async fn roster(app: &Router, path: &str, auth: &str) -> Value {
    call(app, "GET", path, auth, "", Value::Null, 200).await.0
}
fn tag(page: &Value, user: Uuid) -> &str {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["user_id"] == user.to_string())
        .unwrap()["etag"]
        .as_str()
        .unwrap()
}
async fn join(pool: &PgPool, h: Uuid, u: Uuid) {
    sqlx::query(
        "INSERT INTO household.memberships(household_id,user_id,role) VALUES ($1,$2,'VIEWER')",
    )
    .bind(h)
    .bind(u)
    .execute(pool)
    .await
    .unwrap();
}

async fn exercise_members(pool: PgPool) {
    prepare(&pool).await;
    let app = enabled(&pool).with_state(AppState { db: pool.clone() });
    let (owner, a) = account(&app, &pool, "owner@example.invalid").await;
    let (user, b) = account(&app, &pool, "member@example.invalid").await;
    let (outsider, c) = account(&app, &pool, "outside@example.invalid").await;
    let mut ids = Vec::new();
    for key in [KEY, "household-key-002"] {
        let (h, _) = call(&app, "POST", ROOT, &a, key, json!({"name":"البيت"}), 201).await;
        ids.push(Uuid::parse_str(h["id"].as_str().unwrap()).unwrap());
    }
    let id = ids[0];
    let base = format!("{ROOT}/{id}");
    let path = format!("{base}/members");
    let second = format!("{ROOT}/{}/members", ids[1]);
    let target = format!("{path}/{user}");
    let protected = format!("{path}/{owner}");
    let edit = json!({"role":"EDITOR"});
    let cook = json!({"role":"COOK"});
    // The same member belongs to both households. Only one may be changed.
    join(&pool, id, user).await;
    join(&pool, ids[1], user).await;
    let page = roster(&app, &path, &a).await;
    assert_eq!(page["items"].as_array().unwrap().len(), 2);
    for m in page["items"].as_array().unwrap() {
        assert_eq!(m.as_object().unwrap().len(), 4);
        assert_eq!(m["display_name"], "صالح");
        assert!(m.get("email").is_none());
        assert!(matches!(m["role"].as_str(), Some("OWNER" | "VIEWER")));
    }
    let original = tag(&page, user);
    let own = tag(&page, owner);
    let other = roster(&app, &second, &a).await;
    assert_ne!(tag(&other, user), original);
    call(&app, "GET", &path, "", "", Value::Null, 401).await;
    call(&app, "GET", &path, &c, "", Value::Null, 404).await;
    call(&app, "GET", &path, &b, "", Value::Null, 403).await;
    call(&app, "PATCH", &target, &c, original, edit.clone(), 404).await;
    call(&app, "DELETE", &target, &c, original, Value::Null, 404).await;
    call(
        &app,
        "PATCH",
        &format!("{path}/{outsider}"),
        &a,
        original,
        edit.clone(),
        404,
    )
    .await;
    call(&app, "DELETE", &protected, &a, own, Value::Null, 409).await;
    call(&app, "PATCH", &protected, &a, own, cook.clone(), 409).await;
    call(&app, "PATCH", &target, &a, "", cook.clone(), 428).await;
    call(&app, "DELETE", &target, &a, "", Value::Null, 428).await;
    call(
        &app,
        "PATCH",
        &target,
        &a,
        tag(&other, user),
        edit.clone(),
        412,
    )
    .await;
    for data in [
        json!({"role":"OWNER"}),
        json!({"role":"GUEST"}),
        json!({"role":"COOK","user_id":"x"}),
    ] {
        call(&app, "PATCH", &target, &a, original, data, 422).await;
    }
    let (changed, headers) = call(&app, "PATCH", &target, &a, original, edit.clone(), 200).await;
    let current = changed["etag"].as_str().unwrap();
    assert_ne!(original, current);
    assert_eq!(headers["etag"], current);
    assert_eq!(changed["role"], "EDITOR");
    let seen = roster(&app, &path, &b).await;
    assert_eq!(tag(&seen, user), current);
    call(&app, "PATCH", &target, &b, current, cook.clone(), 403).await;
    call(&app, "DELETE", &protected, &b, own, Value::Null, 403).await;
    call(&app, "DELETE", &target, &a, original, Value::Null, 412).await;
    call(&app, "GET", &second, &b, "", Value::Null, 403).await;

    let first = roster(&app, &format!("{path}?limit=1"), &a).await;
    let cursor = first["next_cursor"].as_str().unwrap();
    let next = format!("{path}?limit=1&cursor={cursor}");
    let last = roster(&app, &next, &a).await;
    assert_ne!(first["items"][0]["user_id"], last["items"][0]["user_id"]);
    assert!(last["next_cursor"].is_null());
    call(&app, "GET", &next, &b, "", Value::Null, 400).await;
    call(
        &app,
        "GET",
        &format!("{second}?cursor={cursor}"),
        &a,
        "",
        Value::Null,
        400,
    )
    .await;
    call(
        &app,
        "GET",
        &format!("{path}?limit=0"),
        &a,
        "",
        Value::Null,
        400,
    )
    .await;

    // Race distinct updates with the same validator, without assuming which task wins.
    let race = |value: Value| {
        let req = Request::patch(&target)
            .header("authorization", &a)
            .header("if-match", current)
            .header("content-type", "application/json")
            .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8091))))
            .body(Body::from(value.to_string()))
            .unwrap();
        app.clone().oneshot(req)
    };
    let (left, right) = tokio::join!(race(cook.clone()), race(json!({"role":"SHOPPER"})));
    let mut statuses = [
        left.unwrap().status().as_u16(),
        right.unwrap().status().as_u16(),
    ];
    statuses.sort();
    assert_eq!(statuses, [200, 412]);
    call(&app, "GET", &path, &b, "", Value::Null, 403).await;
    let mut latest = tag(&roster(&app, &path, &a).await, user).to_owned();
    for role in ["COOK", "SHOPPER", "VIEWER"] {
        let (result, _) = call(
            &app,
            "PATCH",
            &target,
            &a,
            &latest,
            json!({"role":role}),
            200,
        )
        .await;
        latest = result["etag"].as_str().unwrap().to_owned();
        call(&app, "GET", &path, &b, "", Value::Null, 403).await;
    }
    call(&app, "DELETE", &target, &a, &latest, Value::Null, 204).await;
    call(&app, "GET", &base, &b, "", Value::Null, 404).await;
    call(&app, "GET", &path, &b, "", Value::Null, 404).await;
    assert_eq!(
        tag(&roster(&app, &second, &a).await, user),
        tag(&other, user)
    );
    // Rejoining resets revision to one. An old request must still fail.
    join(&pool, id, user).await;
    let rejoined = roster(&app, &path, &a).await;
    let fresh = tag(&rejoined, user);
    assert_ne!(fresh, original);
    call(&app, "DELETE", &target, &a, original, Value::Null, 412).await;
    sqlx::query("UPDATE identity.accounts SET disabled_at=now() WHERE id=$1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    call(&app, "GET", &path, &b, "", Value::Null, 401).await;
    call(&app, "PATCH", &target, &a, fresh, edit, 409).await;
    call(&app, "DELETE", &target, &a, fresh, Value::Null, 204).await;
    let final_page = roster(&app, &path, &a).await;
    assert_eq!(final_page["items"].as_array().unwrap().len(), 1);
    assert_eq!(tag(&final_page, owner), own);
}
