#!/usr/bin/env bash
# Run a command in the pinned Debian 12 build container, creating it on first use.
set -euo pipefail
cd "$(dirname "$0")/.."
. packaging/container.env
digest=${image##*:}
name=kse-linux-build-${digest:0:8}
# A separate home keeps the host's Rust installation and shell setup out of the build.
box_home=${XDG_DATA_HOME:-$HOME/.local/share}/kse-linux/$name

if ! distrobox list --no-color | awk -F'|' 'NR > 1 { gsub(/ /, "", $2); print $2 }' | grep -Fxq "$name"; then
    mkdir -p "$box_home"
    distrobox create --yes --no-entry --name "$name" --image "$image" --home "$box_home" \
        --additional-packages "$packages"
fi
[[ $# -gt 0 ]] || set -- bash
# The compiler version comes from rust-toolchain.toml. Host builds use target/ directly.
exec distrobox enter --clean-path --name "$name" -- env CARGO_TARGET_DIR="$PWD/target/distrobox" sh -c '
    set -eu
    if [ ! -x "$HOME/.cargo/bin/rustup" ]; then
        curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs |
            sh -s -- -y --profile minimal --default-toolchain none >&2
    fi
    . "$HOME/.cargo/env"
    exec "$@"' sh "$@"
