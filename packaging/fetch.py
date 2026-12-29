#!/usr/bin/env python3
"""Fetch hash-pinned inputs into the ignored build cache, without installing them."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

here = Path(__file__).resolve().parent
cache = here.parent / "target/appimage/cache"
cache.mkdir(parents=True, exist_ok=True)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fetch(spec):
    sha, url, filename = spec
    dest = cache / filename
    if dest.exists() and digest(dest) == sha:
        return
    with TemporaryDirectory(dir=cache) as tmp:
        part = Path(tmp) / filename
        # Retry refused or stalled connections instead of failing or waiting without limit.
        # Shared CI addresses exhaust GitHub's anonymous API limit. curl drops the token on redirect.
        token = os.environ.get("GITHUB_TOKEN") if url.startswith("https://api.github.com/") else None
        subprocess.run(["curl", "--fail", "--silent", "--show-error", "--location", "-H", "@-",
                        "-H", "Accept: application/octet-stream", "--retry", "3", "--retry-all-errors", "--retry-max-time", "180", "--connect-timeout", "20",
                        "--speed-limit", "1024", "--speed-time", "30", "--proto", "=https", "-o", part, url],
                       input=f"Authorization: Bearer {token}\n" if token else "", text=True, check=True)
        if digest(part) != sha:
            raise RuntimeError(f"Wrong SHA-256 for {filename}")
        part.replace(dest)


inputs = [("617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46",
           "https://api.github.com/repos/AppImage/type2-runtime/releases/assets/657374641",
           "runtime-x86_64")]
inputs.append(("b54229c2cf64efeee5cce12ec3e48c910a36e509bdf644825328e71be3a254ad",
               "https://deb.debian.org/debian/pool/main/z/zsync/zsync_0.6.2-5_amd64.deb",
               "zsync.deb"))
for line in (here / "debian.lock").read_text().splitlines():
    sha, path = line.split()
    inputs.append((sha, "https://deb.debian.org/debian/" + path, Path(path).name))
with ThreadPoolExecutor(max_workers=6) as pool:
    list(pool.map(fetch, inputs))
print(f"Verified {len(inputs)} packaging inputs")
