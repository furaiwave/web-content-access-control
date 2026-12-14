//! Internal REST API. Only the gateway is meant to call it.

use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::extract::{Path, Query, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use rusqlite::{Connection, ErrorCode, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::engine::{self, Action, Mode, RuleKind};
use crate::store;

pub struct App {
    pub db: Mutex<Connection>,
    pub token: String,
}

impl App {
    pub fn db(&self) -> MutexGuard<'_, Connection> {
        // Transactions roll back on unwind, so a poisoned connection is still usable.
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
}

type Shared = State<Arc<App>>;
type ApiResult<T> = Result<T, ApiError>;
type Created = ApiResult<(StatusCode, Json<Value>)>;

pub struct ApiError(StatusCode, String);

impl ApiError {
    fn bad(message: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, message.into())
    }

    fn not_found() -> Self {
        Self(StatusCode::NOT_FOUND, "not found".into())
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(error: rusqlite::Error) -> Self {
        if error.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) {
            return Self(
                StatusCode::CONFLICT,
                "record conflicts with existing data".into(),
            );
        }
        eprintln!("database error: {error}");
        Self(StatusCode::INTERNAL_SERVER_ERROR, "internal error".into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/check", post(check))
        .route("/rules", get(list_rules).post(create_rule))
        .route("/rules/{id}", patch(toggle_rule).merge(delete(delete_rule)))
        .route("/categories", get(list_categories).post(create_category))
        .route("/categories/{id}", delete(delete_category))
        .route("/groups", get(list_groups).post(create_group))
        .route(
            "/groups/{id}",
            put(update_group).merge(delete(delete_group)),
        )
        .route("/clients", get(list_clients).post(create_client))
        .route("/clients/{id}", delete(delete_client))
        .route("/logs", get(list_logs))
        .route("/stats", get(stats))
        .route_layer(middleware::from_fn_with_state(app.clone(), require_token))
        .route("/health", get(|| async { "ok" }))
        .with_state(app)
}

async fn require_token(State(app): Shared, request: Request, next: Next) -> Response {
    let given = request
        .headers()
        .get("x-internal-token")
        .map(|v| v.as_bytes())
        .unwrap_or_default();
    let expected = app.token.as_bytes();
    // Constant-time comparison for equal lengths.
    let equal = given.len() == expected.len()
        && given.iter().zip(expected).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
    if equal {
        next.run(request).await
    } else {
        ApiError(StatusCode::UNAUTHORIZED, "unauthorized".into()).into_response()
    }
}

fn name_of(raw: &str) -> ApiResult<&str> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::bad("name must be 1-100 characters"));
    }
    Ok(name)
}

fn affected(rows: usize) -> ApiResult<StatusCode> {
    if rows == 0 {
        Err(ApiError::not_found())
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

fn created(db: &Connection) -> (StatusCode, Json<Value>) {
    (
        StatusCode::CREATED,
        Json(json!({ "id": db.last_insert_rowid() })),
    )
}

/// One spelling per address, so that lookups by string work.
fn canonical_ip(raw: &str) -> ApiResult<String> {
    // Link-local IPv6 addresses may carry a zone, e.g. `fe80::1%12`.
    let address = raw.split_once('%').map_or(raw, |(address, _)| address);
    address
        .parse::<IpAddr>()
        .map(|ip| ip.to_canonical().to_string())
        .map_err(|_| ApiError::bad("invalid IP address"))
}

// --- check ---

#[derive(Deserialize)]
struct CheckRequest {
    url: String,
    client_ip: Option<String>,
    #[serde(default)]
    log: bool,
}

#[derive(Serialize)]
struct CheckResponse {
    allowed: bool,
    reason: engine::Reason,
    url: String,
    host: String,
    rule_id: Option<i64>,
    rule_pattern: Option<String>,
    category: Option<String>,
    group: String,
    client: Option<String>,
}

async fn check(
    State(app): Shared,
    Json(req): Json<CheckRequest>,
) -> ApiResult<Json<CheckResponse>> {
    let target = engine::parse_target(&req.url).map_err(ApiError::bad)?;
    let client_ip = match req.client_ip.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => Some(canonical_ip(raw)?),
    };
    let db = app.db();
    let subject = store::subject(&db, client_ip.as_deref())?;
    let rules = store::candidate_rules(&db, &target)?;
    let verdict = engine::decide(&target, &rules, &subject.policy);
    let category = match verdict.rule.and_then(|r| r.category_id) {
        Some(id) => store::category_name(&db, id)?,
        None => None,
    };
    if req.log {
        db.execute(
            "INSERT INTO logs (client_ip, client_name, group_name, url, host, allowed, reason, category)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                client_ip,
                subject.client_name,
                subject.group_name,
                target.url,
                target.host,
                verdict.allowed,
                verdict.reason.as_str(),
                category,
            ],
        )?;
    }
    Ok(Json(CheckResponse {
        allowed: verdict.allowed,
        reason: verdict.reason,
        rule_id: verdict.rule.map(|r| r.id),
        rule_pattern: verdict.rule.map(|r| r.pattern.clone()),
        category,
        group: subject.group_name,
        client: subject.client_name,
        url: target.url,
        host: target.host,
    }))
}

