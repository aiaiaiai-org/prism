// © 2026 aiaiaiai · aiaiaiai.org
// SPDX-License-Identifier: Apache-2.0

//! `prism-state`: serves records on the Unix socket named by PRISM_STATE_SOCKET, stored in the
//! PostgreSQL named by the standard PGHOST (normally the database's socket directory), PGPORT,
//! PGUSER and PGDATABASE. The role needs no password; none of these values is a secret.

use std::os::unix::fs::PermissionsExt;

use prism_state_server::{router, system_clock};
use prism_state_store::Store;
use tokio::net::UnixListener;

#[tokio::main]
async fn main() {
    if let Err(message) = run().await {
        eprintln!("prism-state: {message}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let socket =
        std::env::var("PRISM_STATE_SOCKET").map_err(|_| "PRISM_STATE_SOCKET is required")?;
    let mut store = Store::connect_with(&database_config()?)
        .await
        .map_err(|error| format!("database: {error}"))?;
    store
        .migrate()
        .await
        .map_err(|error| format!("migration: {error}"))?;

    // A socket left by a previous run would make bind fail; it is ours to replace.
    match std::fs::remove_file(&socket) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot replace {socket}: {error}")),
    }
    let listener = UnixListener::bind(&socket)
        .map_err(|error| format!("cannot listen on {socket}: {error}"))?;
    // Owner and group only: whoever shares the volume and the group is the hub.
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o660))
        .map_err(|error| format!("cannot restrict {socket}: {error}"))?;
    eprintln!("prism-state: listening on {socket}");

    axum::serve(listener, router(store, system_clock()))
        .with_graceful_shutdown(async {
            // A container is stopped with SIGTERM; a terminal with Ctrl-C.
            let mut term =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                    .expect("SIGTERM can be watched");
            tokio::select! {
                _ = term.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        })
        .await
        .map_err(|error| format!("server: {error}"))
}

fn database_config() -> Result<tokio_postgres::Config, String> {
    let required = |name: &str| std::env::var(name).map_err(|_| format!("{name} is required"));
    let mut config = tokio_postgres::Config::new();
    config
        .host(required("PGHOST")?)
        .user(required("PGUSER")?)
        .dbname(required("PGDATABASE")?);
    if let Ok(port) = std::env::var("PGPORT") {
        config.port(port.parse().map_err(|_| "PGPORT must be a port number")?);
    }
    Ok(config)
}
