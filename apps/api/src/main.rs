mod auth;
mod catalogue;
mod measurements;

use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde::Serialize;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{env, time::Duration};
use tokio::net::TcpListener;

// Shared dependencies available to API handlers.
#[derive(Clone)]
struct AppState {
    // PostgreSQL connection pool.
    db: PgPool,
}

// Defines the JSON structure of a health response.
#[derive(Serialize)]
struct HealthResponse {
    application: &'static str,
    status: &'static str,
    database: &'static str,
}

// Checks whether the Rust API process is alive.
async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        application: "stamps-kitchen",
        status: "ok",
        database: "not_checked",
    })
}

// Checks whether PostgreSQL is accessible.
async fn readiness(State(state): State<AppState>) -> (StatusCode, Json<HealthResponse>) {
    // Executes a lightweight database query with a timeout.
    let result = tokio::time::timeout(
        Duration::from_secs(3),
        sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&state.db),
    )
    .await;

    // Returns a response based on database availability.
    match result {
        Ok(Ok(1)) => (
            StatusCode::OK,
            Json(HealthResponse {
                application: "stamps-kitchen",
                status: "ready",
                database: "connected",
            }),
        ),

        // Reports unavailability without exposing credentials.
        _ => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(HealthResponse {
                application: "stamps-kitchen",
                status: "unavailable",
                database: "unavailable",
            }),
        ),
    }
}

// Initializes the asynchronous Tokio runtime.
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Loads the local .env configuration if present.
    dotenvy::dotenv().ok();

    // Initializes structured logging.
    tracing_subscriber::fmt::init();

    // Retrieves the database connection configuration.
    let database_url = env::var("DATABASE_URL")?;

    // Retrieves the server host and port.
    let host = env::var("APP_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());

    let port = env::var("APP_PORT").unwrap_or_else(|_| "8080".to_string());

    // Creates a reusable pool of database connections.
    let db = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&database_url)
        .await?;

    // Creates the shared application state.
    let state = AppState { db };

    // Registers the initial API endpoints.
    let app = Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/ready", get(readiness))
        .merge(catalogue::routes())
        .merge(measurements::routes())
        .merge(auth::recipe_categories::routes())
        .merge(auth::market::routes())
        .merge(auth::equipment_catalogue::routes())
        .merge(auth::diet_lookups::routes())
        .merge({
            auth::start_planning_worker(&state.db);
            auth::routes(&host, &state.db)
        })
        .with_state(state);

    // Combines the host and port into a listening address.
    let address = format!("{host}:{port}");

    // Opens a TCP listener for incoming HTTP requests.
    let listener = TcpListener::bind(&address).await?;

    // Reports the successful initialization.
    tracing::info!("Stamps Kitchen listening on {}", address);

    // Starts the HTTP server.
    let service = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
    axum::serve(listener, service).await?;

    Ok(())
}
