# Deploy Worthly on sodium

The GitHub workflow tests and builds the browser assets and app image. After a successful build on `main`, it publishes `worthly-release.tar.gz` and its checksum under the public prerelease tag `build-<revision>`. The timer on sodium checks every five minutes and downloads the published release for the current `main` revision without GitHub credentials. The updater also recognizes the legacy `sodium-<revision>` tag format. It verifies the published checksum and checks the revision in the release manifest and app image. A failed or pending build leaves the current release serving.

The deployment operates on the Compose stack at `/opt/stacks/worthly`. MySQL, certificates and secrets live under `/mnt/ssd/worthly`. The deployment writes a Compose override that selects the new API image and frontend directory. It preserves the existing Caddy and networking configuration.

## Install the pull deployment

On sodium, install `deploy.py` as `/usr/local/libexec/worthly-deploy` and install the service and timer into `/etc/systemd/system`. Create `/mnt/ssd/worthly/releases` as a root-owned directory with mode `0700`. In `/etc/worthly/deploy.env`, set `WORTHLY_HEALTH_ORIGIN` to the direct HTTPS origin of the Worthly web container and set `WORTHLY_HEALTH_RESOLVE` to the Curl resolve mapping for that origin in the form `hostname:port:address`.

For an existing deployment without a Compose override, seed `releases/deployed.json` with `revision` set to the full commit of the running image, `migrations` set to `git rev-parse <revision>:server/migrations`, and `initial` set to `true`. A successful automated rollout replaces this baseline.

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now worthly-deploy.timer
sudo systemctl start worthly-deploy.service
sudo journalctl -u worthly-deploy.service -n 40
```

The workflow can also be run manually on `main` to publish a missing release.

## Verify and recover

After activation, the deployment checks that the HTTPS upstream serves the release's frontend and that the API requires a session. If a release with an unchanged migration tree fails to start or pass those checks, sodium restores the previous app and frontend.

When the migration tree changes, the deployer stops API writes, takes and verifies a private MySQL dump, then runs the new release's migration binary. If a migration or subsequent validation fails, it keeps the API stopped and records the backup and candidate revision in `releases/migration-pending.json`. Inspect the error and follow the [database recovery guide](../../server/README.md#upgrade-and-recover) before resuming the service. Remove the pending marker only after recovering the prior schema or verifying the new release and recording its revision.
