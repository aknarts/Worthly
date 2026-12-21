# Working on Worthly

- Check the current branch and working tree before changing the app. At the time these instructions were written, `main` tracked only `LICENSE` and `initial-setup` contained the application source. Inspect it in place with `git ls-tree -r --name-only initial-setup` or `git show initial-setup:Cargo.toml`. Preserve local files when moving between branches.
- Use `PROJECT.md` on the source branch for project goals and planned features. Verify current behavior in `src/` before documenting it. `src/pages/` and `src/components/` contain the UI, `src/models/` contains the data types, and `src/services/` handles persistence and exchange rates.
- Keep `Investment.ods`, `portfolio-data.json`, and real portfolio values out of commits, fixtures, logs, and shared artifacts. Use synthetic data for tests and screenshots. Treat `dist/` and `target/` as generated output.
- Use `rust_decimal::Decimal` for monetary and exchange-rate calculations. When changing stored models, preserve existing snapshots and their original currencies and exchange rates.
- From a checkout with `Cargo.toml`, use `cargo fmt --check` and `cargo test` for Rust changes. Use `trunk build` to verify the browser build. For changes to snapshot entry or storage, check that a synthetic snapshot can be saved, edited, and recovered after a reload in a test browser profile.
