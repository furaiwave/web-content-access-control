mod api;
mod engine;
mod store;

use std::env;
use std::error::Error;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let var = |name: &str, default: &str| env::var(name).unwrap_or_else(|_| default.to_owned());

    let token = var("INTERNAL_TOKEN", "");
    if token.len() < 16 {
        return Err("INTERNAL_TOKEN must be set and at least 16 characters long".into());
    }
    let addr = var("BACKEND_ADDR", "127.0.0.1:4000");
    let retention: u32 = var("LOG_RETENTION_DAYS", "30").parse()?;
    let db = store::open(&var("DATABASE_PATH", "data/wcac.db"))?;
    let app = Arc::new(api::App {
        db: Mutex::new(db),
        token,
    });

    let purge = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(3600));
        loop {
            interval.tick().await;
            if let Err(e) = store::purge_logs(&purge.db(), retention) {
                eprintln!("log purge failed: {e}");
            }
        }
    });

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("backend listening on http://{addr}");
    axum::serve(listener, api::router(app))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
