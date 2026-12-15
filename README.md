# Worthly

Worthly is a personal net worth tracker built with Rust, Yew, and WebAssembly. It turns periodic portfolio updates into a history of how your investments and savings change over time.

- Record dated snapshots of invested amounts and current values across platforms.
- View net worth over time, gains and losses, and how the latest snapshot is distributed across platforms.
- Track values in CZK, EUR, and USD. Worthly can look up exchange rates for a snapshot date, and you can enter rates manually when a lookup fails.

Snapshots and platform settings are saved in browser local storage. They are specific to the browser profile and the app’s address, including its port. Clearing site data removes them from that browser.

## Run locally

From the application checkout, install Rust with `rustup`, then run:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
trunk serve
```

Open <http://127.0.0.1:8080/>. Use **Platforms** to set up the accounts you track and **Add Snapshot** to record their values. The dashboard updates as you add snapshots.

If your checkout already has a compiled `dist/` directory, you can preview it without building:

```sh
python3 -m http.server 8080 --bind 127.0.0.1 --directory dist
```

Open the same address and navigate from the dashboard. For a static deployment, serve the build at the site root and route direct requests for app pages such as `/platforms` to `index.html`. The app loads Bootstrap and Chart.js from a CDN.

## MySQL persistence

The backend crate lives in `server/`. See the [database setup and migration guide](server/README.md) for MySQL 8.4 setup, permissions, and recovery. The browser build currently uses local storage.

## License

[MIT](LICENSE)
