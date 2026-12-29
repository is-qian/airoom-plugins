# airoom-plugins

**English** · [简体中文](README_zh.md)

Install serial tools, a project terminal, or a hardware design workspace in [airoom](https://github.com/is-qian/airoom). This repository contains the plugin processes, React panels, Rust SDK, and release workflow. Clone it on its own or under `plugins/` in an airoom checkout. Each repository builds independently.

| Plugin | Backend | Panel | Host requirements |
| --- | --- | --- | --- |
| Serial tools | [serial](serial/src/main.rs) | [SerialPanel](ui/src/components/SerialPanel.tsx) | Access to the serial device |
| Terminal | [terminal](terminal/src/main.rs) | [ProjectTerminal](ui/src/components/ProjectTerminal.tsx) | A shell on the project host |
| Hardware design | [hardware](hardware/src/main.rs) | [HardwarePanel](ui/src/components/HardwarePanel.tsx) | Separate KiCad and CAD runtimes for advanced features |
| Pixel Office | [pixel-office](pixel-office/src/main.rs) | [Pixel Office](ui/src/pixel-office.tsx) | Host with room activity support |
| Desktop Pet | [desktop-pet](desktop-pet/src/main.rs) | [Desktop Pet](ui/src/desktop-pet.tsx) | GTK 3 runtime, local Linux desktop for the floating window |
| Hello example | [examples/hello](examples/hello/src/main.rs) | [Hello](ui/src/Hello.tsx) | Development only, excluded from releases by default |

## Install a plugin

On a Linux x86_64 server with a recent airoom host, open **Extensions** in the right sidebar and select **Install**. For offline installation or upgrades, download the signed archive from [Releases](https://github.com/is-qian/airoom-plugins/releases/latest), keep its filename, and select **Install or upgrade from archive…** in **Extensions**.

Plugins run with your account permissions and share React with the host. Install only plugins you trust. On supported hosts, enter a GitHub repository URL to install a signed community plugin and check for updates. You can also confirm an unsigned local archive for your own generic plugin. Serial, Terminal and Hardware require official signatures. Projects under the same host account share the installation.

Save terminal work and hardware drafts before upgrading or disabling a plugin. Upgrades preserve the enabled state. Uninstalling leaves projects, agents, and external runtimes in place. For hardware design, see [runtime setup](docs/hardware-audit.md#installation-and-verification) before running `bash scripts/install-hardware-linux.sh`.

## Documentation

| Guide | What you can do |
| --- | --- |
| [KiCad projects](docs/kicad-integration.md) | Start a design, inspect an existing board, or preview an enclosure |
| [Native KiCad editing](docs/kicad-native.md) | Plan sheets, compare placement and routing candidates, and export manufacturing files |
| [Components and datasheets](docs/component-library.md) | Import EasyEDA parts, check pins, edit a BOM, and annotate drawings |
| [Hardware review](docs/hardware-audit.md) | Set up runtimes, check circuits, estimate power and voltage drop, and compare firmware pins |
| [Engineering and mechanical design](docs/hardware-engineering.md) | Simulate circuits, model assemblies, and check motion, cables, mass, and clearances |
| [Plugin API](docs/api.md) | Implement a process and panel, handle requests, and validate package contents |
| [Releases and upgrades](docs/release.md) | Configure signing, publish a catalog, and test upgrades |

## Build from source

Use Linux x86_64, stable Rust, Node.js 22, npm, Python 3.11 or later, and OpenSSL 3. On Debian or Ubuntu, install `build-essential pkg-config libudev-dev libgtk-3-dev`. The standard build uses this repository's Cargo and npm lockfiles and requires neither the airoom desktop stack nor KiCad.

```sh
npm --prefix ui ci
npm --prefix ui test
cargo test --locked --workspace
bash scripts/build-plugins-linux.sh
python3 scripts/check-packages.py
```

- `target/dist/` contains a catalog and one archive per plugin. Unsigned builds are for development checks only.
- `target/plugin-catalog/<id>/` holds the unpacked files. The package checker verifies file digests and sends a JSON-RPC `hello` to each executable.
- To build one backend, run `cargo build --locked -p airoom-plugin-serial`. Build the panels with `npm --prefix ui run build`.
- Hardware integration tests need [additional runtimes and fixtures](docs/hardware-audit.md#installation-and-verification).

## Add a plugin

Start with a clean working tree. The scaffolder creates a backend and React panel, registers the Cargo workspace member and catalog entry, and updates the lockfile.

```sh
python3 scripts/new-plugin.py meter 'Meter' 'Read a measurement'
cargo run --quiet -p airoom-plugin-meter <<'JSON'
{"jsonrpc":"2.0","id":1,"method":"hello","params":null}
{"jsonrpc":"2.0","id":2,"method":"query","params":{"name":"Meter"}}
JSON
bash scripts/build-plugins-linux.sh
python3 scripts/check-packages.py
```

Expect `{"api":1,"id":"meter"}` in the first result and `{"message":"Hello, Meter"}` in the second. Edit `meter/src/main.rs`, `ui/src/meter.tsx`, `meter/Cargo.toml`, and [catalog.json](catalog.json). Add input validation and tests. Export `Panel` and implement `query` without changing the host's plugin list.

Include the use case, required permissions, external dependencies, test results, and screenshots in your pull request. Official signing requires review. The generic `query` connects a panel to its own process. Agent tools, serial access, device operations, background events, and project edits need separate host authorization interfaces.

[GitHub Actions](.github/workflows/plugins.yml) · [Rust SDK](sdk/src/lib.rs)

## Attribution

The hardware editor and manufacturing checks incorporate Backplane code. Retain the [KiCad editor license](crates/airoom-kedit/src/Backplane-LICENSE) and [Gerber license](crates/airoom-gerber/src/upstream/LICENSE) when distributing them. The texts are identical and the hardware package includes `Backplane-LICENSE`. External runtimes ship separately under their own licenses.
