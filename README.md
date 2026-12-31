# airoom-plugins

**English** · [简体中文](README_zh.md)

This repository contains the seven official [airoom](https://github.com/is-qian/airoom) plugins, their React panels, the Rust SDK and the release workflow. Clone it on its own or under `plugins/` in an airoom checkout. Each repository builds independently.

| Plugin | Backend | Panel | Host requirements |
| --- | --- | --- | --- |
| Serial tools | [serial](extensions/serial/backend/src/main.rs) | [SerialPanel](extensions/serial/frontend/src/index.tsx) | Access to the serial device |
| Terminal | [terminal](extensions/terminal/backend/src/main.rs) | [ProjectTerminal](extensions/terminal/frontend/src/index.tsx) | A shell on the project host |
| Hardware design | [hardware](extensions/hardware/backend/src/main.rs) | [HardwarePanel](extensions/hardware/frontend/src/index.tsx) | Separate KiCad and CAD runtimes for advanced features |
| [Notebook](extensions/notebook/README.md) | [notebook](extensions/notebook/backend/src/main.rs) | [Notebook](extensions/notebook/frontend/src/index.tsx) | An open project for saving and searching notes |
| [Pixel Office](extensions/pixel-office/README.md) | [pixel-office](extensions/pixel-office/backend/src/main.rs) | [Pixel Office](extensions/pixel-office/frontend/src/index.tsx) | Host with project roster and group support |
| [Desktop Pet](extensions/desktop-pet/README.md) | [desktop-pet](extensions/desktop-pet/backend/src/main.rs) | [Desktop Pet](extensions/desktop-pet/frontend/src/index.tsx) | Linux x86_64 with GTK 3, local desktop for the floating window |
| [CLI Switch](extensions/cli-switch/README.md) | [cli-switch](extensions/cli-switch/backend/src/main.rs) | [CLI Switch](extensions/cli-switch/frontend/src/index.tsx) | Local Claude Code, Codex CLI, or agy installation on the project host |
| Hello example | [templates/basic](templates/basic/backend/src/main.rs) | [Hello](templates/basic/frontend/src/index.tsx) | Development only, excluded from releases by default |

## Pixel Office and Desktop Pet

| [Pixel Office](extensions/pixel-office/README.md) · Current project | [Desktop Pet](extensions/desktop-pet/README.md) · Alerts across projects |
| --- | --- |
| <img src="https://raw.githubusercontent.com/is-qian/airoom/main/docs/screenshots/pixel-office-en.png" width="462" alt="Red envelopes mark unread DMs in two group meetings"> | <img src="https://raw.githubusercontent.com/is-qian/airoom/main/docs/screenshots/desktop-pet-en.png" width="462" alt="Ginger types with an approval badge above one ear"> |

These screenshots use a sample team and simulated messages. Select someone with a red envelope and click **Chat** to reply. Turn on **Alerts** in Desktop Pet to see approvals and messages across loaded projects. You can install either plugin independently. Neither calls a model.

## Install a plugin

Update and restart airoom first. For SSH or browser access, update the workspace server too. These plugins use panel API 2. If a plugin is marked **Incompatible**, save your work, uninstall it and install the latest version.

Open **Extensions** in the right sidebar and select **Install**. For offline installation or upgrades, download the signed archive from [Releases](https://github.com/is-qian/airoom-plugins/releases/latest), keep its filename, and select **Install or upgrade from archive…** in **Extensions**.

Plugins run with your account permissions and share React with the host. Install only plugins you trust. On supported hosts, enter a GitHub repository URL to install a signed community plugin and check for updates. You can also confirm an unsigned local archive for your own generic plugin. Serial, Terminal and Hardware require official signatures. Projects under the same host account share the installation.

Save terminal work and hardware drafts before upgrading or disabling a plugin. Upgrades preserve the enabled state. Uninstalling leaves projects, agents, and external runtimes in place. For hardware design, see [runtime setup](extensions/hardware/docs/hardware-audit.md#installation-and-verification) and run `bash extensions/hardware/scripts/install-hardware-linux.sh` on Linux or `bash extensions/hardware/scripts/install-hardware-macos.sh` on Apple Silicon. Backplane KiCad requires macOS 26 or later.

Choose the package for the machine running the workspace. A local Mac uses `macos-aarch64`. A Linux x86_64 host accessed from a Mac uses `linux-x86_64`. Six plugins support both platforms. Desktop Pet requires a Linux x86_64 host. Browser and SSH clients show the pet in the panel only. On macOS select a `cu.*` serial device and set the hardware baud rate in airoom. External clients use the virtual port shown in the panel.

## Documentation

| Guide | What you can do |
| --- | --- |
| [KiCad projects](extensions/hardware/docs/kicad-integration.md) | Start a design, inspect an existing board, or preview an enclosure |
| [Native KiCad editing](extensions/hardware/docs/kicad-native.md) | Plan sheets, compare placement and routing candidates, and export manufacturing files |
| [Components and datasheets](extensions/hardware/docs/component-library.md) | Import EasyEDA parts, check pins, edit a BOM, and annotate drawings |
| [Hardware review](extensions/hardware/docs/hardware-audit.md) | Set up runtimes, check circuits, estimate power and voltage drop, and compare firmware pins |
| [Engineering and mechanical design](extensions/hardware/docs/hardware-engineering.md) | Simulate circuits, model assemblies, and check motion, cables, mass, and clearances |
| [Plugin API](docs/api.md) | Implement a process and panel, handle requests, and validate package contents |
| [Releases and upgrades](docs/release.md) | Configure signing, publish a catalog, and test upgrades |

## Build from source

Use Linux x86_64 or native Apple Silicon, stable Rust, Node.js 22, npm, Python 3.11 or later, and OpenSSL 3. On macOS, install Xcode Command Line Tools and use an arm64 shell. For development signing, put OpenSSL 3 first on PATH. On Debian or Ubuntu, install `build-essential pkg-config libudev-dev libgtk-3-dev`. The standard build uses this repository's Cargo and npm lockfiles and requires neither the airoom desktop stack nor KiCad.

Each plugin lives in `extensions/<id>/`. The single-plugin example uses Desktop Pet on Linux. On Apple Silicon, replace `desktop-pet` with `pixel-office` in the commands below. Run these commands from the plugin repository root. Reinstall dependencies when switching scopes.

```sh
./plugin deps desktop-pet
./plugin test desktop-pet
./plugin build desktop-pet
./plugin pack desktop-pet
```

Packing builds the extension, verifies digests and tests the process handshake. Select the original archive under `target/extensions/desktop-pet/dist/` in Extensions and confirm trust. Publish from the complete distribution.

```sh
./plugin deps --all
python3 tooling/test-catalog.py
./plugin test --all
./plugin pack --all
./plugin check --all
```

- The full build selects native plugins and writes `target/dist/` and `target/plugin-catalog/<id>/`. Set `CARGO_TARGET_DIR` to change the output root.
- `sdk/rust/` and `sdk/react/` hold the host contracts. Serial and Terminal declare `shared/terminal-screen/`. Desktop Pet and Pixel Office declare `shared/roomies-ui/` in their panel manifests.
- Edit the plugin directory and refresh the root lockfiles when dependencies change. [Hardware integration tests](extensions/hardware/docs/hardware-audit.md#installation-and-verification) need runtimes and fixtures.

## Add a plugin

Choose one command. The first adds a plugin to this workspace. The second creates a standalone repository with SDK, template, tooling and release workflow.

```sh
./plugin new meter 'Meter' 'Read a measurement'
./plugin new meter 'Meter' 'Read a measurement' --standalone ../airoom-meter
```

From the generated workspace root, run `./plugin deps meter` and `./plugin pack meter`. Edit `plugin.toml`, `backend/src/main.rs` and `frontend/src/index.tsx` under `extensions/meter/`. Implement query, export Panel and add validation and tests. Before publishing independently, configure your own key as in [Release setup](docs/release.md).

Include the use case, required permissions, external dependencies, test results, and screenshots in your pull request. Official signing requires review. The generic `query` connects a panel to its own process. Agent tools, serial access, device operations, background events, and project edits need separate host authorization interfaces.

[GitHub Actions](.github/workflows/plugins.yml) · [Rust SDK](sdk/rust/src/lib.rs)

## Attribution

The hardware editor and manufacturing checks incorporate Backplane code. Retain the [KiCad editor license](extensions/hardware/tools/airoom-kedit/src/Backplane-LICENSE) and [Gerber license](extensions/hardware/tools/airoom-gerber/src/upstream/LICENSE) when distributing them. The texts are identical and the hardware package includes `Backplane-LICENSE`. External runtimes ship separately under their own licenses.
