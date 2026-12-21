use sqlx::{Connection, MySqlConnection};
use std::path::Path;
use std::process::ExitCode;
use worthly_server::{database_options, MIGRATOR};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => {
            println!("Worthly migrations are up to date");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::var_os("WORTHLY_MIGRATION_DATABASE_URL_FILE")
        .ok_or("set WORTHLY_MIGRATION_DATABASE_URL_FILE to the migration credentials file")?;
    let options = database_options(Path::new(&path))?;
    let mut connection = MySqlConnection::connect_with(&options)
        .await
        .map_err(|_| "could not connect to MySQL with the migration credentials")?;
    MIGRATOR.run(&mut connection).await?;
    Ok(())
}
