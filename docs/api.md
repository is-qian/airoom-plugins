# Process API 1 and panel API 2

**English** · [简体中文](api_zh.md) · [Documentation](../README.md#documentation)

## Registration and versions

The build discovers `extensions/<id>/plugin.toml`. The process package is `airoom-plugin-<id>`. Its version comes from `package.version` in `backend/Cargo.toml`. Increment the stable three-part version to ship an upgrade. Packaging generates `catalog.json`.

```toml
id = "meter"
title = "Meter"
description = "Read a measurement"
api = 1
```

Use a unique ID matching `[a-z][a-z0-9-]{0,47}`. Reserved names are project, changes, extensions, constructor, prototype, sdk and hello. Export Panel from `frontend/src/index.tsx`. The packer writes `panelApi: 2` and `api: 1` to the manifest and catalog. The host rejects manifests with a missing or unsupported panel version. Optional `platforms` defaults to Linux x86_64 and Apple Silicon. See the [hardware manifest](../extensions/hardware/plugin.toml) for extra tools, binaries, static files, skills and tool descriptors. Declarations grant no extra host privileges.

## Host capabilities

The packager includes the optional `[host]` table from `plugin.toml` in the signed manifest. Update the workspace service and client before using custom methods. This meter example reserves a device for one workspace.

```toml
[host]
scope = "workspace"
events = ["reading"]
release = "cancel"

[host.methods]
open = ["device"]
status = []
close = []

[host.exclusive]
acquire = "open"
key = "device"
release = "close"
```

- Call `session.request('open', 'meter-a')`. The host maps positional arguments to the declared fields and injects the workspace. The process receives `open` with `{"device":"meter-a","workspace":"…"}`. The host checks method names and argument counts. Validate values in the plugin.
- When `AIROOM_WORKSPACE_EVENTS=1`, use `airoom_plugin_sdk::workspace_event(workspace, "reading", data)` for a declared event. Subscribe with `session.subscribe('reading', handler)`. The host forwards events for bound workspaces. Panels match the plugin, installation generation and workspace. Each line must fit in 8 MiB.
- Optional `host.exclusive` allows one resource per workspace and one owner per resource within a plugin process. Reservations change only after successful calls. On workspace removal, the host sends `cancel` with `{workspace}` to the bound running process. Reservations end when the process exits. Use device or plugin locks for cross-process exclusion.
- Global plugins can set `query = true` for `session.request('query', params)`. Set `localOnly = true` to restrict calls to the local desktop. Set `timeoutSeconds` from 1 to 20 seconds. Official packages can request up to 600 seconds.

### Protected capabilities

Official packages can request `scope = "worktree"` to receive host-selected `cwd` and `room` in named methods. With `project = true`, a panel's `project` request maps to process method `query` with `{root, room, request}`. Use `fileTypes` for native `pick` extensions. Supply a tool descriptor named `<id>_query` for `agentQuery` and a signed helper asset for `mcp`.

Worktree plugins can declare `name`, `description` and object schema `parameters` under `[[host.tools]]`. Name tools `plugin_<id>_<operation>` and avoid the reserved `_query` suffix. In ordinary OpenAI-compatible chat, the host checks agent filesystem access and requests approval before calling `agent-tool` with `{workspace, owner, cwd, name, arguments}`. BMAD excludes these generic tools. Serial retains its existing tool names and permission.

A `project-review` workflow in `bmad.json` also requires `project`, `agentQuery` and the corresponding tool. Scoped agents can use `inspect` and `review`. The hardware adapter separately checks KiCad previews and publishing.

## Process protocol

The host starts the program in its installation directory. Read and write UTF-8 JSON-RPC 2.0 on stdin and stdout. Send one object per line and flush after each message. Reserve stdout for the protocol. The host may discard stderr. Installation and activation launch temporary instances for the handshake. Avoid device access, project writes, and persistent child processes on startup. Release resources and exit promptly on EOF.

| Method | Parameters | Success result | Caller |
| --- | --- | --- | --- |
| `hello` | `null` | Object with exactly matching `api` and `id` values | All plugins, handled by the SDK |
| `query` | JSON object from the panel | Any serializable JSON value | Generic plugins |
| `query`, `agent` | `root` and `request`, plus `room` for user requests | Query or proposal result | Project services with host worktree selection and authorization |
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

Each host serializes calls per plugin. Timeouts are 5 seconds for handshakes, 20 seconds for ordinary calls, and 600 seconds for hardware calls. A response line can contain up to 128 MiB. Global query arguments are limited to 64 KiB. A timeout, process exit, or mismatched response ID ends the instance. The next request may start a new one. The host never replays requests automatically. Implement recovery and idempotency checks for writes.

Use `workspace_event` or `panel_event` for new plugins. Legacy `event` notifications support the serial and terminal [SDK types](../sdk/rust/src/models.rs). A separate process still runs with the host account's OS permissions.

## React panels

```ts
type PanelProps = {
  lang: string
  query: (params: object) => Promise<unknown>
}
```

The host loads the panel as an ES module and shares its React and JSX runtimes. Export a named `Panel` function as in [index.tsx](../templates/basic/frontend/src/index.tsx). The `query` prop calls the current plugin's `query` method. Display rejected promises as errors and clean up timers, resources, and subscriptions on unmount.

Scope styles locally and use complete Tailwind class names. The builder generates `panelStyles` from referenced sources. Avoid global style changes, access to other plugins, and reliance on host internals.

Pixel Office computes seating and private message counts from `activity` and uses `activity.openChat(id)` to start a chat. Desktop Pet derives its mood and alert counts from activity across projects.

Optional `activity.bmadActions` lists groups needing a BMAD decision in the current project. Match by `roomId`, display `roomName` and the localized `label`, and call `open()` to view the task without confirming it. Older hosts may only provide the cross-project count in `tasks`.

### Panel sessions

Use [PanelProps](../sdk/react/workspace.ts). A manifest can provide an icon name and localized title and description under `locales.zh`. Set `sidebar: false` to render controls in the extension card and omit the sidebar tab. Older hosts keep the tab. A resident panel stays mounted with `active=false` while hidden. Return null when inactive. Use `activity` for project activity summaries. The host shares the shortest requested `workIntervalMs` between subscribers, from 5000 to 3600000 ms.

Use `session.request('query', params)` for ordinary backend queries. Device, shell and review methods require separate host authorization. Use `session.setIndicator(true)` for a running session. Disconnect explicitly when finished.

Send `airoom_plugin_sdk::panel_event("updated", data)` from Rust and subscribe with `session.subscribe('plugin:updated', handler)`. Call the returned unsubscribe function on cleanup. Names follow host plugin ID rules. The complete JSON line including its newline must fit in 64 KiB. These notifications reach connected clients for the same plugin and installation generation. Keep private project data out of them. Query current state after reconnect.

Set `roomScoped` to receive message summaries and remount when the room changes. Use `messageDecorations` to provide buttons with a label, detail and target. A `promptContribution` returns a suggested edit and a button label for user confirmation.

### Workspace extensions

Export `workspaceExtension(lang)` to contribute a localized title, description, icon, layout and message actions. Use type-only imports from `@airoom/sdk/workspace` as defined in [workspace.ts](../sdk/react/workspace.ts). Check the optional `host` prop when no project is open. Existing panels can continue using `query`.

- Actions receive the selected message IDs, senders and text in chat order, plus optional selected text. Set `multiLabel` to offer multi-select. Give actions distinct IDs within a plugin.
- Use `host.openDialog` to render plugin UI, `openMessage` to navigate within the project and `copyText` to copy text. Call `refreshPanel(true)` to reveal the panel or omit the argument to just increment the `refresh` prop.
- `host.records` scopes data by project and plugin ID. Each record supports 16 string fields with keys of 1–128 bytes and a combined JSON size of up to 16 MiB. Optional message links clear when the source disappears. Lists search field values and return 50 rows per page, newest update first, with up to 256 characters per field. Page with `offset` and use `read` for full text. Supply `revision` for updates and deletes. Preserve edits and prompt for a refresh on `conflict`.
- Workspace access requires an official package or confirmed local development build. Disable, upgrade and uninstall invalidate subsequent calls from the old instance. Uninstall preserves records. Panels run in the host JavaScript context. Load only trusted code.

## Files and signatures

Use `linux-x86_64` or `macos-aarch64` in the catalog entry, signed manifest and filename. An optional `platforms` array in the source catalog restricts an extension to selected hosts. The default includes both. Each executable must match its target, including all hardware helpers.

Name each archive `airoom-<id>-<version>-<platform>.tar.gz`. Include `<id>/plugin.json`, `<id>/panel.js`, and `<id>/airoom-plugin-<id>`. Set `packageAssets` to an empty array or declare up to 32 additional flat filenames with a maximum length of 128 bytes each. Pin all files in sha256. The names source.json, generation and disabled are reserved. Tool descriptors use toolContributions. Project review defaults and input mappings use bmad.workflow. The installer rejects links, duplicate entries, other paths, and extra files.

| Item | Limit |
| --- | --- |
| Archive | 24 MiB |
| Decompressed stream | 128 MiB |
| Individual file | Less than 64 MiB |
| Manifest | 64 KiB |

The outer JSON contains `payload` and `signature`. Community catalogs and manifests also include `publicKey`, the 32-byte Ed25519 public key in lowercase hex. Sign the exact UTF-8 bytes of the payload string and encode the Ed25519 signature as hex. The decoded payload contains `id`, `api`, `panelApi`, `packageAssets`, `version`, `platform`, `title`, `description`, and `sha256`. The last field maps each filename to its lowercase hex digest. Browser and desktop clients verify the signature and script digest again before loading the panel.

## Optional skills and BMAD checks

[hardware/bmad.json](../extensions/hardware/bmad.json) is the signed hardware example. The packager embeds its contents in the manifest’s optional `bmad` field. The API stays at 1. Hosts with no matching capability keep their ordinary workflows. When re-signing a staged catalog, the source declarations must match the staged manifest.

- Use `schema: 1`. Give each skill a unique `id` matching its Markdown front matter. The packager looks in the signed `skills.json` or embeds the document from the plugin’s `skills` directory. Employee preferences use `plugin:skill` to include and `!plugin:skill` to exclude. Removing both restores automatic matching.
- `bind` lists base skills for automatic matching. `chat` enables chat use. `stages` lists eligible task stages. A skill’s optional `checks` list requires a selected match. A required `tool` must actually be available. These declarations never grant permissions.
- Top-level `stages` maps up to 24 local IDs to optional assignments. Define `title`, `titleZh`, `description` and eligible `flows`. Optional `skills` lists preferred skills in priority order. Enabled stages appear in `BMAD_TEAM_CATALOG.stages.plugins` as `plugin:stage`. Use the full ID in `team[].stage` and skill `stages` lists. Each stage runs once per task plan in row order with read-only access. Set `review: true` to allow a review after Build to request rework with `[BMAD_FIX]`. Unavailable or changed definitions block execution and preserve task progress.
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
