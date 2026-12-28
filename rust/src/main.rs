use lovelog::{build_app, config::AppConfig, db::MemoryRepository, state::AppState};
use sqlx::postgres::PgPoolOptions;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;
use tokio::net::TcpListener;
use tracing::{error, info, warn};

fn load_env_files() {
    if Path::new(".env.local").exists() {
        let _ = dotenvy::from_filename(".env.local");
    } else {
        let _ = dotenvy::dotenv();
    }
}

#[tokio::main]
async fn main() {
    load_env_files();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "lovelog=info,tower_http=info".into()),
        )
        .init();

    let config = match AppConfig::from_env() {
        Ok(c) => c,
        Err(err) => {
            error!("Configuration error: {err}");
            std::process::exit(1);
        }
    };

    info!(
        upload_dir = %config.upload_dir.display(),
        fallback_upload_dir = %config.fallback_upload_dir.display(),
        pool_size = config.db_pool_size,
        "Starting Lovelog Rust server"
    );

    let pool = match PgPoolOptions::new()
        .max_connections(config.db_pool_size)
        .acquire_timeout(Duration::from_secs(15))
        .connect(&config.database_url)
        .await
    {
        Ok(p) => {
            info!("Connected to PostgreSQL");
            Some(MemoryRepository::new(p))
        }
        Err(err) => {
            warn!("Initial PostgreSQL connection failed: {err}");
            std::process::exit(1);
        }
    };

    let bind_addr: SocketAddr = format!("{}:{}", config.host, config.port)
        .parse()
        .unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], config.port)));

    let app = build_app(AppState::new(config, pool));

    let listener = TcpListener::bind(bind_addr)
        .await
        .expect("Failed to bind TCP listener");

    info!("Lovelog Full-Rust server listening on http://{bind_addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("Server exited with error");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    info!("Shutdown signal received, stopping gracefully");
}
