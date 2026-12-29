//! The HTTP server: the board's page, and the API that it and the play gate watchers use.
//!
//! GET  /api/board               everything the page shows
//! GET  /api/gate                are games locked?
//! POST /api/refresh             sync now, whatever the age of the last sync
//! POST /api/tasks/{id}/{action} done, undo, discard or restore
//! POST /api/discard             {"ids": [...]}: discard several
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header, uri::Authority};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::task::JoinError;
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;

use crate::board::{BoardView, board_view};
use crate::config::Config;
use crate::db::{Db, Mark};
use crate::gate::{GateStatus, gate_status};
use crate::sources::{all_sources, select_sources};
use crate::sync::{LAST_ERROR, LAST_SYNCED, Syncer};
use crate::task::iso;

/// How long a gate check waits for a sync. Watchers give up after 10 seconds and
/// leave games unlocked, so answer from what's already known before then.
const GATE_SYNC_WAIT: Duration = Duration::from_secs(5);

#[derive(Clone)]
struct App {
    db: Arc<Db>,
    syncer: Arc<Syncer>,
}

/// Open the database and build the server's routes.
pub fn app(config: &Config) -> rusqlite::Result<(Router, Arc<Syncer>)> {
    let db = Arc::new(Db::open(&config.database_path)?);
    let (sources, errors) = select_sources(&config.sources, all_sources(config));
    let syncer = Syncer::new(db.clone(), sources, errors);
    Ok((router(db, syncer.clone(), &config.web_dir), syncer))
}

fn router(db: Arc<Db>, syncer: Arc<Syncer>, web_dir: &std::path::Path) -> Router {
    // Files under _app/immutable have a hash in their name. Everything else can change
    // when the board is updated, so browsers must check for a new version.
    let cached = |value| {
        SetResponseHeaderLayer::overriding(header::CACHE_CONTROL, HeaderValue::from_static(value))
    };
    let immutable = Router::new()
        .fallback_service(ServeDir::new(web_dir.join("_app/immutable")))
        .layer(cached("public, max-age=31536000, immutable"));
    let page = Router::new()
        .nest("/_app/immutable", immutable)
        .fallback_service(
            Router::new()
                .fallback_service(ServeDir::new(web_dir))
                .layer(cached("no-cache")),
        );

    Router::new()
        .route("/api/board", get(board))
        .route("/api/gate", get(gate))
        .route("/api/refresh", post(refresh))
        .route("/api/tasks/{id}/{action}", post(mark))
        .route("/api/discard", post(discard_many))
        .fallback_service(page)
        .layer(middleware::from_fn(only_our_pages))
        .with_state(App { db, syncer })
}

