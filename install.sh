#!/bin/sh
set -eu

if ! command -v cargo >/dev/null 2>&1; then
    echo "ttime requires Cargo and Rust. Install the Rust toolchain and rerun this script." >&2
    exit 1
fi

repo_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
install_root=${CARGO_INSTALL_ROOT:-${CARGO_HOME:-"$HOME/.cargo"}}

cargo install --locked --path "$repo_dir" --root "$install_root"
binary="$install_root/bin/ttime"
"$binary" --version
printf 'Installed at %s\n' "$binary"

if [ "$(command -v ttime || true)" != "$binary" ]; then
    printf 'To run ttime by name, put %s first on your PATH.\n' "$install_root/bin"
fi
