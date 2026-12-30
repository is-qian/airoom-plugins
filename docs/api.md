# API 1

**English** · [简体中文](api_zh.md) · [Documentation](../README.md#documentation)

## Registration and versions

The build discovers `extensions/<id>/plugin.toml`. The process package is `airoom-plugin-<id>`. Its version comes from `package.version` in `backend/Cargo.toml`. Increment the stable three-part version to ship an upgrade. Packaging generates `catalog.json`.

```toml
id = "meter"
title = "Meter"
description = "Read a measurement"
api = 1
```

Use a unique ID matching `[a-z][a-z0-9-]{0,47}`. Reserved names are project, changes, extensions, constructor, prototype, sdk and hello. Export Panel from `frontend/src/index.tsx`. Serial, Terminal and Hardware retain their dedicated interfaces. Optional `platforms` defaults to Linux x86_64 and Apple Silicon. See the [hardware manifest](../extensions/hardware/plugin.toml) for extra tools, binaries, static files, skills and tool descriptors. Declarations grant no extra host privileges.

## Process protocol

The host starts the program in its installation directory. Read and write UTF-8 JSON-RPC 2.0 on stdin and stdout. Send one object per line and flush after each message. Reserve stdout for the protocol. The host may discard stderr. Installation and activation launch temporary instances for the handshake. Avoid device access, project writes, and persistent child processes on startup. Release resources and exit promptly on EOF.

| Method | Parameters | Success result | Caller |
| --- | --- | --- | --- |
| `hello` | `null` | Object with exactly matching `api` and `id` values | All plugins, handled by the SDK |
| `query` | JSON object from the panel | Any serializable JSON value | Generic plugins |
| `query`, `agent` | `root` and `request`, plus `room` for user requests | Query or proposal result | Hardware, with host worktree selection and authorization |
| `status`, `start`, `write`, `resize`, `close` | Applicable subset of `workspace`, `cwd`, `cols`, `rows`, `data` | Status or empty result | Terminal |
| `list`, `open`, `close`, `monitor`, `stop`, `status`, `cancel`, `write`, `logs`, `lines` | See [method dispatch](../extensions/serial/backend/src/main.rs) | Device list, session status, logs, or empty result | Serial |

Example requests, results, and an error response

```jsonl
{"jsonrpc":"2.0","id":1,"method":"hello","params":null}
{"jsonrpc":"2.0","id":1,"result":{"api":1,"id":"meter"}}
{"jsonrpc":"2.0","id":2,"method":"query","params":{"name":"Meter"}}
{"jsonrpc":"2.0","id":2,"result":{"message":"Hello, Meter"}}
{"jsonrpc":"2.0","id":3,"error":{"code":-32000,"message":"Invalid input"}}
```

Each host serializes calls per plugin. Timeouts are 5 seconds for handshakes, 20 seconds for ordinary calls, and 600 seconds for hardware calls. A response line can contain up to 128 MiB. Generic panel request bodies are limited to 64 KiB. A timeout, process exit, or mismatched response ID ends the instance. The next request may start a new one. The host never replays requests automatically. Implement recovery and idempotency checks for writes.

Only serial and terminal support `event` notifications. Use the names and fields in the [SDK types](../sdk/rust/src/models.rs). Other events close the connection. Generic plugins receive no worktree, room, tool grants, or credentials as parameters. A separate process still runs with the host account's OS permissions.

## React panels

```ts
type PanelProps = {
  lang: string
  query: (params: object) => Promise<unknown>
}
```

The host loads the panel as an ES module and shares its React and JSX runtimes. Export a named `Panel` function as in [index.tsx](../templates/basic/frontend/src/index.tsx). The `query` prop calls the current plugin's `query` method. Display rejected promises as errors and clean up timers, resources, and subscriptions on unmount.

Scope styles locally and use complete Tailwind class names. The builder generates `panelStyles` from referenced sources. Avoid global style changes, access to other plugins, and reliance on host internals. The three dedicated adapters exist for compatibility.

The Pixel Office host adapter supplies `team` for the current project, ordered `groups` and `openChat(id)`. Each employee has `id`, `name`, `role`, `mood` and nullable `groupId`. Each group has `id` and `name`. Pending approval takes priority over work across rooms. Pass an empty array for projects without groups. Omitted `groups` indicates a legacy room roster. The panel keeps roster data out of the plugin process.

Pixel Office 1.0.2 reads the optional positive integer `unread` on each employee. It counts unread private messages in this project, excluding group messages and approvals. Omit it when there are none.

Pixel Office 1.0.1 accepts an optional `meetings` array. The first two slots correspond to rooms A and B. A vacant slot is `null`. Each occupied slot supplies a group name (`name`), ordered employee IDs (`memberIds`) and IDs of employees currently working in that group (`speakerIds`). The host tracks meetings per project. Without the field the panel shows only the regular office.

## Files and signatures

Use `linux-x86_64` or `macos-aarch64` in the catalog entry, signed manifest and filename. An optional `platforms` array in the source catalog restricts an extension to selected hosts. The default includes both. Each executable must match its target, including all hardware helpers.

Name each archive `airoom-<id>-<version>-<platform>.tar.gz`. Include only `<id>/plugin.json`, `<id>/panel.js`, and `<id>/airoom-plugin-<id>`. Hardware also allows three helpers, `Backplane-LICENSE`, `skills.json`, and `tool.json`. The installer rejects links, duplicate entries, other paths, and extra files.

| Item | Limit |
| --- | --- |
| Archive | 24 MiB |
| Decompressed stream | 128 MiB |
| Individual file | Less than 64 MiB |
| Manifest | 64 KiB |

The outer JSON contains `payload` and `signature`. Community catalogs and manifests also include `publicKey`, the 32-byte Ed25519 public key in lowercase hex. Sign the exact UTF-8 bytes of the payload string and encode the Ed25519 signature as hex. The decoded payload contains `id`, `api`, `version`, `platform`, `title`, `description`, and `sha256`. The last field maps each filename to its lowercase hex digest. Browser and desktop clients verify the signature and script digest again before loading the panel.

## Optional skills and BMAD checks

[hardware/bmad.json](../extensions/hardware/bmad.json) is the signed hardware example. The packager embeds its contents in the manifest’s optional `bmad` field. The API stays at 1. Hosts with no matching capability keep their ordinary workflows. When re-signing a staged catalog, the source declarations must match the staged manifest.

- Use `schema: 1`. Give each skill a unique `id` matching its Markdown front matter. The packager looks in the signed `skills.json` or embeds the document from the plugin’s `skills` directory. Employee preferences use `plugin:skill` to include and `!plugin:skill` to exclude. Removing both restores automatic matching.
- `bind` lists base skills for automatic matching. `chat` enables chat use. `stages` lists eligible task stages. A skill’s optional `checks` list requires a selected match. A required `tool` must actually be available. These declarations never grant permissions.
- `team` maps stages to ordered base skill IDs. A `tracks` entry supplies an ID, English and Chinese titles and optional stage overrides. Recommendations only use existing group members.
- The top-level `checks` list advertises supported checks. A host adapter must implement the corresponding project scope, permissions and evidence validation. A new plugin cannot register executable task actions through metadata alone.
- `sharedInputs` maps a review input to additional checks that can use it. For example, `power` supplies rail voltages to `I2C` and `MOSFET`. The host verifies the input digest. Only selected checks affect acceptance.
- With `regeneratePlacement: true`, a compatible host can request the same flag at the top level of a user `native` preview. The plugin exports a new `placement.csv` from the edited PCB, excludes DNP parts and checks references, coordinates, rotation and sides. The preview includes `placement.sha256` and `copyRevision`. Only approval saves the copy. Agent calls cannot set this flag. This does not create a fabrication batch.

The hardware adapter locks the project and revision. It sends confirmed inputs in `review.plan`. Return complete `checks` and `rows`, project path, revision, `contextId`, `checkedAt`, per-input revision digests and the requested results. Include `batchRevision` for a saved manufacturing batch. Missing checks or inconsistent counts prevent acceptance. `assembly` and `simulation` are optional. See the [review guide](../extensions/hardware/docs/hardware-audit.md) for other electrical inputs.

The signed hardware package advertises `scopedMcp: 1` only when the helper supports `--bmad`. In this mode the helper relays requests over a private per-turn Unix socket. The host validates every tool call and records the result. Only the user-facing host can approve a preview and publish a new copy.

## Acceptance tests

1. Test valid input, missing fields, wrong types, oversized requests, and application errors. Every error must preserve the request ID.
2. Exercise handshake, shutdown, and restart independently. Check that the handshake leaves no persistent changes.
3. On a trusted development build, install, disable, restart, upgrade, and remove the plugin. Verify that workspace files remain intact.
4. Swap archives, change a file, or corrupt a signature. Installation must fail and the previous version must still open after a failed upgrade.
