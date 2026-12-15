# Working on Worthly

- Check the current branch and working tree before changing the app. The backend implementation branch starts from `initial-setup`, which contains the browser-only version. Preserve local files when moving between branches or worktrees.
- Use the local backend work plan for the implementation sequence. `PROJECT.md` describes the original project goals. Verify current behavior in `src/` before documenting it. `src/pages/` and `src/components/` contain the UI, `src/models/` contains the data types, and `src/services/` handles persistence and exchange rates.
- Keep `Investment.ods`, `portfolio-data.json`, and real portfolio values out of commits, fixtures, logs, and shared artifacts. Use synthetic data for tests and screenshots. Treat `dist/` and `target/` as generated output.
- Use `rust_decimal::Decimal` for monetary and exchange-rate calculations. When changing stored models, preserve existing snapshots and their original currencies and exchange rates.
- From a checkout with `Cargo.toml`, use `cargo fmt --check` and `cargo test` for Rust changes. Use `trunk build` to verify the browser build. For changes to snapshot entry or storage, check that a synthetic snapshot can be saved, edited, and recovered after a reload in a test browser profile.
- Run the Rust checks with `--manifest-path server/Cargo.toml` for the backend crate. For migration or snapshot persistence changes, also run the [MySQL integration checks](server/README.md#integration-checks) against a disposable MySQL 8.4 instance.
