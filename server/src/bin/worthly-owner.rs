use sqlx::mysql::MySqlPoolOptions;
use std::{io::IsTerminal, path::Path, process::ExitCode};
use worthly_server::{
    database_options,
    owners::{hash_password, provision, reset_password, valid_username},
};

#[tokio::main(flavor = "current_thread")]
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
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (username, portfolio) = match args.as_slice() {
        [command, username, portfolio] if command == "add" => (username, Some(portfolio)),
        [command, username] if command == "reset-password" => (username, None),
        _ => {
            return Err(
                "usage: worthly-owner add <username> <portfolio> | reset-password <username>"
                    .into(),
            )
        }
    };
    if !valid_username(username) || portfolio.is_some_and(|name| !valid_username(name)) {
        return Err("username and portfolio names must have 1–191 characters without surrounding whitespace or control characters".into());
    }
    let path = std::env::var_os("WORTHLY_OWNER_DATABASE_URL_FILE")
        .ok_or("set WORTHLY_OWNER_DATABASE_URL_FILE to the provisioning credentials file")?;
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect_with(database_options(Path::new(&path))?)
        .await
        .map_err(|_| "could not connect with the provisioning database credentials")?;

    let password = if std::io::stdin().is_terminal() {
        let password = rpassword::prompt_password("Password: ")?;
        if password != rpassword::prompt_password("Confirm password: ")? {
            return Err("passwords do not match".into());
        }
        password
    } else {
        let mut password = String::new();
        std::io::stdin().read_line(&mut password)?;
        password.trim_end_matches(['\r', '\n']).to_owned()
    };
    if password.chars().count() < 15 || password.len() > 1024 {
        return Err("use a password with at least 15 characters and at most 1024 bytes".into());
    }
    let hash = hash_password(&password)?;
    if let Some(portfolio) = portfolio {
        provision(&pool, username, portfolio, &hash)
            .await
            .map_err(|error| {
                if error
                    .as_database_error()
                    .is_some_and(|db| db.is_unique_violation())
                {
                    "the username is already in use"
                } else {
                    "could not provision the owner and portfolio"
                }
            })?;
        println!("Owner and portfolio created");
    } else {
        reset_password(&pool, username, &hash)
            .await
            .map_err(|_| "could not reset the password for that username")?;
        println!("Password reset and sessions revoked");
    }
    Ok(())
}
