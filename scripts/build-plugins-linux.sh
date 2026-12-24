#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$PWD=. --remap-path-prefix=$HOME=~"
npm --prefix ui run build
packages=(-p airoom-kedit -p airoom-gerber)
names="$(python3 scripts/catalog.py)"
while read -r package; do packages+=(-p "$package"); done <<< "$names"
if [[ "${WITH_EXAMPLE:-}" == 1 ]]; then packages+=(-p airoom-plugin-hello); fi
cargo build --locked --release --bins "${packages[@]}"
python3 scripts/package-plugins.py
