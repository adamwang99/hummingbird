"""Makes a release that running programs update to: `python tools/release.py KEY_FILE [--publish]`.

The version comes from Cargo.toml. Without --publish the files only appear in
target/dist: Hummingbird.exe and update.txt, the signed feed. With it they go to
GitHub, where every Hummingbird looks for `latest/download/update.txt`.

KEY_FILE is secret and must stay out of the repository. Always use the same one:
a program only trusts the key it was built with.
"""
import os
import re
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPOSITORY = "adamwang99/hummingbird"
DIST = ROOT / "target" / "dist"


def run(*command, **env):
    done = subprocess.run([str(c) for c in command], cwd=ROOT, env={**os.environ, **env}, stdout=subprocess.PIPE, encoding="utf8")
    if done.returncode:
        sys.exit(f"failed: {command[0]} {command[1]}")
    return done.stdout.strip()


def wait_for(url, content):
    """GitHub needs a moment until everybody gets a new release."""
    for _ in range(24):
        try:
            if urllib.request.urlopen(url, timeout=30).read() == content:
                return
        except urllib.error.HTTPError:
            pass
        time.sleep(5)
    sys.exit("released, but the public feed is still not the new one: look at it by hand")


def main():
    key, publish = Path(sys.argv[1]).resolve(), "--publish" in sys.argv[2:]
    if ROOT in key.parents and not run("git", "check-ignore", key):
        sys.exit("the key must not lie where git sees it")
    version = re.search(r'^version = "(\d+\.\d+\.\d+)"', (ROOT / "Cargo.toml").read_text(encoding="utf8"), re.M)[1]
    tag = f"v{version}"
    log = (ROOT / "CHANGELOG.md").read_text(encoding="utf8")
    notes = re.search(rf"^## {re.escape(version)}\b[^\n]*\n(.*?)(?=^## |\Z)", log, re.M | re.S)
    if not notes:
        sys.exit(f"describe {version} in CHANGELOG.md first")
    if publish:
        if run("git", "status", "--porcelain"):
            sys.exit("commit your changes first")
        run("git", "fetch", "--tags", "origin")
        if run("git", "rev-parse", "HEAD") != run("git", "rev-parse", "origin/main"):
            sys.exit("push main first")
        if run("git", "tag", "--list", tag):
            sys.exit(f"{tag} exists already: raise the version in Cargo.toml")
        if run("gh", "repo", "view", REPOSITORY, "--json", "isPrivate", "-q", ".isPrivate") != "false":
            sys.exit("the repository is private: nobody could download the update")

    run("cargo", "build", "-q", "--profile", "quick", "--example", "sign_update")
    signer = ROOT / "target" / "quick" / "examples" / "sign_update.exe"
    public = run(signer, "--public", key)
    # Only this address may be in a release, whatever the tests used.
    feed = f"https://github.com/{REPOSITORY}/releases/latest/download/update.txt"
    run("cargo", "build", "-q", "--release", "--bin", "Hummingbird", HUMMINGBIRD_PUBLIC_KEY=public,
        HUMMINGBIRD_VERSION=version, HUMMINGBIRD_FEED_URL=feed)
    DIST.mkdir(parents=True, exist_ok=True)
    exe, update = DIST / "Hummingbird.exe", DIST / "update.txt"
    shutil.copy(ROOT / "target" / "release" / "Hummingbird.exe", exe)
    data = exe.read_bytes()
    assert public.encode() in data and feed.encode() in data, "the program could not update itself"
    url = f"https://github.com/{REPOSITORY}/releases/download/{tag}/Hummingbird.exe"
    update.write_text(run(signer, key, version, exe, url) + "\n", encoding="utf8", newline="\n")
    print(f"{version}: {len(data) / 1e6:.2f} MB in {DIST}")
    if publish:
        papers = [ROOT / name for name in ("LICENSE", "NOTICE", "THIRD-PARTY-LICENSES.txt")]
        run("gh", "release", "create", tag, exe, update, *papers, "-R", REPOSITORY, "--target", "main",
            "--title", f"Hummingbird {version}", "--notes", notes[1].strip())
        wait_for(feed, update.read_bytes())
        print("published:", f"https://github.com/{REPOSITORY}/releases/tag/{tag}")


main()
