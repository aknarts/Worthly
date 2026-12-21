#!/bin/bash
set -euo pipefail

output=$1
revision=$(git rev-parse HEAD)
migrations=$(git rev-parse HEAD:server/migrations)
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT

mkdir -p "$stage/image/bin" "$stage/release"
cargo build --locked --release --manifest-path server/Cargo.toml \
  --bin worthly-server --bin worthly-migrate --bin worthly-owner --bin worthly-agent
env -u NO_COLOR trunk build --locked --release --dist "$stage/release/dist"

for bin in worthly-server worthly-migrate worthly-owner worthly-agent; do
  install -s "server/target/release/$bin" "$stage/image/bin/"
done
image="worthly-api:$revision"
docker build --file deploy/sodium/Dockerfile --tag "$image" \
  --label "org.opencontainers.image.revision=$revision" "$stage/image"
status=0
output_check=$(docker run --rm "$image" 2>&1) || status=$?
[[ $status == 1 && $output_check == 'set WORTHLY_DATABASE_URL_FILE to the runtime credentials file' ]]
docker image save --output "$stage/release/image.tar" "$image"

printf '{"revision":"%s","migrations":"%s"}\n' "$revision" "$migrations" \
  > "$stage/release/release.json"
tar -C "$stage/release" -czf "$output" release.json image.tar dist
