#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
unset CARGO_TARGET_DIR RELEASE_TAG PLUGIN_SIGNING_KEY WITH_EXAMPLE
./plugin new meter --standalone "$tmp/test workspace"
cd "$tmp/test workspace"
./plugin new notes
./plugin deps --all
./plugin pack --all
test ! -d node_modules/three
test ! -e target/release/airoom-kedit
cp -R target/dist snapshot
./plugin pack notes
diff -qr snapshot target/dist

expect_rejection() {
    local message="$1"
    shift
    if "$@" >check.log 2>&1; then
        echo "Expected rejection from $*" >&2
        exit 1
    fi
    grep -Fq "$message" check.log || { cat check.log >&2; exit 1; }
}

expect_rejection "full production catalog" env RELEASE_TAG=v1.0.0 ./plugin pack notes
echo changed >> target/plugin-catalog/notes/panel.js
expect_rejection "Metadata or digest differs" python3 tooling/package-plugins.py --from-catalog
echo "import '../../../meter/frontend/src/index';" > extensions/notes/frontend/src/cross.ts
expect_rejection "Disallowed source" ./plugin panels notes
rm extensions/notes/frontend/src/cross.ts
echo 'const _: &str = include_str!("../../../meter/plugin.toml");' >> extensions/notes/backend/src/main.rs
expect_rejection "Disallowed build input" ./plugin build notes
echo 'airoom-plugin-meter = { path = "../../meter/backend" }' >> extensions/notes/backend/Cargo.toml
expect_rejection "Disallowed dependency" ./plugin panels notes
