#!/usr/bin/env python3
import argparse
import fcntl
import gzip
import hashlib
import json
import os
import re
import shutil
import subprocess
import tarfile
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path
from urllib.parse import urlsplit


REPOSITORY = "aknarts/Worthly"
SOURCE = f"https://github.com/{REPOSITORY}.git"
ASSET = "worthly-release.tar.gz"
STACK = Path("/opt/stacks/worthly")
DATA = Path("/mnt/ssd/worthly")
RELEASES = DATA / "releases"
STATE = RELEASES / "deployed.json"
PENDING = RELEASES / "migration-pending.json"
OVERRIDE = STACK / "compose.override.yaml"
MANAGED = "# Managed by worthly-deploy\n"
CA = DATA / "caddy-data/caddy/pki/authorities/local/root.crt"
SHA = re.compile(r"[0-9a-f]{40}")


class HttpsRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, new_url):
        if urlsplit(new_url).scheme != "https":
            raise RuntimeError("GitHub redirected the release to a non-HTTPS URL.")
        return super().redirect_request(req, fp, code, msg, headers, new_url)


def git(*args, cwd=None):
    return subprocess.check_output(
        ["git", "-c", "credential.helper=", *args],
        cwd=cwd,
        text=True,
        env={**os.environ, "GIT_TERMINAL_PROMPT": "0"},
        timeout=30,
    )


def main_revision():
    ref = git("ls-remote", "--exit-code", SOURCE, "refs/heads/main")
    revision = ref.split("\t", 1)[0]
    if not SHA.fullmatch(revision):
        raise RuntimeError("GitHub returned an invalid main revision.")
    return revision


def find_release(revision):
    opener = urllib.request.build_opener(HttpsRedirect())
    for prefix in ("build", "sodium"):
        url = f"https://github.com/{REPOSITORY}/releases/download/{prefix}-{revision}/{ASSET}"
        try:
            with opener.open(url + ".sha256", timeout=30) as response:
                checksum = response.read(256).decode("ascii").strip()
        except urllib.error.HTTPError as error:
            if error.code == 404:
                continue
            raise
        expected = re.fullmatch(rf"([0-9a-f]{{64}})  {re.escape(ASSET)}", checksum)
        if expected is None:
            raise RuntimeError("The published release checksum is invalid.")
        return url, expected[1]
    return None


def advances_deployed_revision(deployed, revision):
    history = RELEASES / "history.git"
    if not history.exists():
        git("init", "--bare", str(history))
    git("fetch", "--quiet", "--no-tags", SOURCE, "refs/heads/main:refs/heads/main", cwd=history)
    if git("rev-parse", "refs/heads/main", cwd=history).strip() != revision:
        return False
    git("merge-base", "--is-ancestor", deployed, revision, cwd=history)
    return True


def download_release(url, expected_digest, revision, staging):
    archive = staging / ASSET
    with urllib.request.build_opener(HttpsRedirect()).open(url, timeout=60) as result:
        with archive.open("wb") as file:
            shutil.copyfileobj(result, file)
    with archive.open("rb") as file:
        digest = hashlib.file_digest(file, "sha256").hexdigest()
    if expected_digest != digest:
        raise RuntimeError("The release archive failed its GitHub checksum.")
    with tarfile.open(archive, mode="r:gz") as payload:
        payload.extractall(staging, filter="data")
    manifest = json.loads((staging / "release.json").read_text())
    if manifest["revision"] != revision or not SHA.fullmatch(manifest["migrations"]):
        raise RuntimeError("The release manifest does not match GitHub main.")
    if not (staging / "dist/index.html").is_file() or not (staging / "image.tar").is_file():
        raise RuntimeError("The release is missing its frontend or app image.")
    return manifest


def compose(*args):
    subprocess.run(["docker", "compose", *args], cwd=STACK, check=True)


def atomic_write(path, contents):
    temp = path.with_suffix(path.suffix + ".new")
    temp.write_text(contents)
    temp.replace(path)


def set_override(revision):
    if revision is None:
        OVERRIDE.unlink(missing_ok=True)
        return
    image = f"worthly-api:{revision}"
    atomic_write(
        OVERRIDE,
        MANAGED
        + f"services:\n  api:\n    image: {image}\n  maintenance:\n    image: {image}\n"
        + f"  web:\n    volumes:\n      - {RELEASES / revision / 'dist'}:/srv:ro\n",
    )


def verify_ready(dist):
    curl = [
        "curl", "--silent", "--noproxy", "*", "--max-time", "3",
        "--cacert", str(CA), "--resolve", os.environ["WORTHLY_HEALTH_RESOLVE"],
    ]
    base = os.environ["WORTHLY_HEALTH_ORIGIN"]
    expected = (dist / "index.html").read_bytes()
    for _ in range(20):
        session = subprocess.run(
            [*curl, "-o", "/dev/null", "-w", "%{http_code}", base + "/api/session"],
            capture_output=True,
        )
        if session.returncode == 0 and session.stdout == b"401":
            frontend = subprocess.run([*curl, "--fail", base + "/"], capture_output=True)
            if frontend.returncode == 0 and frontend.stdout == expected:
                return
        time.sleep(2)
    raise RuntimeError("Worthly failed its HTTPS API or frontend check.")


