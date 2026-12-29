# Hardware design

KiCad editing, simulation, enclosures and fabrication checks.

[Manifest](plugin.toml) · [Process](backend/src/main.rs) · [Panel](frontend/src/index.tsx)

From the repository root, run `./plugin test hardware` and `./plugin pack hardware`.

[Runtime setup](docs/hardware-audit.md#installation-and-verification) · [硬件使用与验证](docs/hardware-audit_zh.md#安装与验证)

The backend produces the plugin and the [MCP executable](backend/src/bin/airoom-hardware-mcp.rs).
The [editor](tools/airoom-kedit) and [Gerber checker](tools/airoom-gerber) are separate Cargo packages.
The manifest lists shipped helpers, the license, skills and the tool descriptor.
