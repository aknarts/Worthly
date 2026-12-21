use axum::http::{HeaderValue, Uri};
use sqlx::mysql::MySqlPoolOptions;
use std::{net::SocketAddr, path::Path, process::ExitCode};
use worthly_server::{api, database_options};

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let bind: SocketAddr = std::env::var("WORTHLY_API_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8081".into())
        .parse()?;
    if !bind.ip().is_loopback() {
        return Err("the Worthly API must bind to a loopback address".into());
    }
    let origin = std::env::var("WORTHLY_ORIGIN").unwrap_or_else(|_| "http://127.0.0.1:8080".into());
    let uri: Uri = origin.parse()?;
    if uri.host().is_none()
        || uri
            .authority()
            .is_some_and(|authority| authority.as_str().contains('@'))
        || origin.ends_with('/')
        || uri
            .path_and_query()
            .is_some_and(|path| path.as_str() != "/")
        || !(uri.scheme_str() == Some("https")
            || (uri.scheme_str() == Some("http") && uri.host() == Some("127.0.0.1")))
    {
        return Err(
            "WORTHLY_ORIGIN must be the full HTTPS origin or an HTTP origin on 127.0.0.1".into(),
        );
    }
    let path = std::env::var_os("WORTHLY_DATABASE_URL_FILE")
        .ok_or("set WORTHLY_DATABASE_URL_FILE to the runtime credentials file")?;
    let pool = MySqlPoolOptions::new()
        .max_connections(8)
        .connect_with(database_options(Path::new(&path))?)
        .await
        .map_err(|_| "could not connect with the runtime database credentials")?;
    let listener = tokio::net::TcpListener::bind(bind).await?;
    let mut state = api::AppState::new(pool, HeaderValue::from_str(&origin)?)?;
    if let Some(path) = std::env::var_os("WORTHLY_TRADING212_KEY_FILE") {
        state = state.with_trading212_key_file(Path::new(&path))?;
    }
    let app = api::router(state);
    println!("Worthly API listening on {}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}