def backup_database(revision):
    backups = DATA / "backups"
    backups.mkdir(mode=0o700, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=backups, suffix=".partial", delete=False) as target:
        partial = Path(target.name)
        try:
            with subprocess.Popen(
                [
                    str(STACK / "db-admin"), "mysqldump", "-uroot", "--single-transaction",
                    "--no-tablespaces", "--set-gtid-purged=OFF", "--hex-blob", "worthly",
                ],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
            ) as dump:
                with gzip.GzipFile(fileobj=target, mode="wb") as compressed:
                    shutil.copyfileobj(dump.stdout, compressed)
                if dump.wait() != 0:
                    raise RuntimeError("MySQL backup failed.")
            target.flush()
            os.fsync(target.fileno())
            with gzip.open(partial, "rb") as archive:
                while archive.read(1024 * 1024):
                    pass
            backup = backups / f"before-{revision}-{time.time_ns()}.sql.gz"
            partial.replace(backup)
        finally:
            partial.unlink(missing_ok=True)
    return backup


def activate(previous, manifest):
    revision = manifest["revision"]
    migration_changed = manifest["migrations"] != previous["migrations"]
    if OVERRIDE.exists() and not OVERRIDE.read_text().startswith(MANAGED):
        raise RuntimeError("An unmanaged Compose override is already installed.")
    if migration_changed:
        compose("stop", "api")
        try:
            backup = backup_database(revision)
        except Exception:
            compose("up", "-d", "--no-deps", "api")
            raise
        atomic_write(PENDING, json.dumps({"target": revision, "backup": str(backup)}) + "\n")
    try:
        set_override(revision)
        compose("config", "--quiet")
        if migration_changed:
            compose("run", "--rm", "--no-deps", "-T", "maintenance", "worthly-migrate")
        compose("up", "-d", "--no-deps", "--force-recreate", "web", "api")
        verify_ready(RELEASES / revision / "dist")
        atomic_write(STATE, json.dumps(manifest) + "\n")
        PENDING.unlink(missing_ok=True)
    except Exception:
        if migration_changed:
            compose("stop", "api")
        else:
            previous_revision = previous["revision"]
            set_override(None if previous.get("initial") else previous_revision)
            compose("up", "-d", "--no-deps", "--force-recreate", "web", "api")
            previous_dist = STACK / "dist" if previous.get("initial") else RELEASES / previous_revision / "dist"
            verify_ready(previous_dist)
        raise


def deploy(check):
    previous = json.loads(STATE.read_text())
    if not SHA.fullmatch(previous["revision"]) or not SHA.fullmatch(previous["migrations"]):
        raise RuntimeError("The recorded deployment revision or migration tree is invalid.")
    if PENDING.exists():
        if previous["revision"] != json.loads(PENDING.read_text())["target"]:
            raise RuntimeError("A prior schema rollout needs recovery before deployment can continue.")
        if not check:
            PENDING.unlink()
    revision = main_revision()
    if revision == previous["revision"]:
        print(f"Worthly is already at GitHub main {revision[:12]}.")
        return
    release_asset = find_release(revision)
    if release_asset is None:
        print(f"Waiting for a successful release for GitHub main {revision[:12]}.")
        return
    url, digest = release_asset
    if not advances_deployed_revision(previous["revision"], revision):
        print("GitHub main moved during preparation. Waiting for the newer release.")
        return
    if check:
        print(f"GitHub main {revision[:12]} has a successful release.")
        return
    with tempfile.TemporaryDirectory(dir=RELEASES, prefix=".staging-") as directory:
        staging = Path(directory)
        manifest = download_release(url, digest, revision, staging)
        image = f"worthly-api:{revision}"
        subprocess.run(["docker", "image", "load", "--input", staging / "image.tar"], check=True)
        label = subprocess.check_output(
            ["docker", "image", "inspect", "--format",
             '{{index .Config.Labels "org.opencontainers.image.revision"}}', image],
            text=True,
        ).strip()
        if label != revision:
            raise RuntimeError("The app image does not match the release revision.")
        release = RELEASES / revision
        release.mkdir(exist_ok=True)
        dist = release / "dist"
        if not dist.exists():
            (staging / "dist").replace(dist)
        elif (dist / "index.html").read_bytes() != (staging / "dist/index.html").read_bytes():
            raise RuntimeError("An interrupted rollout left a different frontend for this revision.")
    if main_revision() != revision:
        print("GitHub main moved during preparation. Waiting for the newer release.")
        return
    activate(previous, manifest)
    print(f"Deployed Worthly {revision[:12]}.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Pull the latest verified Worthly release from GitHub main.")
    parser.add_argument("--check", action="store_true", help="Check for a release without deploying.")
    args = parser.parse_args()
    try:
        with (RELEASES / ".deploy.lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            deploy(args.check)
    except urllib.error.HTTPError as error:
        raise SystemExit(f"GitHub returned HTTP {error.code}.") from None
    except urllib.error.URLError:
        raise SystemExit("Unable to reach the GitHub release service.") from None
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error)) from None
