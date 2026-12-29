#!/usr/bin/env bash
# Test and package in a fresh pinned container, as the release workflow does. Needs Podman or Docker.
set -euo pipefail
cd "$(dirname "$0")/.."
. packaging/container.env
# Fetch the hash-pinned inputs here: GitHub's API is not always reachable from inside the container.
python3 packaging/fetch.py
engine=$(command -v podman || command -v docker) || { echo "Install Podman or Docker" >&2; exit 1; }
"$engine" run --rm -v "$PWD:/src" -w /src -e packages="$packages" -e GITHUB_TOKEN \
    -e CARGO_TARGET_DIR=/src/target/container "$image" sh -euc '
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq $packages > /dev/null
    curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs |
        sh -s -- -y --profile minimal --default-toolchain none
    . "$HOME/.cargo/env"
    cargo test --locked --release
    GSETTINGS_BACKEND=memory GTK_A11Y=none GDK_BACKEND=x11 GSK_RENDERER=cairo \
        xvfb-run -a cargo test --locked --release -- --ignored
    ./packaging/build.sh'
