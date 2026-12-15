use sqlx::mysql::MySqlPoolOptions;
use std::{path::Path, process::ExitCode};
use worthly_server::{agent, database_options, owners::valid_username};

const USAGE: &str = "usage: worthly-agent portfolios <username> | list <username> <portfolio-id> | issue <username> <portfolio-id> <label> <read|write> <token-file> | revoke <username> <credential-id>";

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
    let [command, username, tail @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    if !valid_username(username)
        || !matches!(
            (command.as_str(), tail.len()),
            ("portfolios", 0) | ("list" | "revoke", 1) | ("issue", 4)
        )
    {
        return Err(USAGE.into());
    }
    let path = std::env::var_os("WORTHLY_OWNER_DATABASE_URL_FILE")
        .ok_or("set WORTHLY_OWNER_DATABASE_URL_FILE to the provisioning credentials file")?;
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect_with(database_options(Path::new(&path))?)
        .await
        .map_err(|_| "could not connect with the provisioning database credentials")?;
    match (command.as_str(), tail) {
        ("portfolios", []) => {
            for (id, name) in agent::owned_portfolios(&pool, username).await? {
                println!("{id}\t{name}");
            }
        }
        ("list", [portfolio]) => {
            for credential in agent::list_credentials(&pool, username, portfolio.parse()?).await? {
                let scope = if credential.can_write {
                    "write"
                } else {
                    "read"
                };
                let revocation = credential
                    .revoked_at
                    .map(|date| format!("revoked {date} UTC"))
                    .unwrap_or_default();
                println!(
                    "{}\t{}\t{scope}\texpires {} UTC\t{revocation}",
                    credential.id, credential.label, credential.expires_at
                );
            }
        }
        ("issue", [portfolio, label, scope, file]) if valid_username(label) => {
            let can_write = match scope.as_str() {
                "read" => false,
                "write" => true,
                _ => return Err(USAGE.into()),
            };
            let id = agent::issue(
                &pool,
                username,
                portfolio.parse()?,
                label,
                can_write,
                Path::new(file),
            )
            .await?;
            println!("Created {scope} credential {id}. Token saved to the supplied file.");
        }
        ("revoke", [id]) => {
            if !agent::revoke(&pool, username, id.parse()?).await? {
                return Err("no active credential with that ID was found for this owner".into());
            }
            println!("Credential revoked.");
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