// --- rules ---

async fn list_rules(State(app): Shared) -> ApiResult<Json<Vec<Value>>> {
    let db = app.db();
    let rows = db
        .prepare(
            "SELECT r.id, r.kind, r.pattern, r.action, r.category_id, c.name, r.enabled
             FROM rules r LEFT JOIN categories c ON c.id = r.category_id ORDER BY r.id DESC",
        )?
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "kind": r.get::<_, String>(1)?,
                "pattern": r.get::<_, String>(2)?,
                "action": r.get::<_, String>(3)?,
                "category_id": r.get::<_, Option<i64>>(4)?,
                "category": r.get::<_, Option<String>>(5)?,
                "enabled": r.get::<_, bool>(6)?,
            }))
        })?
        .collect::<Result<_, _>>()?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct NewRule {
    kind: RuleKind,
    pattern: String,
    action: Action,
    category_id: Option<i64>,
}

async fn create_rule(State(app): Shared, Json(rule): Json<NewRule>) -> Created {
    // Anyone can append a keyword to a URL, so it must never grant access.
    if rule.action == Action::Allow && rule.kind == RuleKind::Keyword {
        return Err(ApiError::bad("keyword rules can only block"));
    }
    // Allow rules are global; a category on them would suggest otherwise.
    if rule.action == Action::Allow && rule.category_id.is_some() {
        return Err(ApiError::bad("allow rules cannot have a category"));
    }
    let pattern = engine::normalize_pattern(rule.kind, &rule.pattern).map_err(ApiError::bad)?;
    let db = app.db();
    db.execute(
        "INSERT INTO rules (kind, pattern, action, category_id) VALUES (?1, ?2, ?3, ?4)",
        params![
            rule.kind.as_str(),
            pattern,
            rule.action.as_str(),
            rule.category_id
        ],
    )?;
    Ok(created(&db))
}

#[derive(Deserialize)]
struct RulePatch {
    enabled: bool,
}

async fn toggle_rule(
    State(app): Shared,
    Path(id): Path<i64>,
    Json(p): Json<RulePatch>,
) -> ApiResult<StatusCode> {
    affected(app.db().execute(
        "UPDATE rules SET enabled = ?1 WHERE id = ?2",
        params![p.enabled, id],
    )?)
}

async fn delete_rule(State(app): Shared, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    affected(app.db().execute("DELETE FROM rules WHERE id = ?1", [id])?)
}

// --- categories ---

async fn list_categories(State(app): Shared) -> ApiResult<Json<Vec<Value>>> {
    let db = app.db();
    let rows = db
        .prepare("SELECT id, name FROM categories ORDER BY id")?
        .query_map([], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)? }))
        })?
        .collect::<Result<_, _>>()?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct NewCategory {
    name: String,
}

async fn create_category(State(app): Shared, Json(c): Json<NewCategory>) -> Created {
    let name = name_of(&c.name)?;
    let db = app.db();
    db.execute("INSERT INTO categories (name) VALUES (?1)", [name])?;
    Ok(created(&db))
}

async fn delete_category(State(app): Shared, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    affected(
        app.db()
            .execute("DELETE FROM categories WHERE id = ?1", [id])?,
    )
}

// --- groups ---

