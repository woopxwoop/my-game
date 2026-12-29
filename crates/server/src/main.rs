//! Runs the board's server on its own. Run it from the folder holding .env.
use std::path::Path;

use board_server::{api, config::Config};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), String> {
    let config = Config::load(Path::new(".env"))?;
    let app = api::app(&config)
        .map_err(|e| format!("Can't open {}: {e}", config.database_path.display()))?;
    // This computer only: `tailscale serve` shares it with your other devices.
    let address = ("127.0.0.1", config.port);
    let listener = TcpListener::bind(address)
        .await
        .map_err(|e| format!("Can't listen on port {}: {e}", config.port))?;
    if !config.web_dir.join("index.html").exists() {
        eprintln!(
            "No page in {}: run `pnpm build`. The API works without it.",
            config.web_dir.display()
        );
    }
    println!("Listening on http://127.0.0.1:{}", config.port);
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| e.to_string())
}
