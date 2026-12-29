//! Runs the board's server on its own, without the desktop app. Run it from the
//! folder holding .env.
use std::path::Path;

use board_server::{config::Config, server};

#[tokio::main]
async fn main() -> Result<(), String> {
    let config = Config::load(Path::new(""))?;
    let server = server::start(&config).await?;
    if !config.web_dir.join("index.html").exists() {
        eprintln!(
            "No page in {}: run `pnpm build`. The API works without it.",
            config.web_dir.display()
        );
    }
    println!("Listening on http://127.0.0.1:{}", config.port);
    server
        .run(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}
