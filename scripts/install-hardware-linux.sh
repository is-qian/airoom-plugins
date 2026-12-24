#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -sm)" == 'Linux x86_64' ]] || { echo 'Requires Linux x86_64' >&2; exit 1; }
prefix="${XDG_DATA_HOME:-$HOME/.local/share}/dev.airoom.desktop"
mkdir -p "$prefix"
stage="$(mktemp -d "$prefix/.hw-install-XXXXXX")"
trap 'rm -rf "$stage"' EXIT
install_runtime() {
    local name="$1" url="$2" digest="$3"
    if [[ -e "$prefix/$name" ]]; then return; fi
    curl -fLsS --retry 2 -o "$stage/$name.tar.gz" "$url"
    printf '%s  %s\n' "$digest" "$stage/$name.tar.gz" | sha256sum --check -
    mkdir "$stage/$name"
    tar --no-same-owner -xzf "$stage/$name.tar.gz" -C "$stage/$name" --strip-components=1
    mv -T "$stage/$name" "$prefix/$name"
}
install_runtime bp-17.3 \
    'https://github.com/BackplaneWorks/Backplane_KiCad/releases/download/backplane-kicad-v10.99.0-bp.17.3/backplane-kicad-linux-x86_64-10.99.0-bp.17.3.tar.gz' \
    fedefdc866a843acd2247dcdd97b3a672cd6e8e1700bb20ccb75ec084d151623
install_runtime sc-0.67 \
    'https://github.com/tangency-labs/solidcraft/releases/download/v0.67.0/solidcraft-cli-0.67.0-linux-x86_64.tar.gz' \
    076366be33fae472c6a4ab91b7b465c89a1896c7c0a6c92b2fffb9cc0ad1d022
for name in ipc-v1 cad-v1; do
    if [[ ! -e "$prefix/$name" ]]; then uv venv --python 3.12 "$prefix/$name"; fi
done
uv pip install --python "$prefix/ipc-v1/bin/python" protobuf==7.37.1 pynng==0.9.0
uv pip install --python "$prefix/cad-v1/bin/python" cadquery-ocp-novtk==8.0.1.1.0
echo "Runtimes ready. Install Hardware Design from Extensions in airoom."
