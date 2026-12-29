//! Starting the server: the same for the desktop app and for running it on its own.
use std::future::Future;
use std::sync::Arc;

use axum::Router;
use tokio::net::TcpListener;

use crate::{api, config::Config, sync::Syncer};

pub struct Server {
    listener: TcpListener,
    app: Router,
    syncer: Arc<Syncer>,
}

/// Claims the port and opens the database, so a problem with either is known
/// before anything is shown.
pub async fn start(config: &Config) -> Result<Server, String> {
    // This computer only: `tailscale serve` shares it with your other devices.
    let listener = TcpListener::bind(("127.0.0.1", config.port))
        .await
        .map_err(|e| format!("Can't listen on port {}: {e}", config.port))?;
    let (app, syncer) = api::app(config)
        .map_err(|e| format!("Can't open {}: {e}", config.database_path.display()))?;
    Ok(Server {
        listener,
        app,
        syncer,
    })
}

impl Server {
    pub fn syncer(&self) -> Arc<Syncer> {
        self.syncer.clone()
    }

    pub async fn run(self, stop: impl Future<Output = ()> + Send + 'static) -> Result<(), String> {
        axum::serve(self.listener, self.app)
            .with_graceful_shutdown(stop)
            .await
            .map_err(|e| e.to_string())
    }
}