async fn list_groups(State(app): Shared) -> ApiResult<Json<Vec<Value>>> {
    let db = app.db();
    let mut categories =
        db.prepare("SELECT category_id FROM group_categories WHERE group_id = ?1")?;
    let groups = db
        .prepare("SELECT id, name, mode, is_default FROM client_groups ORDER BY id")?
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, bool>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::with_capacity(groups.len());
    for (id, name, mode, is_default) in groups {
        let ids = categories
            .query_map([id], |r| r.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        out.push(json!({
            "id": id, "name": name, "mode": Mode::from_db(&mode),
            "is_default": is_default, "category_ids": ids,
        }));
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct GroupInput {
    name: String,
    mode: Mode,
    #[serde(default)]
    category_ids: Vec<i64>,
}

fn set_categories(db: &Connection, group: i64, ids: &[i64]) -> rusqlite::Result<()> {
    db.execute("DELETE FROM group_categories WHERE group_id = ?1", [group])?;
    for id in ids {
        db.execute(
            "INSERT OR IGNORE INTO group_categories (group_id, category_id) VALUES (?1, ?2)",
            [group, *id],
        )?;
    }
    Ok(())
}

async fn create_group(State(app): Shared, Json(g): Json<GroupInput>) -> Created {
    let name = name_of(&g.name)?;
    let mut db = app.db();
    let tx = db.transaction()?;
    tx.execute(
        "INSERT INTO client_groups (name, mode) VALUES (?1, ?2)",
        params![name, g.mode.as_str()],
    )?;
    let id = tx.last_insert_rowid();
    set_categories(&tx, id, &g.category_ids)?;
    tx.commit()?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

async fn update_group(
    State(app): Shared,
    Path(id): Path<i64>,
    Json(g): Json<GroupInput>,
) -> ApiResult<StatusCode> {
    let name = name_of(&g.name)?;
    let mut db = app.db();
    let tx = db.transaction()?;
    let rows = tx.execute(
        "UPDATE client_groups SET name = ?1, mode = ?2 WHERE id = ?3",
        params![name, g.mode.as_str(), id],
    )?;
    let status = affected(rows)?;
    set_categories(&tx, id, &g.category_ids)?;
    tx.commit()?;
    Ok(status)
}

async fn delete_group(State(app): Shared, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    // The default group is protected: clients without a group land there.
    affected(app.db().execute(
        "DELETE FROM client_groups WHERE id = ?1 AND is_default = 0",
        [id],
    )?)
}

// --- clients ---

async fn list_clients(State(app): Shared) -> ApiResult<Json<Vec<Value>>> {
    let db = app.db();
    let rows = db
        .prepare("SELECT id, name, ip, group_id FROM clients ORDER BY name")?
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "name": r.get::<_, String>(1)?,
                "ip": r.get::<_, String>(2)?,
                "group_id": r.get::<_, Option<i64>>(3)?,
            }))
        })?
        .collect::<Result<_, _>>()?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct NewClient {
    name: String,
    ip: String,
    group_id: Option<i64>,
}

async fn create_client(State(app): Shared, Json(c): Json<NewClient>) -> Created {
    let name = name_of(&c.name)?;
    let ip = canonical_ip(c.ip.trim())?;
    let db = app.db();
    db.execute(
        "INSERT INTO clients (name, ip, group_id) VALUES (?1, ?2, ?3)",
        params![name, ip, c.group_id],
    )?;
    Ok(created(&db))
}

async fn delete_client(State(app): Shared, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    affected(
        app.db()
            .execute("DELETE FROM clients WHERE id = ?1", [id])?,
    )
}

// --- logs and stats ---

#[derive(Deserialize)]
struct LogQuery {
    #[serde(default)]
    blocked: bool,
    limit: Option<u32>,
    offset: Option<u32>,
}

async fn list_logs(State(app): Shared, Query(q): Query<LogQuery>) -> ApiResult<Json<Vec<Value>>> {
    let db = app.db();
    let rows = db
        .prepare(
            "SELECT id, ts, client_ip, client_name, group_name, url, allowed, reason, category
             FROM logs WHERE (?1 = 0 OR allowed = 0) ORDER BY id DESC LIMIT ?2 OFFSET ?3",
        )?
        .query_map(
            params![
                q.blocked,
                q.limit.unwrap_or(50).min(500),
                q.offset.unwrap_or(0)
            ],
            |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?,
                    "ts": r.get::<_, i64>(1)?,
                    "client_ip": r.get::<_, Option<String>>(2)?,
                    "client_name": r.get::<_, Option<String>>(3)?,
                    "group_name": r.get::<_, String>(4)?,
                    "url": r.get::<_, String>(5)?,
                    "allowed": r.get::<_, bool>(6)?,
                    "reason": r.get::<_, String>(7)?,
                    "category": r.get::<_, Option<String>>(8)?,
                }))
            },
        )?
        .collect::<Result<_, _>>()?;
    Ok(Json(rows))
}

