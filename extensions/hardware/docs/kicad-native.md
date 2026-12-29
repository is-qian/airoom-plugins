# Native KiCad editing

**English** · [简体中文](kicad-native_zh.md) · [Documentation](../../../README.md#documentation)

[Install the hardware extension](../../../README.md#install-a-plugin) and open the native KiCad editor in **Hardware**. Loading the four-layer example populates a plan. Run it to see a preview. For an existing project, dry-run PCB synchronization first to inspect added or replaced footprints. Dry runs and read-only queries create no approvable revision. Compare before and after drawings, sheets, both PCB faces, ERC, DRC, BOM, parts, and nets. A development draft may retain findings. [Production export](#production-package) applies separate checks.

[Placement](#placement-and-routing) · [Compare routes](#compare-routing-candidates-and-reroute-locally) · [Differential pairs](#routing-failures-and-differential-pairs) · [Return vias](#add-return-vias) · [Migration](#migrate-older-projects) · [Tool protocol](#tool-protocol) · [Verification](#verification)

## Six-layer block example

Load the six-layer example and run schematic preflight. Return to the editor, execute the plan, and review the expected netlist, routing constraints, drawings, copper, and checks before approval. Two resistors illustrate functional blocks, net classes, custom rules, corridors, vias, tracks, and two-sided pours. MPNs are placeholders and routing uses the front only. The example cannot establish high-speed performance.

For the [complete plan](../backend/src/hardware/native-planning.json), call `hardware_query` with `action=native_example` and `index: 1`. The examples below go inside `plan` of a `native` request unless specified otherwise. Query individual parameters with `{"describe":"place_board"}`.

### Schematic planning and audit

- Query `{"pins":{"symbols":"Device:R","rot":90}}` for standard pin numbers, orientations, and positions. Blocks use installed runtime symbols and independent integer grids with 1.27 mm pitch and Y down. Direct edits and PCB coordinates use mm.
- `plan_check` accepts an inline drawing plan and optional `expect`. Use 1–64 uniquely titled blocks. Review symbols, text, wires, and connections. Preflight creates no proposal. After correcting blockers, apply `create` and `plan_apply` to a new root sheet and optionally add `board`. Keep block application separate from `schematic`. Use incremental `schematic` operations for existing projects and hierarchical designs.
- Audit an existing drawing with `{"audit":true}`. Geometry checks run per staged sheet. Complex or unreadable pages appear in `skipped`. Review up to 40 findings. Check estimated symbol and text bounds against ERC, the real netlist, and the drawing.

### Placement and routing

Save anchors on an unrouted board without pours. In whole-board placement, enter fixed references, moving pads, same-net anchor pads, and desired distances. This dry run fixes R1 and attracts R2.1 to R1.1.

```json
{
  "board": [
    {"place_board":{"fixed":["R1"],"near":[["R2.1","R1.1",4,3]]},"dry_run":true}
  ],
  "constraints": {"fixed":["R1"]}
}
```

- Run placement alone. Inspect every proposed move, distance, and conflict. Distance is an objective. Dry-run ERC and DRC describe the saved board. Convert the preview to an edit plan and rerun to inspect actual movement and checks before approval. Use local edits for boards with tracks, vias, or zones.
- `place_board` supports functional groups, decoupling, and keepouts. Verify footprint identity, side, position, and rotation against the saved PCB. Fixed and locked parts cannot move. Replacement checks numbered pad sets. Verify functions and dimensions separately.
- A stackup write can occur once as the first `board` operation. The runtime lacks a complete stackup write interface, so the service edits the staged file before KiCad opens it and reads it back after saving. The impedance-control flag alone performs no calculation.
- Local tuning accepts horizontal or vertical straight segments, signed `extra`, and `bends` from 1 to 8 alternating 45° groups. Verify actual length and DRC. Space, locks, and same-layer zones can restrict edits.

### Decoupling, clock, and power placement

Declare fixed references, identify priority associations, and preview. For the current revision agents can send this `native` plan.

```json
{"priorityPlacement":{"fixed":["C2"]}}
```

- `placementGuide.links` reports moving pad, anchor, shared net, opposite-side flag, and pad-center distance. Match same-side first, then nearest, using each candidate and anchor pad once. Up to 96 links use actual saved positions.
- U supply and VIN, VOUT, or SW functions can pair with two-terminal capacitors to ground. Supply pins can also pair with L parts. OSC functions or HSE/LSE nets can pair with Y or X parts. Confirm values, loops, and datasheets. Check the other crystal terminal, load capacitors, and sensitive routing separately.
- DNP, PCB-only, locked, user-fixed, and unselected parts stay fixed. Routed boards and boards with vias or zones receive suggestions only. For bare boards load `placementGuide.plan` to preview Backplane `decaps`, `power`, and `near`. Adjust the suggested clock and power distances of 3 and 2 mm. Convert to an edit plan only after review. Strict geometry failure blocks saving. Inspect intentional connector overhang too.

### Local placement on routed boards

Load `native_example` index 7, preview, and save a copy. Open local placement and rerouting on that revision. Enter R2, `/DATA1,/DATA2`, radius 4, step 0.5, and clearance 0.25. Load the plan, restore applicable netlist expectations and constraints, and preview.

```json
{
  "optimizeLocal": {"ref":"R2","nets":["/DATA1","/DATA2"],"radius":4,"step":0.5,"clearance":0.25},
  "constraints":{"fixed":["R1"]}
}
```

- Supply a complete schematic and PCB with current revision. List all 1–8 independent two-pad nets of a unique reference. Use SMD endpoints on the same outer layer with uniform width. Avoid locked or grouped movable items and routes, signal zones, selected vias, and boards with routed arcs. Exclude tuned traces and coupled pairs.
- All dimensions use mm. Search a square grid within the radius, up to 16 steps and 10 mm, minimum step 0.05 mm. `clearance` (0.01–5 mm) screens moving pads against fixed pads, other-net straight traces, and vias. Noncircular pads use bounding circles. The search selects one position by estimated straight and 45° length, preserving orientation. The native router reroutes selected nets once under board rules without adding vias. Adjust placement or search scope if needed.
- Source and readback boards require no DRC entries, completed parity, and no skipped libraries. Check other footprints, pad geometry, unselected tracks, and vias. Inspect `local.members`, `savedMm`, `from`, and `to`. Individual nets can grow unless bounded by `maxLength`. Total length must decrease, routing must succeed, and constraints must hold. Both example nets shrink from 29 to 25 mm. Add R2 to `fixed` to test rejection.

### Batch optimization

Add 2–16 distinct references in priority order. New rows inherit editable search settings. Use one object for one part or an array for several. The following board needs R2, R4, and four independent nets.

```json
{
  "optimizeLocal": [
    {"ref":"R2","nets":["/DATA1","/DATA2"],"radius":4,"step":0.5,"clearance":0.25},
    {"ref":"R4","nets":["/FIX0","/FIX1"],"radius":3,"step":0.5,"clearance":0.25}
  ],
  "constraints":{"fixed":["R1","R3"]}
}
```

- A batch allows up to 32 nets, each with one moving and one fixed pad. Handle shared nets, buses, coupled pairs, and previously tuned traces separately.
- Reserve target pads in input order. Between movable parts use the larger clearance. The search avoids other original positions and routes, so ordering matters. Grid points times pads times obstacles estimates cost. Limits are eight million per part and 32 million per batch. Reduce radius or split batches if necessary.
- One staged operation removes old selected traces, moves all selected parts, and reroutes each group. Review positions, nets, and lengths in `local.parts` and aggregate `local.savedMm`. Each part's selected total must shrink. A failed group, changed unrelated route, constraint violation, or failed whole-board check blocks the entire batch.

### Approval conditions

`expect` and `constraints` apply to a single plan. Include every rule that should carry forward in a new revision.

| Field | Check |
| --- | --- |
| `expect` | List every multi-endpoint net and its complete REF.PIN set. The initial slash is optional. Extra nets, missing pins, and wrong connections are differences |
| `minWidth`, `maxVias` | Minimum trace width and maximum via count by complete PCB net name |
| `maxLength`, `matchLength` | Total straight length and absolute pair difference in mm. Include all branches and exclude vias, pads, and pours. Arcs or missing measurable segments prevent a pass |
| `fixed` | Require unique baseline references with unchanged position, orientation, and mounting side |

Blocking preflight results, mismatched readback nets, or failed routing constraints prevent proposal registration. Review ordinary geometry notices, ERC, and DRC separately.

## Compare routing candidates and reroute locally

On the saved local example, load a local plan and add a search with a length cost per via.

```json
{
  "optimizeLocal":{"ref":"R2","nets":["/DATA1","/DATA2"],"radius":4,"step":0.5,"clearance":0.25},
  "constraints":{"fixed":["R1"]},
  "search":{"viaCostMm":2}
}
```

1. Each trial starts from the same revision in an isolated copy. Local trials use the full, half, and three-quarter radius rounded down to the step. `routePair.detour` tries smaller offsets within the original bound and a single-layer alternative when possible. A single atomic `board` `route` operation can try original order, reverse order, and no vias. Failed nets get priority on retry. Rerouting existing tracks requires explicit `ripup:true`.
2. Up to five trials share 120 seconds. Earlier feasible results survive timeout. Keep the original constraints and expected netlist. ERC, DRC, parity, skipped libraries, changed nets or BOM, and constraint failures exclude a candidate. Boards with track arcs receive no score.
3. Minimize whole-board straight length plus via count times `viaCostMm` (0–1000 mm). Earlier trials win ties. This score excludes impedance, loss, and timing. Compare radii 4, 2, and 3 mm. Set `constraints.maxLength` for `/DATA1` to 20 mm to reject all candidates.
4. Inspect `search.trials`, `winner`, and `selected`. Rerun the winner and compare per-layer lengths, via count, and score. The user reviews and saves the final preview. Agents can preview and carry failed nets and blockers forward while preserving constraints. No feasible candidate means no approval.

## Routing failures and differential pairs

Router failures, skipped nets, or exhausted budgets return `status: blocked` in both the editor and `hardware_query`. Partial copper in a temporary non-atomic run stays out of the project. Inspect `routing.count` and the first 12 `routing.failures` for result index, net, bounds, obstacles, position, and estimated clearance deficit. Timeouts may lack a specific obstacle. Try constrained nets in smaller batches, checking fanout, keepouts, and existing traces without reducing required spacing.

Load the [four-layer pair fixture](../backend/src/hardware/native-pair.json) with `{"action":"native_example","index":3}`. Two resistors expose USB-named test nets for geometry and constraints only. The fixture has no working USB interface or impedance design.

Save placement first. Enter full net names, width, edge gap, length mismatch, and layer in the pair form or supply this test plan.

```json
{
  "routePair": {"nets":["/USB_DP","/USB_DM"],"width":0.2,"gap":0.25,"layer":"F.Cu"},
  "constraints": {
    "matchGroups": [{
      "nets":["/USB_DP","/USB_DM"],
      "maxDeltaMm":0.05,
      "timing":{"psPerMm":{"F.Cu":6},"maxSkewPs":1}
    }]
  }
}
```

Route one pair after schematic and PCB operations using actual staged pad positions. Each net needs two unrouted pads without vias or signal zones. Match endpoints by minimum total distance with consistent polarity and center spacing at least width plus gap. Without `guide`, parallel rows allow straight or offset 45° fanout and perpendicular rows allow chamfered turns. Aligned rows support the searches below. Supply an explicit path for complex transitions.

### Paired transitions and tuning

Load `native_example` index 4 and replace its `routePair` with these test fields.

```json
{
  "nets": ["/USB_DP", "/USB_DM"],
  "width": 0.2,
  "gap": 0.25,
  "layer": "F.Cu",
  "guide": [
    {"at":[113,115],"via":{"to":"In1.Cu","size":0.6,"drill":0.3}},
    {"at":[119,115]},
    {"at":[124,120]},
    {"at":[132,120],"via":{"to":"F.Cu","size":0.6,"drill":0.3}}
  ],
  "tune": {"extra":1.2,"bends":2}
}
```

- `guide` contains up to 32 ordered trunk centerline points in board mm, excluding pads. Enter and leave perpendicular to pad rows and turn at most 45° at once. Start on an outer layer and end on a layer with the destination pads. Place paired through vias only on straight sections. `to` selects the following layer. Separation expands to accommodate via lands.
- Optional `tune` adds signed `extra` mm per trace on the longest trunk segment. The sign selects the first bend direction. Choose 1–8 `bends`. Symmetric tuning preserves turn-induced mismatch. Specify `constraints.matchGroups` for length or skew limits. Timing requires `psPerMm` for each layer and `viaPs` for through vias.
- Read back nets, layers, widths, endpoints, via positions, drills, and diameters. View both nets by color in overlay or per layer. Detours include nearby obstacles. `lengthsMm` lists straight lengths in net order excluding barrels. `deltaMm` is the absolute difference. Legacy `lengthMm` appears for equal lengths only. `coupledMm` measures trunk centerline excluding fanout and via expansion. `fanoutMm` counts end fanouts only. `minGapMm` checks same-layer traces and through-via lands across nets with 0.000002 mm rounding allowance, excluding pads. Verify impedance, return, and signal integrity separately.
- Pair routing and group tuning require clean whole-board DRC, no skipped libraries, and completed parity. Review overall `status` because netlist and signal constraints can still prevent approval.

### Single-layer detours

Enable automatic avoidance for aligned pads or use `native_example` index 6 with an M3 mounting hole between rows. Replace example dimensions with project and manufacturing requirements.

```json
{
  "routePair": {
    "nets": ["/USB_DP", "/USB_DM"],
    "layer": "F.Cu", "width": 0.2, "gap": 0.25,
    "detour": {"step": 0.5, "maxOffset": 4, "clearance": 0.3}
  },
  "constraints": {"matchGroups": [{"nets": ["/USB_DP","/USB_DM"], "maxDeltaMm": 0.05}]}
}
```

- `gap` is pair edge spacing. `clearance` is obstacle spacing. `step` must be at least width plus gap. Use 2–256 forward steps. `maxOffset` allows 1–32 complete steps on either side.
- Aligned endpoints use one outer layer, forward straight or diagonal steps, and up to 32 turns of 45°. Minimize diagonal steps, then bends and offset. Omit `guide` and `tune`. If search fails, change placement or use guide points.
- `pair.detour.guide` returns centerline turns. `observedMm` estimates readback clearance to other pads, vias, and same-layer straight traces or stays empty without obstacles. Up to 64 nearby obstacles appear in red. Noncircular pads use bounding circles. Review board edges, arcs, keepouts, pours, complete DRC, and actual manufacturing limits independently.
- Remove `detour` to trigger DRC at the hole. Restore it with `maxOffset` of 1 mm and expect no approvable route.

### Automatic pair layer changes

Load `native_example` index 8 or enable automatic paired through vias. Two front test pads and a `/TEST` trace obstruct this four-layer fixture. Put these fields inside `routePair`.

```json
{
  "detour": {
    "step":0.5,"maxOffset":1,"clearance":0.3,
    "via":{"to":"In1.Cu","size":0.6,"drill":0.3}
  }
}
```

- Choose an enabled alternate `via.to` layer. The route must return to the starting layer. Minimize transitions before diagonals, turns, and offset. Reserve two straight steps for transitions. Step must meet both width plus gap and half the sum of via diameter and obstacle clearance. Limit turns and changes together to 32.
- `pair.detour.changes` lists centers, destination layers, diameters, and drills. Inspect layer traces and through lands for clearance. Dashed traces show other layers in overlay. Verify propagation and via delays before interpreting timing.
- Removing `detour.via` leaves no single-layer route within 1 mm. A through mounting hole also blocks switching in the same bounds. Blind or buried vias, edges, arcs, keepouts, and pours remain outside search coverage. Verify manufacturing and returns.

### BGA fanout and escape

Enter a reference, balls, destination layer, and dimensions on a saved board. Query `{"describe":"escapeBga"}` or load `native_example` index 5. Only four of 100 balls connect to test points. The rest are marked unconnected. Do not power this fixture.

```json
{
  "escapeBga": {
    "ref": "U1", "balls": ["C5", "H6", "E3", "F8"],
    "layer": "In1.Cu", "width": 0.16, "clearance": 0.2,
    "via": {"size": 0.55, "drill": 0.3}
  }
}
```

- Select 1–16 distinct `pad_prop_bga` balls. Use round SMD pads on a square grid with orthogonal rotation. Each ball needs its own two-pad net terminating on another footprint with no existing routes, vias, or same-net zones.
- Select a different enabled signal layer. `size` is via diameter and `drill` is drill diameter in mm. The search infers pitch from coordinates and tries four diagonal half-pitch escapes with through vias and straight or 45° routing. A destination SMD pad on another layer may need a return via.
- Spacing covers pads, vias, straight traces, and candidate routes. Limits are 20,000 objects and 8,192 combinations. Blind, buried, via-in-pad, and multipoint power escapes are unsupported. Inspect arcs, edges, zones, keepouts, and special pads separately.
- `escape` lists `balls`, `nets`, `targets`, and `lengthsMm` in selection order, excluding barrels. Inspect overlay, single-layer, and ball-array views. Above 2,048 pads the background array is omitted. Agent replies exclude drawing data.
- Escape follows schematic and PCB operations in a copy. Keep it separate from `routePair`, `tuneGroup`, and read-only queries. Review every route. DRC, unconnected items, parity, constraints, or expected netlist failures block approval. Test a 0.2 mm drill for a board-rule violation or omit F8 for an unconnected item.

### Group serpentine tuning

Enter 2–8 independent comma-separated nets on a saved board. Query `{"describe":"tuneGroup"}` for details. Only `expect` and `constraints` can accompany it. This example targets the longest net.

```json
{
  "tuneGroup": {"nets":["/D0","/D1","/D2"],"bends":2,"reverse":["/D1"]},
  "constraints": {"matchGroups":[{"nets":["/D0","/D1","/D2"],"maxDeltaMm":0.01}]}
}
```

- Tuning only adds length. `targetMm` must be at least the original maximum. Each net needs two pads and one continuous path of up to 512 straight segments with through vias only. Exclude arcs, branches, and same-net zones. Use the longest unlocked, ungrouped horizontal or vertical segment or map nets to segment UUIDs in `segments`. Same-layer zone restrictions still apply.
- Use 1–8 `bends`. `reverse` flips the initial bend relative to the original segment direction for specified nets. The service preserves that direction and spacing rules. Review before and after lengths. A readback deviation above 0.00005 mm or any failed member rejects the group. For coupled pairs use `routePair.tune`.

## Length, timing, and return paths

Submit only `constraints` for a read-only review. When attached to an edit, failed signal checks, missing required inputs, or DRC errors block approval. Refill copper first. Replace the two assumed GND planes with the actual stackup.

```json
{
  "constraints": {
    "matchGroups": [{
      "nets":["/D0","/D1","/D2"],
      "maxDeltaMm":0.5,
      "timing":{"psPerMm":{"F.Cu":6,"B.Cu":6.2},"viaPs":9,"maxSkewPs":10}
    }],
    "returnPaths": [{
      "net":"/D0","reference":"GND",
      "planes":{"F.Cu":"In1.Cu","B.Cu":"In2.Cu"},"stitchMm":2
    }]
  }
}
```

- `matchGroups` compares maxima and minima for length or estimated delay. Length sums straight segments. Delay sums layer length times ps/mm and via count times `viaPs`. Timing requires two-pad nets, no arcs, each layer coefficient, and via delay when vias exist. Check branches, pads, coupling, and via stubs separately.
- `returnPaths` checks centerline coverage against saved filled polygons on the specified net. Missing mapping or fill leaves coverage unverified. Optional `stitchMm` searches by center distance for through vias on the reference net. Pad and via clearances can create gaps. Confirm island connectivity, reference suitability, and actual return current independently.
- `pcb.signals` reports per-net lengths and estimated delays, affected segment count, missing layers, first gap, and first absent nearby return via. Use up to 32 rule groups and 64 matching members. Split large checks if geometry exceeds the budget.

### Differential coupling and reference copper

For two-net `constraints.matchGroups` add `"coupling":{"gapMm":0.25,"toleranceMm":0.02,"maxUncoupledMm":3}`. Tolerance must be below edge gap. Each segment projects same-layer parallel spans within tolerance and merges overlaps. Check total uncoupled length per net and the first uncovered point. This covers straight two-pad nets only. Missing widths, arcs, and exceeded limits prevent a pass. Via and pad coupling and field solving are outside scope.

Optional `corridorMm` requires half the width on each side of the centerline. The minimum distance to the filled boundary excludes coincident out-and-back edges used for KiCad holes. Seams between fills can still look narrow. With `anchorVia:[x,y]` each accepted contour must directly contain the specified same-net through-via center. Missing anchors or contours are reported. Check indirect connections through pads, traces, and other vias separately.

```json
{"constraints":{"returnPaths":[
  {"net":"/HSE","reference":"GND","planes":{"F.Cu":"In1.Cu"},
   "corridorMm":0.2,"anchorVia":[165.475,114.295]}
]}}
```

### Add return vias

```json
{"stitch":{"nets":["/SWDIO","PWM2"],"reference":"GND","planes":["In1.Cu","B.Cu"],
           "size":0.6,"drill":0.3,"clearance":0.23,"radius":1.5}}
```

Run separately on saved, refilled boards with straight routing. Optional `constraints` and `expect` are allowed. Confirm actual same-net fills on 2–8 reference layers. An isolated via touching one layer cannot provide an interlayer return. Limits are 16 signal nets and 64 signal through vias. Example dimensions use mm.

- Reuse nearby same-net through vias inside every specified fill. Otherwise search 13 radii and 32 directions around each signal via, avoiding pads, tracks, vias, and new candidates. Noncircular pads use bounding circles. If any location fails, inspect candidates before retrying the entire batch. All-reused results are read-only.
- New vias trigger native save and refill. Readback checks each center, net, drill, diameter, span, and reference fill. Approval requires whole-board ERC, DRC, and parity. Board rules govern edges, keepouts, and process constraints. Geometry alone cannot prove return quality.
- `returnPaths.stitchMm` alone checks for nearby same-net through vias. With `anchorVia` it checks membership in anchored fills too. Check plane continuity separately.

## Migrate older projects

- Open saved KiCad projects directly. Unchanged copies skip the editor. Native value and route edits run on staged copies. Approval saves the reviewed files without rerunning the plan. Keep originals for the older toolchain.
- Read legacy `.airoom.json` through `blueprint`. Insert a migration request from an old chat or archive. Without sources, recheck libraries, polarity, pin numbers, and origins. Custom library writes, old group locks, simple matched pairs, and one-click enclosures need manual conversion. Design enclosures after saving the new PCB. Existing `hardware-revision` requests still open through the revision view.
- Keep the `hardware-design` skill ID and use `hardware-edit` for new submissions. Legacy `example`, `draft`, `preflight`, `trial`, and `save_route` actions are retired. Missing runtimes are reported without a fallback generator.
- Dry-run synchronization by UUID. If a known reference appears new, check identifiers. Only try reference matching after confirming a unique one-to-one map. Then set `dry_run` to false and preview again. Duplicate numbered footprints discard the copy. Review newly detected field differences before rerouting.
- Overviews, 3D envelopes, mechanical views, and placement checks accept translations and rotations from legacy `at` and native `transform`. Non-unit scaling is unsupported. Local routes retain lock, group, and same-layer zone restrictions.

## Mounting holes and optional parts

Load `{"action":"native_example","index":2}`. Expect five assembly flag changes, PCB-only H1–H4 and DNP R1. Save the draft and preview production. Both BOM and placement should contain only R2. Canceling export preserves the saved design.

To add a mechanically isolated mounting hole, adapt the example coordinates to the board and spacing.

```json
{
  "board": [
    {"place_footprint":{"lib":"MountingHole:MountingHole_3.2mm_M3","ref":"H1","at":[107,108]}},
    {"set":"H1","board_only":true,"in_bom":false,"in_pos":false},
    {"find":{"kind":"footprint","board_only":true}}
  ]
}
```

- `board_only` applies to PCB `set` and `find` independently of schematic `on_board`. Set BOM and placement exclusions explicitly. After `board_only:false`, verify schematic correspondence.
- Keep normal synchronization for holes with schematic symbols. Grounded electrical holes must stay in the netlist.
- Use `dnp:true` consistently on both sides. `pcb.assemblyChanged` counts changed references and `pcb.assemblyChanges` shows up to 40 old and new flags. A dash indicates an empty flag.

## Production package

Choose a complete schematic and PCB, optionally select a [fabricator preset](hardware-audit.md#fabricator-presets), and preview production. User-only `export` requires current `path` and `revision`. It reruns ERC, DRC, and parity. Warnings, exclusions, missing libraries, unconnected items, or incomplete checks block export. It then verifies X2 copper, drill connectivity, netlist, and assembly data. Grouped, duplicate, missing, or undeclared extra references in either table block export. Inspect `assembly` in the preview and `review.json`.

| Summary field | Meaning |
| --- | --- |
| `bomCount`, `placementCount` | Independently verified reference counts in each CSV |
| `boardOnly` | PCB-only parts excluded from both tables, with no pads or only unnumbered netless NPTH holes. Names must be absent from the netlist |
| `dnp` | Both sides mark the part DNP and exclude it from both tables |
| `excludedFromBom` | Remaining references excluded from the BOM in both netlist and PCB |
| `excludedFromPlacement` | Remaining references excluded from placement on the PCB |

Automatic export requires verifiable placement parts. KiCad absolute mm coordinates use inverted Y and 0.01 mm tolerance. Rotation wraps at 360° with 0.01° tolerance. A standalone legacy `placement.csv` may omit Rot and report `placementRotation:false`. Production requires Rot.

Approval creates `hw-fab-*` with copper, both sides of mask, paste and silkscreen, outline, plated and non-plated drills, BOM, positions, board STEP, check reports, and `review.json` with SHA-256 digests. Source path and revision identify the original project. Review unconfigured process or stock checks and findings manually. The package stays a draft pending full PCBA, placement convention, polarity, and physical checks.

`assembly-guide.txt` groups verified references, footprints, coordinates, and angles by TOP and BOTTOM and lists DNP, PCB-only, and table exclusions separately. `review.json` stores side counts in `assemblySides` and preserves `assembly`. Confirm sequence, origin, rear mirroring, polarity, and first article. From the package directory run `sha256sum -c SHA256SUMS` to verify all other files including `review.json`.

## Implementation and deployment

The Rust port from [Backplane 69730fe](https://github.com/BackplaneWorks/Backplane/tree/69730fe2aa95316229e8f16f71877e3b2f295194) retains the [MIT license](../tools/airoom-kedit/src/Backplane-LICENSE). It includes knew, kedit, kroute, sch_sym, sch_plan, sch_audit and related modules, bp-placement for board layout, and nng, proto, fl, and sexpr from bp-kicad-core. The standalone `airoom-kedit` process implements Call, encodes requests using runtime descriptors, and serializes headless KiCad calls on staged projects. Adaptations cover initialization, sockets, sheet selection, power symbols, synchronization paths, library restrictions, and cleanup. airoom supplies previews and checks.

On Linux x86_64 use `extensions/hardware/scripts/install-hardware-linux.sh`. On Apple Silicon use `extensions/hardware/scripts/install-hardware-macos.sh`. The Mac editor requires macOS 26 or later. See [installation and verification](hardware-audit.md#installation-and-verification). The hardware extension supplies the helpers separately from the host. Editing needs Backplane KiCad 10.99.0-bp.17.3, API 2. Standard KiCad 9 CLI still reads legacy projects. Native saving can upgrade formats. Retain originals and open new copies with the matching KiCad version.

## Tool protocol

Built-in chat tools and hardware MCP share `hardware_query` and require project read access. Retrieve an [example](../backend/src/hardware/native-example.json) with `native_example`. Send `{"describe":true}` or `{"describe":"add"}` in a `native` plan for available operations or parameters. Raw IPC, arbitrary netlist paths, library writes, and live co-editing are unavailable. Each request starts from its input revision and applies `schematic` before `board`. Coordinates use mm with default board top left at `[100,100]`.

Example creation request

```json
{
  "action": "native",
  "plan": {
    "create": {"name": "Board", "size": [60, 40], "layers": 4},
    "schematic": [
      {"add": [{"symbol": {"lib": "Device:R", "ref": "R1", "at": [101.6, 76.2], "value": "1k", "footprint": "Resistor_SMD:R_0805_2012Metric"}}]}
    ],
    "board": [
      {"import_netlist": {"match_mode": "uuid"}},
      {"move": "R1", "to": [125, 115], "rot": 90}
    ]
  }
}
```

This illustrates placement and synchronization without wiring. To edit an existing project, omit `create` and supply the discovered worktree-relative `path` and full `inspect` revision at the top level. Agents submit the whole request in a `hardware-edit` block. The panel editor takes only the plan object. Try `import_netlist` with `dry_run:true` first. Decide explicitly whether to match by reference, delete extra footprints, or remove routing.

| Operations | Purpose |
| --- | --- |
| `find`, `lib_items`, `lib_item` | Document selection and loaded library queries |
| `add`, `delete`, `set`, `move`, `flip` | Geometry, symbols, sheets, wires, labels, footprints, vias, and zones |
| `import_netlist`, `place`, `place_board`, `place_footprint` | Synchronization from the matching schematic and placement |
| `route`, `optimize`, `corridor`, `check`, `refill` | Routing, optimization, corridors, constraints, and refill |
| `netclass`, `rule`, `stackup`, `page_settings`, `title_block` | Rules, stackup, drawing settings, and titles |

## Save and recover

The service verifies revision and sheets and stages design files and supported local libraries. Limits are 96 KiB per plan, 256 operations per document kind, 64 MiB of pending files per proposal, and 150 seconds per process. Existing inputs retain 8 MiB per file and 32 MiB per project limits. Unsupported library tables prevent staging. External models, separate documents, and production directories stay outside the copy. Recheck models and regenerate production data. Manage tool and worktree permissions independently.

Batch errors, timeouts, and unconfirmed saves discard the temporary copy. Review synchronization, routing, ERC, and DRC. The panel shows up to 24 drawings and stops adding images after 12 MiB total, plus 50 rows per check and 100 differences per direction. Agent results have separate limits.

Only user previews register proposals. Up to eight pending entries remain for 30 minutes, bound to room and worktree. Restart requires a new preview. Approval rechecks the digest and writes a fresh `hw-v-*` directory with `airoom-version.json` and `airoom-native.json` containing plan and check summaries. Original files, drafts, and previous placements remain available. Switch projects to return to an older revision.

## Verification

```sh
cargo build --locked -p airoom-kedit -p airoom-gerber
cargo test --locked -p airoom-kedit
cargo test --locked -p airoom-plugin-hardware --lib native_ -- --include-ignored --skip native_legacy --test-threads=1
```

- `native_hierarchy_route_and_approval` covers four layers, sheets, annotations, wiring, routing, dry runs, cross-room isolation, repeated approval, and staleness.
- `native_mcu_and_failed_batch` covers STM32G431RBTx placement, 64 pads, visible open connections, deletion, and source preservation after failure.
- `native_block_design_and_constraints` covers six layers, wrong nets, length limits, rule and fill readback, and production export. `native_guided_layout_and_stackup` covers dry runs, fixed parts, incompatible footprints, eight layers, flipping, and holes.
- `hardware.test.mjs` covers chat submissions, paths outside the workspace, and missing revisions. These tests exclude autonomous real-model design, complex whole-board optimization, live co-editing, exhaustive operation combinations, and physical validation.

See [fixture setup](hardware-audit.md#installation-and-verification). `native_delivery` covers batch values, board geometry, route edits, production packages, and stale approvals. `native_legacy` covers older drafts, libraries, and native revisions. `route_revision` checks legacy fields, duplicate footprint rejection, and reference synchronization.
