# Releases and upgrades

**English** · [简体中文](release_zh.md) · [Documentation](../README.md#documentation)

## Publisher setup

Enable GitHub Actions and protect the `plugin-release` environment with tag restrictions and reviewers. Configure its `PLUGIN_SIGNING_PEM` Actions secret with the Ed25519 PEM private key corresponding to [release.pub](../release.pub). Keep private keys outside the repository, logs, artifacts, and pull requests. The release workflow verifies signatures against the repository public key and stops if the key is absent or mismatched. Branch and pull request builds run without the signing key.

On hosts with GitHub installation support, you can import your own unsigned generic development archive and explicitly confirm it. To publish independently, configure your own Ed25519 signing key in your plugin repository. Use the commands below in a separate checkout. They write `release.pub`, so preserve existing keys and keep the official checkout unchanged.

```sh
umask 077
export PLUGIN_SIGNING_KEY="$HOME/.config/airoom-dev/extensions.pem"
mkdir -p "$(dirname "$PLUGIN_SIGNING_KEY")"
test -e "$PLUGIN_SIGNING_KEY" || openssl genpkey -algorithm Ed25519 -out "$PLUGIN_SIGNING_KEY"
openssl pkey -in "$PLUGIN_SIGNING_KEY" -pubout -out release.pub
openssl pkey -pubin -in release.pub -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n'
```

Signed builds include the public key as `publicKey` in both the catalog and manifest envelopes. Share the final public key output separately for verification. Publish the catalog and its archives together in a GitHub Release. Users enter the repository URL in Extensions. Keep the repository, plugin ID and signing key stable, increment the plugin version and publish a new tag for each update. The official catalog still uses the host's built-in key. Older hosts require an upgrade.

## GitHub Actions

[plugins.yml](../.github/workflows/plugins.yml) tests and packages affected plugins and shared library consumers on pull requests. SDK, tooling and lockfile changes select the full suite. Main pushes, manual runs and tags always build and merge the complete distribution. Pushing a tag that starts with `v` triggers the release job. The [packager](../tooling/package-plugins.py) requires a stable `vX.Y.Z` tag. That job downloads artifacts from the same run and signs and packages them without running plugin executables. The tag identifies the catalog snapshot. Each plugin has its own version.

1. Bump each changed plugin, including all plugins affected by shared SDK or panel changes. Commit the lockfile and tests.
2. Merge reviewed changes and verify the `main` build. After release approval, create and push a new tag. Preserve previous tags and never reuse a published version.
3. Include `catalog.json` and one archive for each supported plugin and platform combination. Check signatures, digests, and sizes. Public clients need anonymous read access. Provide a trusted, accessible mirror for private repositories.
4. Upgrade from the previous installed version. Test disabled state retention, interrupted downloads, and offline startup. Ship fixes under higher versions.

Native runners build Linux x86_64 and Apple Silicon packages separately. macOS 26 runs the hardware tests and verifies Mach-O signatures. The packaging job collects the unpacked artifacts under `target/builds/<platform>/<id>/`. To verify the merge without release keys, unset `PLUGIN_SIGNING_KEY` and `RELEASE_TAG` and run `python3 tooling/package-plugins.py --from-builds target/builds`. Missing targets, wrong executable formats and changed file digests must fail. The protected release job repeats the merge and signs each manifest and the shared catalog. A publisher signature verifies extension provenance. Apple Developer ID signing and notarization are separate processes.

## Extensions

The host requests `<releases>/latest/download/catalog.json` from the official airoom owner's `airoom-plugins` repository by default. To use an HTTPS mirror, set `AIROOM_PLUGIN_RELEASES` to its releases root in the host process. Changing the source leaves the trusted key unchanged.

The catalog allows up to 512 KiB and 256 entries and uses the [signed envelope](api.md#files-and-signatures). The payload contains `schema=1`, `tag`, and a `plugins` array. Each entry has `id`, `title`, `description`, `version`, `api`, `panelApi`, `platform`, `asset` (filename), `size` (bytes), and `sha256`.

Clients display compatible entries and use the pinned tag to fetch `<releases>/download/<tag>/<asset>`. Network errors preserve verified catalog metadata. Offline installation requires a local archive. The host verifies archive size and digest, manifest signature, and files, then checks the handshake in a staging directory. Upgrades require atomic directory exchange on the installation filesystem. Linux uses `RENAME_EXCHANGE` and Apple Silicon uses `RENAME_SWAP`. Failures leave the previous installation intact.

Disabled plugins stay disabled. Active sessions restart. To roll back, save work, uninstall the plugin, and manually install a trusted archive with panel API 2.