enum ApiError {
    Client(StatusCode, &'static str),
    Server(String),
}
impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Server(format!("database: {e}"))
    }
}
impl From<JoinError> for ApiError {
    fn from(e: JoinError) -> Self {
        Self::Server(format!("sync: {e}"))
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Client(status, message) => (status, message),
            Self::Server(detail) => {
                eprintln!("{} {detail}", iso(Utc::now()));
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong on the server",
                )
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

/// The board has no login: it trusts whoever can reach it. That includes your
/// browser, so refuse requests that other websites make through it.
async fn only_our_pages(request: Request, next: Next) -> Response {
    if is_our_page(request.headers()) {
        next.run(request).await
    } else {
        ApiError::Client(StatusCode::FORBIDDEN, "Not allowed from this address").into_response()
    }
}

fn is_our_page(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    let Some(host) = text(header::HOST) else {
        return false;
    };
    // A hostile site can point its own domain at 127.0.0.1, so check the name too.
    let Ok(authority) = host.parse::<Authority>() else {
        return false;
    };
    let name = authority.host().to_ascii_lowercase();
    let known = name == "localhost" || name == "127.0.0.1" || name.ends_with(".ts.net");
    // Browsers send Origin with every cross-site POST; other clients send none.
    let same_origin = headers.get(header::ORIGIN).is_none_or(|origin| {
        origin
            .to_str()
            .ok()
            .and_then(|o| o.split_once("://"))
            .is_some_and(|(_, from)| from.eq_ignore_ascii_case(host))
    });
    known && same_origin
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Board {
    #[serde(flatten)]
    view: BoardView,
    count: i64,
    last_synced_at: Option<String>,
    sync_error: Option<String>,
}

async fn board(State(app): State<App>) -> Result<Json<Board>, ApiError> {
    if let Some(sync) = app.syncer.sync_if_stale()? {
        sync.await??;
    }
    Ok(Json(Board {
        view: board_view(app.db.all_tasks()?, Utc::now()),
        count: app.db.completed_count()?,
        last_synced_at: app.db.meta(LAST_SYNCED)?,
        sync_error: app.db.meta(LAST_ERROR)?.filter(|e| !e.is_empty()),
    }))
}

async fn gate(State(app): State<App>) -> Result<Json<GateStatus>, ApiError> {
    if let Some(sync) = app.syncer.sync_if_stale()?
        && let Ok(done) = tokio::time::timeout(GATE_SYNC_WAIT, sync).await
    {
        done??;
    }
    Ok(Json(gate_status(app.db.all_tasks()?, Utc::now())))
}

async fn refresh(State(app): State<App>) -> Result<StatusCode, ApiError> {
    app.syncer.sync().await??;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    /// Marked by hand: there's no Canvas API access to verify it.
    Done,
    Undo,
    /// Not a real task: off the board, not counted, not missed.
    Discard,
    Restore,
}

async fn mark(
    State(app): State<App>,
    Path((id, action)): Path<(String, Action)>,
) -> Result<StatusCode, ApiError> {
    let now = iso(Utc::now());
    let (mark, at) = match action {
        Action::Done => (Mark::Completed, Some(now.as_str())),
        Action::Undo => (Mark::Completed, None),
        Action::Discard => (Mark::Discarded, Some(now.as_str())),
        Action::Restore => (Mark::Discarded, None),
    };
    if app.db.set_mark(&id, mark, at)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::Client(StatusCode::NOT_FOUND, "No such task"))
    }
}

#[derive(Deserialize)]
struct Ids {
    ids: Vec<String>,
}

async fn discard_many(
    State(app): State<App>,
    Json(Ids { ids }): Json<Ids>,
) -> Result<Json<serde_json::Value>, ApiError> {
    if ids.is_empty() {
        return Err(ApiError::Client(
            StatusCode::BAD_REQUEST,
            "Nothing selected",
        ));
    }
    let discarded = app.db.discard_many(&ids, &iso(Utc::now()))?;
    Ok(Json(json!({ "discarded": discarded })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::tests::Fake;
    use crate::task::test_task;
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt;

    const HOST: &str = "my-pc.tail1234.ts.net";

    fn test_app() -> Router {
        app_with_page("no-such-folder".as_ref())
    }

    fn app_with_page(web_dir: &std::path::Path) -> Router {
        let db = Arc::new(Db::in_memory().unwrap());
        let items = vec![
            test_task("a", "2999-01-01").item,
            test_task("b", "2999-01-02").item,
        ];
        let syncer = Syncer::new(db.clone(), vec![Box::new(Fake("fake", Ok(items)))], vec![]);
        router(db, syncer, web_dir)
    }

    async fn send(
        app: &Router,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (u16, serde_json::Value) {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = app
            .clone()
            .oneshot(request.body(Body::from(body.to_owned())).unwrap())
            .await
            .unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    #[tokio::test]
    async fn tasks_move_around_the_board() {
        let app = test_app();
        let counts = async || {
            let (status, b) = send(&app, "GET", "/api/board", &[("host", HOST)], "").await;
            assert_eq!(status, 200);
            let len = |key: &str| b[key].as_array().unwrap().len();
            (
                len("open"),
                len("completed"),
                len("discarded"),
                b["count"].as_i64().unwrap(),
            )
        };
        assert_eq!(counts().await, (2, 0, 0, 0));
        for (action, expected) in [
            ("done", (1, 1, 0, 1)),
            ("undo", (2, 0, 0, 0)),
            ("discard", (1, 0, 1, 0)),
            ("restore", (2, 0, 0, 0)),
        ] {
            let path = format!("/api/tasks/a/{action}");
            assert_eq!(
                send(&app, "POST", &path, &[("host", HOST)], "").await.0,
                204
            );
            assert_eq!(counts().await, expected, "after {action}");
        }

        let json = [("host", HOST), ("content-type", "application/json")];
        let (status, body) =
            send(&app, "POST", "/api/discard", &json, r#"{"ids":["a","b"]}"#).await;
        assert_eq!((status, body), (200, json!({ "discarded": 2 })));
        assert_eq!(counts().await, (0, 0, 2, 0));

        assert_eq!(
            send(&app, "POST", "/api/discard", &json, r#"{"ids":[]}"#)
                .await
                .0,
            400
        );
        assert_eq!(
            send(&app, "POST", "/api/tasks/nope/done", &json, "")
                .await
                .0,
            404
        );
        assert_eq!(
            send(&app, "GET", "/api/tasks/a/done", &json, "").await.0,
            405
        );
    }

    #[tokio::test]
    async fn refuses_other_websites() {
        let app = test_app();
        let post = async |headers: &[(&str, &str)]| {
            send(&app, "POST", "/api/refresh", headers, "").await.0
        };

        assert_eq!(
            post(&[("host", HOST), ("origin", "https://my-pc.tail1234.ts.net")]).await,
            204
        );
        assert_eq!(
            post(&[
                ("host", "localhost:7531"),
                ("origin", "http://localhost:7531")
            ])
            .await,
            204
        );
        assert_eq!(
            post(&[("host", HOST), ("origin", "https://evil.example")]).await,
            403
        );
        assert_eq!(post(&[("host", HOST), ("origin", "null")]).await, 403);
        // A hostile domain pointed at this computer matches its own Origin.
        assert_eq!(
            post(&[("host", "evil.example"), ("origin", "http://evil.example")]).await,
            403
        );
        assert_eq!(
            send(&app, "GET", "/api/board", &[("host", "evil.example")], "")
                .await
                .0,
            403
        );
    }

    #[tokio::test]
    async fn serves_the_page_and_only_caches_hashed_files() {
        let dir = std::env::temp_dir().join(format!("board-page-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("_app/immutable")).unwrap();
        std::fs::write(dir.join("index.html"), "page").unwrap();
        std::fs::write(dir.join("_app/immutable/a1b2.js"), "script").unwrap();
        let app = app_with_page(&dir);
        let get = async |path: &str, host: &str| {
            let request = Request::builder().uri(path).header("host", host);
            let response = app
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            let cache = response
                .headers()
                .get("cache-control")
                .map(|v| v.to_str().unwrap().to_owned());
            (response.status().as_u16(), cache.unwrap_or_default())
        };

        assert_eq!(get("/", HOST).await, (200, "no-cache".into()));
        let (status, cache) = get("/_app/immutable/a1b2.js", HOST).await;
        assert_eq!(status, 200);
        assert!(cache.contains("immutable"));
        assert_eq!(get("/nope", HOST).await.0, 404);
        assert_eq!(get("/", "evil.example").await.0, 403);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
