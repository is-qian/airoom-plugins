# Releases and upgrades

**English** · [简体中文](release_zh.md) · [Documentation](../README.md#documentation)

## Publisher setup

Enable GitHub Actions and protect the `plugin-release` environment with tag restrictions and reviewers. Configure its `PLUGIN_SIGNING_PEM` Actions secret with the Ed25519 PEM private key corresponding to [release.pub](../release.pub). Keep private keys outside the repository, logs, artifacts, and pull requests. The release workflow verifies signatures against the repository public key and stops if the key is absent or mismatched. Branch and pull request builds run without the signing key.

The airoom host stores the same raw 32-byte public key in hex as `publicKey` in `ui/src/pluginTrust.json`. For an independent distribution or local development, use isolated checkouts and a private directory accessible only to your account. Run the following in the development plugin checkout. It writes `release.pub`, so keep it separate from the official checkout and preserve existing keys.

```sh
umask 077
export PLUGIN_SIGNING_KEY="$HOME/.config/airoom-dev/extensions.pem"
mkdir -p "$(dirname "$PLUGIN_SIGNING_KEY")"
test -e "$PLUGIN_SIGNING_KEY" || openssl genpkey -algorithm Ed25519 -out "$PLUGIN_SIGNING_KEY"
openssl pkey -in "$PLUGIN_SIGNING_KEY" -pubout -out release.pub
openssl pkey -pubin -in release.pub -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n'
```

Copy only the final **public key** into `publicKey` in the development host. Rebuild its UI and Rust host when setting up trust or rotating the public key. Run `WITH_EXAMPLE=1 bash scripts/build-plugins-linux.sh`, use the development host's package installer to select the Hello archive, then open Hello and click its button to verify the response. Development packages work only on hosts that trust that key.

## GitHub Actions

[plugins.yml](../.github/workflows/plugins.yml) runs Rust and UI tests, builds the production plugins, checks packages and handshakes, and retains artifacts on pull requests, pushes to `main`, and manual runs. Pushing a tag that starts with `v` triggers the release job. The [packager](../scripts/package-plugins.py) requires a stable `vX.Y.Z` tag. That job downloads artifacts from the same run and signs and packages them without running plugin executables. The tag identifies the catalog snapshot. Each plugin has its own version.

1. Bump each changed plugin, including all plugins affected by shared SDK or panel changes. Commit the lockfile and tests.
2. Merge reviewed changes and verify the `main` build. After release approval, create and push a new tag. Preserve previous tags and never reuse a published version.
3. Include `catalog.json` and one archive per production plugin. Check signatures, digests, and sizes. Public clients need anonymous read access. Provide a trusted, accessible mirror for private repositories.
4. Upgrade from the previous installed version. Test disabled state retention, interrupted downloads, and offline startup. Ship fixes under higher versions.

## Extensions

The host requests `<releases>/latest/download/catalog.json` from the official airoom owner's `airoom-plugins` repository by default. To use an HTTPS mirror, set `AIROOM_PLUGIN_RELEASES` to its releases root in the host process. Changing the source leaves the trusted key unchanged.

The catalog allows up to 512 KiB and 256 entries and uses the [signed envelope](api.md#files-and-signatures). The payload contains `schema=1`, `tag`, and a `plugins` array. Each entry has `id`, `title`, `description`, `version`, `api`, `platform`, `asset` (filename), `size` (bytes), and `sha256`.

Clients display compatible entries and use the pinned tag to fetch `<releases>/download/<tag>/<asset>`. Network errors preserve verified catalog metadata. Offline installation requires a local archive. The host verifies archive size and digest, manifest signature, and files, then checks the handshake in a staging directory. Linux swaps directories atomically on the same filesystem. Failures leave the previous installation intact.

Disabled plugins stay disabled. Active sessions restart. To roll back, save work, uninstall the plugin, and manually install a retained trusted archive.