/// Request counters cover the last 24 hours.
async fn stats(State(app): Shared) -> ApiResult<Json<Value>> {
    let db = app.db();
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0));
    let top = db
        .prepare(
            "SELECT host, COUNT(*) AS n FROM logs
             WHERE allowed = 0 AND ts >= unixepoch() - 86400
             GROUP BY host ORDER BY n DESC, host LIMIT 10",
        )?
        .query_map([], |r| {
            Ok(json!({ "host": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)? }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(json!({
        "total": count("SELECT COUNT(*) FROM logs WHERE ts >= unixepoch() - 86400")?,
        "blocked": count("SELECT COUNT(*) FROM logs WHERE allowed = 0 AND ts >= unixepoch() - 86400")?,
        "rules": count("SELECT COUNT(*) FROM rules WHERE enabled = 1")?,
        "clients": count("SELECT COUNT(*) FROM clients")?,
        "top_blocked": top,
    })))
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt;

    use super::*;

    const TOKEN: &str = "test-token-0123456789";

    fn app() -> Router {
        let db = store::init(Connection::open_in_memory().unwrap()).unwrap();
        router(Arc::new(App {
            db: Mutex::new(db),
            token: TOKEN.into(),
        }))
    }

    async fn call(app: &Router, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        let body = if body.is_null() {
            Body::empty()
        } else {
            Body::from(body.to_string())
        };
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("x-internal-token", TOKEN)
            .header("content-type", "application/json")
            .body(body)
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[tokio::test]
    async fn rejects_requests_without_token() {
        let request = Request::builder()
            .uri("/rules")
            .body(Body::empty())
            .unwrap();
        let response = app().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn client_group_decides_the_verdict_and_it_is_logged() {
        let app = app();
        let check = json!({ "url": "https://facebook.com/", "client_ip": "10.0.0.5", "log": true });

        let (_, before) = call(&app, "POST", "/check", check.clone()).await;
        assert_eq!(before["allowed"], true);

        let child = json!({ "name": "pc", "ip": "10.0.0.5", "group_id": 2 });
        let (status, _) = call(&app, "POST", "/clients", child).await;
        assert_eq!(status, StatusCode::CREATED);
        let (_, after) = call(&app, "POST", "/check", check).await;
        assert_eq!(after["allowed"], false);
        assert_eq!(after["category"], "Соцмережі");

        let (_, logs) = call(&app, "GET", "/logs?blocked=true", Value::Null).await;
        assert_eq!(logs.as_array().unwrap().len(), 1);
        let (_, stats) = call(&app, "GET", "/stats", Value::Null).await;
        assert_eq!(stats["total"], 2);
        assert_eq!(stats["blocked"], 1);
    }

    #[tokio::test]
    async fn client_is_found_however_the_ip_is_written() {
        let app = app();
        let child = json!({ "name": "pc", "ip": "fd00::a", "group_id": 2 });
        call(&app, "POST", "/clients", child).await;
        for ip in ["fd00::a", "FD00:0:0:0:0:0:0:A", "fd00::a%12"] {
            let check = json!({ "url": "facebook.com", "client_ip": ip });
            let (_, verdict) = call(&app, "POST", "/check", check).await;
            assert_eq!(verdict["client"], "pc", "{ip}");
        }
        let typo = json!({ "url": "facebook.com", "client_ip": "10.0.0" });
        let (status, _) = call(&app, "POST", "/check", typo).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn validates_rules_and_protects_default_group() {
        let app = app();
        let keyword_allow = json!({ "kind": "keyword", "pattern": "school", "action": "allow" });
        let (status, _) = call(&app, "POST", "/rules", keyword_allow).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let rule = json!({ "kind": "domain", "pattern": "New.TEST", "action": "block" });
        let (status, _) = call(&app, "POST", "/rules", rule.clone()).await;
        assert_eq!(status, StatusCode::CREATED);
        let (status, _) = call(&app, "POST", "/rules", rule).await;
        assert_eq!(status, StatusCode::CONFLICT);

        let (status, _) = call(&app, "DELETE", "/groups/1", Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}
