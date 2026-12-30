# Using KiCad with airoom

**English** · [简体中文](kicad-integration_zh.md) · [Documentation](../../../README.md#documentation)

[Native editing and migration](kicad-native.md) · [Hardware review](hardware-audit.md) · [Engineering checks](hardware-engineering.md)

## Start a new project

1. Open **Hardware → Native KiCad editing**. Create a project or load the four-layer example. The editor takes a [plan object](../backend/src/hardware/native-example.json). To ask an agent for a design, insert the plan into a chat draft.
2. Agents use the [hardware-design skill (Chinese)](../skills/hardware-design.md) to supply a complete `hardware-edit` request. Open it in the hardware panel from chat, check the target and operations, and run the preview.
3. Review drawings, netlist, BOM, ERC, DRC, and synchronization results. Approval saves a copy in a new directory. Open the mechanical view after saving. Review the production package separately.

## Agent handoff and project revisions

- In agent settings, choose a role, review the skills to add, and save. Existing customizations and permissions remain. For legacy architecture, schematic, or PCB role templates with read-only wording, review the prompt update separately. External CLIs and general file writes retain their own permissions.
- Open native files directly or link a worktree-relative path such as `Board/Board.kicad_pro` in chat. Specify directories for projects with the same name. Discovery skips archives. The panel refreshes when an agent in the room finishes work and keeps unsaved revision inputs. Chat actions can open files, drafts, and individual or batch proposals.
- The lightweight PCBA 3D view reads thickness, outline, footprints, side, rotation, pads, and straight tracks from the board. It uses fabrication outlines or estimates from pads. Heights are illustrative. Complex outlines can fall back to rectangles. The view draws up to 6,000 details and 128 holes without external models or a CLI.
- In the revision view, copy unchanged or preview value edits for up to 32 unique references. Earlier `hardware-revision` requests still load. An unexpected old value, ambiguous shared sheet, or readback mismatch stops the edit. Check MPNs, ratings, and connectivity separately. Previous design drafts remain available for reference.
- Each save creates `hw-v-<time>-<id>`. It keeps the main filename, referenced sheets, matching rules, and adjacent library tables, symbols, and `.pretty` libraries. External dependencies, previous reports, and manufacturing files stay behind. Supported sibling libraries contribute to the revision digest.
- `airoom-version.json` records the parent project, old and new digests, time, and parameter changes. Open an older version and save a new branch. History depends on the actual directories and cannot restore externally deleted or overwritten files. Panel saves establish lineage automatically. A directly authored project can be the starting point.
- Run `cargo test -p airoom-plugin-hardware --lib native_versions` and `./plugin test-ui hardware`. In an isolated project with local libraries, check refresh, chat links, footprints on both sides, value edits, reopening the parent, and unchanged inputs. A source edit before approval must invalidate the request.

## Inspect an existing design

Open **Hardware** in the current room's worktree. Files with the same directory and stem and extensions `.kicad_pro`, `.kicad_sch`, and `.kicad_pcb` form one entry. Subschematics can appear separately. Choose the root sheet or project for full checks. Refresh after saving files.

- Switch between schematic and PCB overviews and search components and pads. A standalone local PCB also supports PCBA 3D.
- With KiCad CLI, export schematic pages or either PCB face to SVG. Each face shows copper, silkscreen, and outline. Zoom and pan for details.
- Generate BOM, netlist, ERC, or DRC reports. Filter and insert rows into a chat draft. Repeated sheets use raw references in the overview. Consult the complete schematic and netlist for instance designators.
- In ordinary chat, agents with file access and built-in tools call `hardware_query`. Run `discover`, then `inspect` for the revision and sheets. Reuse `path` and `revision` with `netlist`, `bom`, `erc`, or `drc`. Filter by `query` and page with `offset`, up to 40 rows. BMAD tool scope stays unchanged.

The service looks for `kicad-cli` in absolute directories on `PATH` and, on Linux x86_64, under `dev.airoom.desktop/kicad/usr/bin/kicad-cli` in the user data directory. On Apple Silicon the service also checks the user and system Applications folders for `KiCad/KiCad.app` and `KiCad.app`, then tries the [installed Backplane CLI](hardware-audit.md#installation-and-verification). The Linux export fixture below used 9.0.8. Overviews remain available without the CLI. Run the CLI only on trusted projects. A temporary copy provides no OS sandbox.

Discovery skips hidden entries, common build directories, and symlinks. It scans up to 30,000 entries and lists 500 designs. Limits include 8 MiB per file or output, 32 MiB for project input, 128 sheets, 24 levels, and two concurrent CLI jobs of 30 seconds each. Sheet paths must be plain relative paths without parent traversal, variables, or symlinks. Missing sheets and cycles disable the CLI.

The digest covers the matching project, rules, PCB, root and child schematics, adjacent local libraries, process profile, and placement table. Only supported local library entries enter the temporary project. For paired schematics, look for `schematic_parity_checked` in DRC results. Zero errors alone cannot establish production readiness.

Set the fixture variable to the directory containing the five design files described [below](#reproduce-the-export-check).

```sh
AIROOM_KICAD_FIXTURE="$PWD/sample" cargo test -p airoom-plugin-hardware --lib hardware::tests::real_kicad_exports -- --ignored
```

## Proposed in-place editing

**Design proposal only.** [Current native operations](kicad-native.md) edit isolated copies. The following boundaries, interfaces, and recovery steps describe a potential future workflow.

For a first end-to-end test, find R1's connections and change 1.5 kΩ to 2.2 kΩ. Select the worktree, project, sheets, layers, and baseline. Query the netlist by sheet instance, component identity, and pin, resolving repeated instances explicitly. Stage the change and compare values, drawings, BOM, networks, and checks. Connectivity should remain unchanged. List PCB synchronization changes separately.

Apply only the approved revision, rerun checks independently from disk, and record evidence and unverified items. Discard rejected copies. Establish read-only inspection first, then prove a real value change before extending in-place editing to placement, wiring, and routing.

## Integration boundaries

Keep chat, models, tasks, permissions, and Git under airoom control. Run hardware services on the project host. Desktop, browser, and SSH should select the same project. Report missing remote tools without falling back to a local namesake.

| Area | Proposed responsibility |
| --- | --- |
| Host `crates/airoom-core/src/runtime.rs` | Resolve room directories and reject expired rooms, removed worktrees, and paths outside the workspace |
| Plugin `extensions/hardware/backend/src/hardware/` | Resolve dependencies, probe tools, run KiCad, cache previews, and support IPC, locking, and recovery |
| Host `tools/mod.rs` and `skills.rs` | Register inspection, check, and proposal tools and explain component and net evidence |
| Host desktop entry, web module, and `ui/src/api.ts` | Call one service with server-provided identity, room, and permissions |
| Host `RightPanel.tsx` and `App.tsx` | Select projects, pages, layers, and issues and insert selections into chat |
| Host `cli_protocols`, `orchestrator`, and `bmad` | Scope tools by provider, carry evidence across stages, and preserve firmware worktree and serial workflows |

### Backend choices

- Probe the [KiCad CLI](https://docs.kicad.org/9.0/en/cli/cli.html) version and commands for SVG, BOM, netlist, ERC, and DRC. Refresh saved-file previews after changes.
- For structured editing, isolate [Backplane KiCad IPC](https://github.com/BackplaneWorks/Backplane/blob/1f4ddfb/docs/kicad-ipc.md) runtime, descriptors, and transport behind an adapter. Reuse project sessions after capability checks. Keep available read-only functions if editing is unavailable. Avoid text substitution. Validate [live co-editing](https://github.com/BackplaneWorks/Backplane/blob/1f4ddfb/docs/kicad-coedit.md) separately.
- The [Hub MCP endpoint](https://github.com/BackplaneWorks/Backplane/blob/1f4ddfb/docs/FIRST-TURN.md) belongs to a Backplane thread and process generation. Launching another Hub would duplicate session, permission, and Git management. A stable standalone service could replace the adapter later.
- Verify built-in tools and external CLI providers separately. Scope MCP access by session. Shell and generic writes keep separate permissions. Enforcing approval requires confining the editing process to the copy and reserving source writes for a trusted service. Disclose any inability to isolate writes.

## Proposed interfaces

These names illustrate the in-place design. Use `hardware_query` for current read operations.

| Proposed call | Contract |
| --- | --- |
| `hardware_discover` | List relative paths, project IDs, missing dependencies, and capabilities. Require selection when ambiguous |
| `hardware_inspect` | Query properties, pins, endpoints, and evidence by project, revision, instance, and reference or net, with pagination |
| `hardware_preview` | Return a caller-bound preview ID for a revision and sheet instance or layer |
| `hardware_check` | Return input and tool versions, execution status, errors, warnings, exclusions, and skipped reasons per check |
| `hardware_propose` | Stage bounded edits against a baseline and return a change ID, files, semantic diff, checks, and previews |
| `hardware_apply` | Accept an approved ID from the user interface and recheck permissions, baseline, and candidate. Agents cannot approve |

Bind each call to workspace, room, and member. Keep the same worktree through review. Key caches by worktree, project, dependency digests, tool version, and parameters. Discard stale responses after room changes.

### Execution and recovery

1. Resolve recursive references and track file dependencies and sheet instances separately. Reject out-of-bounds paths, cycles, and unresolved dependencies. Mark partial results incomplete.
2. Use fixed CLI arguments, bounded resources, cancellation, and private output directories. Display SVG as isolated images. Strip local paths from logs and netlists before sharing with models.
3. Separate execution status, ERC and DRC findings, and engineering judgments. Preserve warnings and exclusions. Mark missing checks, timeouts, damaged reports, or changed input incomplete or stale.
4. Serialize writes by real project path. Pause on unsaved external edits or uncertain write safety. Invalidate approval if inputs or proposals change. Keep snapshots and per-file recovery records. Revert only unchanged writes from this attempt and preserve both versions on external conflict.
5. Enable inspection and editing independently. Preserve inspection if editing is disabled and keep ordinary projects independent of KiCad.

## Reproduce the export check

Copy the [Backplane fixtures](https://github.com/BackplaneWorks/Backplane/tree/1f4ddfb/test/files/fixtures/plot) into `sample` in an empty test directory. These commands target Linux and KiCad CLI 9.0.8.

```sh
mkdir -p report incomplete
sha256sum sample/*.kicad_sch sample/*.kicad_pcb > report/before
kicad-cli sch export svg -o report/schematic sample/ecc83-pp.kicad_sch
kicad-cli pcb export svg --layers F.Cu,F.Silkscreen,Edge.Cuts --mode-single -o report/board.svg sample/ecc83-pp.kicad_pcb
kicad-cli sch export bom -o report/bom.csv sample/ecc83-pp.kicad_sch
kicad-cli sch export netlist --format kicadxml -o report/netlist.xml sample/ecc83-pp.kicad_sch
kicad-cli sch erc --format json -o report/erc.json sample/ecc83-pp.kicad_sch
kicad-cli pcb drc --format json -o report/drc.json sample/ecc83-pp.kicad_pcb
kicad-cli sch export svg -o report/full sample/complex_hierarchy.kicad_sch
cp sample/complex_hierarchy.kicad_sch incomplete/
kicad-cli sch export svg -o report/missing incomplete/complex_hierarchy.kicad_sch
sha256sum -c report/before
```

The reference run produced schematic and PCB SVGs, 11 BOM data rows, 15 netlist components, and 13 nets. R1.1 shared a net with U1.1 and U1.7. R1.2 shared another with C2.2 and U1.8. Source digests stayed unchanged.

Both checks exited with 0. Missing libraries caused 43 ERC and 15 DRC warnings, plus two silkscreen clearance warnings. Counts depend on library configuration. DRC with `--exit-code-violations` returned 5 and still produced a readable report.

The hierarchy references `ampli_ht.kicad_sch` twice. Without that file the export still returned 0 with three pages. Both child SVGs shrank from about 1.4 MiB to 64 KiB. Verify dependencies explicitly even when page count and exit status look correct.

## Integration acceptance checklist

These targets include proposed recovery and cross-client behavior.

| Test | Expected result |
| --- | --- |
| Repeated sheets, missing children, cycles, outside links | Preserve instances, explain omissions, stop cycles, reject escape |
| Warnings, unconnected items, missing fields, unknown or damaged reports | Classify findings and withhold success for unreadable required checks |
| Same project name with different values in two worktrees, then switch rooms | Drawings, answers, and reports follow the worktree. Late responses cannot overwrite the new room |
| Missing CLI, timeout, cancel and retry, change a child mid-check | Show cause, reclaim resources, invalidate stale data, preserve originals |
| Reject and approve separate R1 edits, then review independently | Rejection leaves source intact. Approved result has the new value, unchanged nets, and no unintended edits |
| Concurrent proposals, manual edits, interrupted writes | Reject stale proposals and preserve external edits with traceable recovery |
| Built-in tools, external CLI, SSH, ordinary project without KiCad | Check permissions and execution host separately. Preserve chat, Git, BMAD, and serial behavior |

## Create an enclosure revision from a PCB

Select a project in the current worktree and open the enclosure view under **Hardware**. A temporary local file supports board preview only. The first visit suggests dimensions from the PCB. Later visits prefer the newest enclosure for that baseline. Open agent proposals from chat for separate review.

### Agent and panel workflow

- Call `hardware_query` with `action=mechanical` and the discovered `path`. Omit `plan` initially for suggested parameters. Results include `revision`, `board`, `plan`, `issues`, and CAD availability. Page with `offset` in groups of up to 40 parts. Recheck with the original digest and complete new parameters.
- Without tool access, insert parameters, the first 40 parts, and holes into a chat draft. The [mechanical design skill (Chinese)](../skills/mechanical-design.md) specifies a `hardware-enclosure` block with `path`, `revision`, and `plan`. For new circuits, approve `hardware-edit` first.
- Refresh the preview after edits. Conflicts block saving. Only the user panel calls `save_enclosure` with path, revision, checked plan, and displayed `cad` status. The service re-extracts geometry and checks the digest before and after export. It creates `hw-case-<date>-<time>-<id>` in the worktree root. Existing destinations, changed boards, and failed exports stop the save and clean up staging.
- `enclosure.json` records the relative board path, baseline, parameters, and digests. Older records warn and recheck against the current PCB. [Linked ports and posts](hardware-engineering.md#ports-cutouts-and-posts) follow references. Verify unlinked holes manually after edits because they sort by Y then X. Later tasks can reference the directory, baseline, and manifest independently of chat. Shell and file permissions remain separate.

### Geometry and runtimes

Use a rectangular board or a single orthogonal polygon with explicit thickness and 5–500 mm edges, expressed as `gr_rect`, closed `gr_line`, or `gr_poly`. Mounting candidates are round 1.5–10 mm non-plated holes. Measurements use mm from the board's upper left, X right, Y down, Z up from the underside. CAD and 3D invert Y. The base and lid share assembly coordinates. Place them separately on the slicer's print bed.

Rust checks dimensions, component envelopes, and rear pad conflicts with posts and produces OpenSCAD. The preview uses the same geometry. Check suggested D and J openings and estimated heights against datasheets. Lid posts can share PCB holes. Blind pilot holes omit threads. Optional checks cover vertical access, PCBA STEP solids, and straight rectangular probe paths. Review missing models, fasteners, motion, cables, cooling, and print tolerances separately.

For STEP and STL, install the optional Open CASCADE Python environment on the execution host.

```sh
cad_env="${XDG_DATA_HOME:-$HOME/.local/share}/dev.airoom.desktop/cad-v1"
uv venv --python 3.12 "$cad_env"
uv pip install --python "$cad_env/bin/python" cadquery-ocp-novtk==8.0.1.2.0
```

Without this runtime, OpenSCAD, geometry, check reports, and the manifest remain available. An embedded exporter reads numerical geometry from fixed filenames under a 45-second timeout and checks that each STEP part reads back as a single valid solid. Agent-supplied scripts are never executed.

### Regression checks

1. Run `cargo test -p airoom-plugin-hardware --lib hardware::tests::` and `./plugin test-ui hardware` with Node 22. Cover rotated holes, rear components, openings, older baselines, duplicate posts, read-only tools, version readback, and proposal parsing.
2. On an isolated four-hole rectangle, exclude header holes and switch through open, closed, exploded, base, lid, and translucent views. Make an uncovered part taller than the available clearance. Expect a conflict and blocked save.
3. Correct the height, save a copy, verify input and manifest digests, and reopen the older version. Moving a PCB part while approval is pending must invalidate the proposal.
