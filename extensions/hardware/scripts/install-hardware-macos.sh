#!/usr/bin/env bash
set -euo pipefail
[[ "$(uname -sm)" == "Darwin arm64" ]] || { echo "Run this installer natively on Apple Silicon." >&2; exit 1; }
os_version="$(sw_vers -productVersion)"
case "${1:-}" in
    "") [[ "${os_version%%.*}" -ge 26 ]] || {
        echo "Backplane bp.17.3 requires macOS 26 or later. Use --without-backplane for the other runtimes." >&2
        exit 1
    } ;;
    --without-backplane) ;;
    *) echo "Usage: bash extensions/hardware/scripts/install-hardware-macos.sh [--without-backplane]" >&2; exit 1 ;;
esac
for tool in uv curl shasum tar ditto lipo; do
    command -v "$tool" >/dev/null || { echo "Missing $tool. Install uv and the Apple command line tools." >&2; exit 1; }
done
prefix="$HOME/Library/Application Support/dev.airoom.desktop"
mkdir -p "$prefix"
stage="$(mktemp -d "$prefix/.hw-install-XXXXXX")"
trap 'rm -rf "$stage"' EXIT
fetch() {
    curl --fail --location --silent --show-error --retry 3 --proto '=https' -o "$stage/$1" "$2"
    (cd "$stage" && printf '%s  %s\n' "$3" "$1" | shasum -a 256 --check -)
}
install_dir() {
    [[ ! -e "$prefix/$2" && ! -L "$prefix/$2" ]] || { echo "Destination already exists: $2" >&2; exit 1; }
    mv "$1" "$prefix/$2"
}
verify_bp() {
    local libs="$1/KiCad.app/Contents/SharedSupport"
    lipo "$1/KiCad.app/Contents/MacOS/kicad-cli" -verify_arch arm64
    [[ -s "$1/share/backplane/api.desc" && -s "$1/manifest.json" &&
       -d "$libs/symbols" && -d "$libs/footprints" && -d "$libs/backplane-library" &&
       -s "$libs/3dmodels/Resistor_SMD.3dshapes/R_0805_2012Metric.step" ]] ||
        { echo "Incomplete Backplane libraries" >&2; exit 1; }
    KICAD_CONFIG_HOME="$stage/config" "$1/bin/kicad-cli" version | grep -F '10.99.0'
}
verify_sc() {
    lipo "$1/solidcraft-cli" -verify_arch arm64
    "$1/solidcraft-cli" --help >/dev/null
}
if [[ "${1:-}" != --without-backplane ]]; then
    if [[ ! -e "$prefix/bp-17.3" ]]; then
        fetch bp.tar.gz \
            'https://github.com/BackplaneWorks/Backplane_KiCad/releases/download/backplane-kicad-v10.99.0-bp.17.3/backplane-kicad-darwin-arm64-10.99.0-bp.17.3.tar.gz' \
            2754b32f9f99739af60ed0e66f4a096ea7f379004aa5248059a7c6f8db84fa6d
        mkdir "$stage/bp"
        tar -xzf "$stage/bp.tar.gz" -C "$stage/bp" --strip-components=1
        verify_bp "$stage/bp"
        install_dir "$stage/bp" bp-17.3
    fi
    verify_bp "$prefix/bp-17.3"
else
    echo "Skipping Backplane. Native edits, bundled libraries and SPICE need the full installation."
fi
if [[ ! -e "$prefix/sc-0.67" ]]; then
    fetch sc.zip \
        'https://github.com/tangency-labs/solidcraft/releases/download/v0.67.0/solidcraft-cli-0.67.0-macos-aarch64.zip' \
        ed6f73ca85a12d11bb292e0e7818a840c9d4fd800968be159c15f8ca4cdacdf7
    ditto -x -k "$stage/sc.zip" "$stage/sc"
    solid="$stage/sc/solidcraft-cli-0.67.0-macos-aarch64"
    verify_sc "$solid"
    install_dir "$solid" sc-0.67
fi
verify_sc "$prefix/sc-0.67"
for name in ipc-v1 cad-v1; do
    if [[ ! -e "$prefix/$name" ]]; then
        uv venv --python 3.12 --relocatable "$stage/$name"
        install_dir "$stage/$name" "$name"
    fi
    "$prefix/$name/bin/python" -I -c 'import platform,sys; assert platform.machine()=="arm64" and sys.version_info[:2]==(3,12)'
done
uv pip install --only-binary :all: --python "$prefix/ipc-v1/bin/python" protobuf==7.37.1 pynng==0.9.0
uv pip install --only-binary :all: --python "$prefix/cad-v1/bin/python" cadquery-ocp-novtk==8.0.1.2.0
"$prefix/ipc-v1/bin/python" -I -c 'import pynng, google.protobuf'
"$prefix/cad-v1/bin/python" -I -c 'from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox; assert not BRepPrimAPI_MakeBox(1,1,1).Shape().IsNull()'
command -v pdftotext >/dev/null || echo "For datasheet text extraction install Poppler with brew install poppler."
echo "Hardware runtimes ready. Install or re-enable Hardware Design in Extensions."
