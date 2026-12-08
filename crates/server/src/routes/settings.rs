//! Setup status for the dashboard. API keys are managed through Better Auth
//! (`/api/auth/api-key/*`), and dashboard sign-in through `/api/auth/*`.

use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Json;
use rusqlite::OptionalExtension;
use serde_json::json;

use crate::db::connection::db;

const SETUP_COMPLETE_KEY: &str = "setup_complete";

/// `GET /setup-status` — whether the owner finished setup or added a provider key.
async fn setup_status() -> Response {
    let (key_count, setup_complete) = {
        let conn = db().lock().await;
        let key_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM api_keys", [], |r| r.get(0))
            .unwrap_or(0);
        let setup_complete = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [SETUP_COMPLETE_KEY],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .ok()
            .flatten()
            .is_some_and(|value| value == "true");
        (key_count, setup_complete)
    };
    let mut response = Json(json!({
        "isSetup": key_count > 0 || setup_complete,
        "keyCount": key_count,
    }))
    .into_response();
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

/// `POST /setup-complete` — records that the owner intentionally finished the wizard.
async fn complete_setup() -> Response {
    let result = {
        let conn = db().lock().await;
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, 'true')",
            [SETUP_COMPLETE_KEY],
        )
    };
    match result {
        Ok(_) => Json(json!({ "success": true, "isSetup": true })).into_response(),
        Err(error) => crate::app::error_text(500, &error.to_string()),
    }
}

pub fn router() -> axum::Router {
    axum::Router::new()
        .route("/setup-status", get(setup_status))
        .route("/setup-complete", post(complete_setup))
}
