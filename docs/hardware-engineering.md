# Hardware engineering and acceptance tests

**English** · [简体中文](hardware-engineering_zh.md) · [Documentation](../README.md#documentation)

Desktop, server, and agent tools use the same [hardware service](../hardware/src/hardware/mod.rs), worktrees, chat, and user approval. This guide covers design and verification. Supply chain operations, team scheduling, SSH synchronization, and BMAD workflows remain separate.

[Simulation](#circuit-simulation) · [Enclosures](#mechanical-design-and-delivery) · [SolidCraft](#solidcraft-parts-assemblies-and-motion) · [Mass](#system-mass-and-center-of-gravity) · [Motion](#rotational-and-linear-motion) · [Cables](#fixed-cables-and-cut-length)

## Delivery sequence

| Workflow | Verifiable result | Further validation |
| --- | --- | --- |
| 1. `native`, `publish` | Multi-sheet schematics, standard libraries, PCB synchronization, four-layer routing | Complex pair constraints and length tuning |
| 2. `route`, `publish` | Reference and net checks, segment UUID edits, DRC and parity preview, baseline recheck | Refill same-layer copper and verify |
| 3. `netlist`, `simulate` | Standalone or project netlist, bounded models, DC optimization, transient samples and plots | Approved vendor models, parasitics, optimization, measurement correlation |
| 4. `electrical` | Length, mismatch, microstrip impedance, series resistance and drop, reference sampling, junction temperature | Branch and return analysis, frequency-domain SI/PI, field solving, cooling conditions |
| 5. `mechanical`, `save_enclosure` | Orthogonal outlines, external clips, feature trees, PCBA STEP, straight translations | Curved outlines, internal cutouts, rotating probes, plug geometry, deformation |
| 6. `inspect` and drawing views | Optional tracking of saved changes | In-place editing, undo, and co-editing need transaction and recovery tests |

## PCB revisions

- Use [native editing](kicad-native.md) for multi-sheet projects. Synchronize footprints on a copy before routing. Revalidate stackup, zones, and signal constraints when migrating legacy `inner`, `pairs`, or `dualLayer` settings.
- Search by net in local routing. Omit `plan` from `route` to list segments. With `{"uuid":"<segment UUID>","width":0.25,"extra":1}` a horizontal or vertical line gains 1 mm through two 45° bends. A negative sign selects the other side. Alternatively replace `extra` with up to 32 absolute `viaPoints`. Preserve endpoints and layer. Locks, groups, multilayer zones, or same-layer pours block the change. Approval saves only the native project. Regenerate and review manufacturing data separately.
- Follow mode checks the visible saved drawing every five seconds. Unsaved editor changes stay invisible.

## Circuit simulation

Generate the model table from the current netlist in **Simulation**. Verify inferred R/L/C values and supply missing values, ground, sources, and pin order. Map every reference and declare external connections as `"port"`. Include every original net and resolve unmapped parts and unconnected pins first. The service builds fixed statements from numerical inputs and accepts no arbitrary SPICE directives.

This divider uses J1 as the port. The schematic supplies R1/R2 connectivity and the input supplies values. The sweep varies R1 across three multipliers and selects the closest output voltage by absolute error.

```json
{"models":{"J1":"port","R1":["R",["1","2"],1000],"R2":["R",["1","2"],1000]},"ground":"GND","sources":[["V","VIN","GND",5]],"vary":1,"sweep":[0.5,1,2],"target":["OUT",2.5]}
```

- R, L, C, V, and I use SI units. D expects anode and cathode with IS, N, RS. NMOS uses drain, gate, source, VTO, and KP with bulk tied to source, level 1 and W/L of 1. Arrays support multi-die packages. Limits are 96 references, 65 nets, 64 linear elements including sources, and 64 nonlinear elements.
- `vary` and `pulse` are one-based. Project mode expands linear elements by lexicographic reference then appends `sources` in order. Standalone mode follows `parts`. DC allows 16 multipliers. Transient `"tran":[0.00005,0.01]` specifies step and end time in seconds. Optional `pulse` selects a pulsed voltage source. Use up to three multipliers, 256 points per curve, and 16 `probe` nets. Sampling can miss peaks. Agent queries return summaries.
- The [integration fixture](../hardware/src/hardware/tests.rs) `rgb4_model_mapping` uses 28 references with J1 as a port. Its NMOS and LED parameters exercise connectivity and calculations. Verify the gate divider separately. LED current, brightness, and switching performance remain unverified.

## Electrical estimates

The [electrical module](../hardware/src/hardware/electrical.rs) sums straight traces only. Use exact PCB net names. Leave unknown inputs empty. For branch currents and vias see [supply-side analysis](hardware-audit.md#pcb-voltage-drop-and-current-density).

| Input | Units and scope |
| --- | --- |
| `microstrip` | Dielectric height in mm and relative permittivity. The [approximation](https://www.cdeep.iitb.ac.in/slides/A09/EE611/EE611-L2.pdf#page=33) assumes thin outer copper and a continuous plane |
| `reference` | Reference net and layer. Sample saved filled polygons along the centerline at intervals up to 0.25 mm. Inspect gaps, skipped samples, and exhausted budgets. Connectivity needs separate review |
| `copperUm`, `currentA` | Thickness in µm and per-net current in A. Series model at 20 °C excludes branches, vias, pours, and thermal feedback |
| `pairs` | Two nets and permitted total length difference in mm. Layer changes or arcs preclude acceptance |
| `thermal` | Ambient °C, loss W, resistance K/W, and limit °C per part. Single-resistance estimate excludes nearby heat sources and airflow |

## Mechanical design and delivery

- [Profiles](../hardware/src/hardware/enclosure/profile.rs) support rectangles and single simple orthogonal polygons with 4–64 edges and a turn at each vertex. Self-crossings, gaps, and offset collapse fail. Nonrectangular cases allow flat walls, windows, and posts. Side openings, clips, fillets, and ribs require rectangular outlines.
- `snaps` adds one exterior hook per side, increasing total width by 3 mm. Leave those sides unopened. Verify flexure and fatigue independently. For unfilleted rectangles `timeline` generates SolidCraft `tray.sc`, `lid.sc`, and two JSON scripts using box and cylinder booleans. Rebuilds require one closed solid and volume agreement within 0.1% of STEP. Similar volumes cannot establish identical geometry.
- `solidCheck` exports `pcba.step` using authorized standard STEP references and intersects it with each shell. Check missing references in `coverage`. Without models only the board contributes. Preview envelopes cannot verify part identity, offsets, rotation, or pin height.
- Example `motion` is `{"from":[22,-3.5,20],"to":[22,-3.5,4],"size":[1,1,1]}`. The origin is the board's upper-left underside. Right is +X, down is −Y, and up is +Z in mm. The probe translates without rotation. The panel illustrates positions. The [solid calculation](../hardware/src/hardware/enclosure/export.py) checks the initial box and prisms swept by its forward faces over the full path. Overlap above 0.000001 mm³ blocks saving. Verify contact, fabrication clearance, and cable bending separately.

### Ports, cutouts, and posts

Select a reference and link its opening in the enclosure view. USB and connectors appear first. Verify the suggested face from footprint and nearest edge, especially after rotation, flipping, or replacement. Linking replaces a matching suggested top window while preserving other manual windows. If you remove a link, restore the old window manually.

1. Override estimated heights by reference in `heights`. Top windows use front XY envelopes. Side openings use width along the edge and component height. Add `clearance` of 0.2–10 mm on each side. Limits including manual openings are 12 top and eight side openings. Side openings require rectangular boards.
2. For side insertion enter plug width, height, and shoulder-to-tip projection. Refresh to see the orange swept box from outside the wall to the component's outward envelope face. Disable side checking before switching to the lid. Top insertion has a separate control.
3. `board.holeRefs` aligns with `board.holes`. An ambiguous reference or a part without exactly one eligible round NPTH yields null. Suggested `mountRefs` prefer unique H references. Select other holes by index. Reselect an older indexed hole to link a unique reference. Choose up to 12 distinct holes across both forms.
4. Loading history recalculates against the current project. Reselect missing, duplicate, or ambiguous references. Check current index, diameter, and coordinates in `links.mounts` and inspect lid posts, base posts, ribs, and windows for conflicts. Saving retains the links and results without changing the PCB.

Merge into the complete `mechanical` plan and check for an existing duplicate J1 opening first.

```json
{
  "mounts": [],
  "mountRefs": ["H1", "H2", "H3", "H4"],
  "ports": [
    {"reference":"J1","face":"south","clearance":0.6,"plug":{"width":9,"height":4,"projection":3}}
  ]
}
```

- `face` accepts top, north, south, west, and east. Link one window per reference. Opening coordinates start at the board’s upper left, with X right and Y down. Top `rect` contains center X, Y, width, and depth. Side rectangles use edge coordinate, center Z, width, and height. Measure horizontal edges from the left and vertical edges from the top. Rear parts have negative center Z.
- Optional side `plug` width and height are 0.1–200 mm. Leave at least 0.2 mm on each side in both directions. Checks include the board, nearby envelopes, and selected posts. `projection` accepts 0–600 mm. Omission leaves length unverified. In `links.ports`, `reach` is the nonnegative distance from outer wall to component face. Negative `spare` (projection minus reach) blocks saving.
- For an 80 × 60 × 1.6 mm board with J1 envelope [15,56.6,8.94,6.8], height 5 mm, wall 2 mm, and edge clearance 0.5 mm, expect center [15,4.1], opening 10.14 × 6.2 mm, and 0.5 mm spare. Projection 2 mm or width 12 mm should fail.
- On save or STEP review the CAD runtime measures each swept plug against both shells. A top plug comes first, followed by enabled side plugs in `ports` order as `plug`, `plug2`, and so on. PCBA checks run separately. Confirm real mating depth, simultaneous insertion, cables, missing models, and physical fit. For static SolidCraft review retain `ports` and `mountRefs` but remove insertion probes after checking them.

### Screw and tool access

Choose mounting holes and enable screw and driver checks. One size applies to each selected post. Replace example dimensions with actual fastener, pilot, material, and tool specifications. Refresh and select a hole. Gold marks a seated screw, cyan the selected tool, and red conflicting holes. Use the correct open or closed view.

- Disable `lidScrews` to fasten the PCB first. The head sits on the PCB and the lid is absent during insertion. Check the seated head against the installed lid.
- Enable `lidScrews` to fasten through the lid, compression post, and PCB. Grip includes board thickness, overhead clearance, and lid thickness. Recheck length after switching modes. Unplug external connectors before reversing the sequence for service.

Merge into the complete `mechanical` plan in mm. Omitting `screw` retains legacy behavior.

```json
{
  "lidScrews": false,
  "screw": {
    "diameter": 2.5, "length": 4, "headDiameter": 4.5, "headHeight": 2,
    "lengthTolerance": 0.1, "gripTolerance": 0.2, "minEngagement": 2, "tipClearance": 0.5,
    "driverDiameter": 4, "reach": 15, "handleDiameter": 18
  }
}
```

The [geometry check](../hardware/src/hardware/enclosure/geometry/access.rs) resolves current holes into `links.screws`. Check `reference`, `index`, and `hole`. Calculations assume coaxial flat-ended screws measured from the bearing surface to the tip.

| Field | Interpretation |
| --- | --- |
| `radialGap` | Hole radius minus shank radius must be positive. The shank must exceed the pilot diameter. Inspect bearing surface, neighboring heads, and insertion paths |
| `grip`, `penetration` | Nominal grip and engagement interval. Subtract grip from under-head length and apply the sum of both one-sided deviations in each direction |
| `tipGap` | `bottom` minus maximum penetration must meet `tipClearance`. Minimum penetration must meet `minEngagement` |
| `lengthRange` | Nominal under-head lengths meeting both limits. If empty, change grip, pilot, or fastener |
| `minReach` | Minimum distance from head top to handle front based on handle diameter, walls, and front envelopes with 0.2 mm allowance. Check shaft clearance too. Irregular boards use a bounding rectangle |

For board 1.6, overhead clearance 8, wall 2, base post 4, pilot 2, and hole 3.2 mm, expect open and closed lengths of 3.9–4.8 and 13.9–14.8 mm. Lengths 4 and 14 mm both give 2.1–2.7 mm engagement and 1.3 mm tip gap. An open length of 5 mm leaves only 0.3 mm and blocks saving.

With PCBA STEP enabled, envelope clearance precedes solid intersections. `screw#1/driver/pcba` gives hole 1 shaft overlap. Continuous vertical cylinders cover the head, shaft, and handle above obstacles. Handle diameter must meet or exceed shaft diameter. Intentional pilot engagement is excluded from base intersections while penetration is checked against PCBA. Without PCBA review, CAD saves check shells only. Printable models omit tools and screws. Check and remove `screw` before static SolidCraft review.

`review.json` records parameters and results. Saving repeats envelope and STEP checks. Verify missing models, seating pads, drill depth, drive engagement, washers, relief, and effective threads. Axial tolerances exclude angled access, hand clearance, torque, and physical service trials.

### SolidCraft parts, assemblies, and motion

Load the base and stepped pin example without a PCB. Adjust clearance, placement, and features in the tree or JSON. Rebuild and inspect the STEP views or numerical results. For board checks select a project first. Standalone checks require local SolidCraft CLI and Open CASCADE. Board checks also require the matching KiCad runtime.

Fetch `solid_example` through `hardware_query` or try this minimal standalone request.

```json
{
  "action": "solid",
  "plan": {
    "clearance": 0.5,
    "parts": [
      {
        "name": "Foot",
        "at": [3, -8, -4],
        "features": [
          {"kind":"box","op":"new","at":[0,0,0],"size":[4,4,3]}
        ]
      }
    ]
  }
}
```

Paste only `plan` into the panel. Add top-level `path` and `revision` from `inspect` for combined checks. Use board upper-left underside as origin, +X right, −Y down, +Z up, in mm.

- A 32 KiB plan accepts 1–8 uniquely named parts. Use letters, digits, underscores, and hyphens up to 32 bytes. PCBA is reserved. Declare a `parent` first. Apply `tilt:[x,y]` about parent X then Y, `turn` about Z, then `at` translation. Angles default to 0 and allow ±360°. Root parts use world coordinates. Static mates and motion groups are described below.
- Each part has 1–24 features. Begin with `op: new` and add or remove material with `join` or `cut`. Length, radius, and diameter range from 0.01 to 1000. Each part must produce one valid closed solid. The plugin generates native scripts from supported fields.
- `clearance` applies to pairs involving planned parts and accepts 0–20 mm. Default 0 permits contact. Overlap above 0.000001 mm³, a shortfall above 0.000001 mm, or missing PCBA models returns `blocked`. If STEP board thickness falls below nominal, PCB clearance increases by the difference, potentially conservatively at sides or underneath.

| `kind` | Parameters and geometry |
| --- | --- |
| `box` | Minimum corner `at` and positive XYZ `size` |
| `cylinder` | Base center `at`, `diameter`, and +Z `height` |
| `extrude` | Sketch origin `at`, XY `points`, and +Z `height` |
| `revolve` | Axis origin `at`, radial and height `points`, full revolution around local Z |
| `shell` | Open native `face` and hollow inward by positive `thickness` |
| `rib` | Straight XY rib from `at` along `dx`, `dy` with +Z `height` and `thickness` |
| `grid` | Copy `seed` along +X and +Y with `columns`, `rows`, positive `pitch_x` and `pitch_y` |
| `circular` | Evenly distribute `count` including seed around local Z through (cx, cy) |
| `mirror` | Mirror `seed` across X or Y = `distance` using `axis` x or y |
| `loft` | Coaxial circles from base `at` along +Z with `diameter`, `end_diameter`, and `height` separation |
| `sweep` | XY circle of `diameter` at `at` along XZ arc turning from +Z toward +X. `radius` exceeds section radius. `angle` 1–180° |
| `offset_face` | Native `face` and signed `distance`, omit `op` |
| `fillet` | `edges` as 1–16 3D points on edges and `radius`, omit `op` |
| `chamfer` | Same `edges` and equal `distance`, omit `op` |

Sketches close automatically with 3–64 ordered points. Read back editable files and STEP for volume, bounds, and geometric centroid. Recheck positioned solids in assembly STEP. Tolerances are 0.1% relative volume and 0.005 mm coordinates. Verify symmetric orientation, identity, fastener tolerances, and motion separately.

Agents receive reports only. Cancel or approve a new `hw-solid-*` directory in the panel. Combined approval rechecks source revision. Custom parts include local `partN.sc`, rebuild scripts, STEP, and STL. `assembly.json` stores the plan, `assembly.step` positioned mechanical solids, and `review.json` results, transforms, and digests. Reference PCBA and shells stay out of the package. Reselect the project when rebuilding.

For acceptance, set clearance to 0.1 mm and try Pin X values 12, 12.15, and 13. Expect success, insufficient clearance, and interference in order. Restore 12, approve, and verify digests. With the runtimes and adjacent native helper run `cargo test -p airoom-plugin-hardware --lib solid_ -- --ignored`.

#### Parametric vent tray and arc sweep

Load `solid_example` index 7. Select grid feature 5 and follow its seed to cylinder cut 4. Set Length to 90, Columns to 4, and Vent to 3.5. Recalculate, apply, and rebuild. Expect 16 grid holes, eight circular holes, and two mirrored holes. Vent drives only the first two groups.

- Select a secondary cylindrical cut or boss and append a grid, circular pattern, or mirror. Groups contain 2–64 instances including the seed, with at most 128 new copies per part. Avoid nested patterns. Each group counts a shared seed.
- `seed` is one-based in the original tree including suppressed features. Reordering updates references. Keep the seed before its copies. Suppress patterns before their seed and restore in reverse. Maintain references manually in JSON.
- `solid` returns `patterns` by part, feature, seed, design diameter, expected and verified counts, and unverified local XY positions. STEP checks use axis, diameter, internal or external direction, overlapping axial ranges, and full cylindrical faces. Truncated, merged, or split faces may remain unverified. Verify depth, breakthrough, tolerance, and machinability separately.
- Append `{"kind":"box","op":"join","at":[17,17,0],"size":[6,6,2]}` to the default tray to close one hole. Expect 11/12 at (20, 20) and blocked saving. Red circles follow the planned axis midpoints and hide during sectioning or measurement. Check the report for off-board coordinates.
- Rebuild before selecting a shell opening face. Straight local XY ribs must join the solid. Omit `op` for shells, ribs, patterns, and mirrors. Lofts and sweeps use new, join, or cut.

Index 8 uses Outlet for the small end of a frustum and the bent solid rod diameter. The parts are 2 mm apart. Adjust Bend for path radius. Native files retain features while `assembly.json` retains cross-part expressions. Arbitrary sections, free paths, and fluid channels remain unverified.

With SolidCraft and CAD installed run `cargo test -p airoom-plugin-hardware --lib advanced::tests -- --include-ignored` to check geometry, references, and missing-hole rejection.

#### Global parameters and linked dimensions

1. Load `{"action":"solid_example","index":6}`. Change Length from 60 to 80 and Thick from 4 to 6. Recalculate. Expect X centers at 10, 40, and 70 mm and depth 8 mm. A coaxial constraint moves the right pin with the last hole.
2. Bind expressions to existing numeric fields. Removing a binding preserves the previous numeric value. Recalculate and apply as one undoable edit or cancel to keep the draft. Rebuild for actual STEP results.
3. Suppress the middle plate cut. Expect two holes and 0.20 mm pin clearance each. Change Bore to `Shaft - 0.2`. Both pins should interfere and prevent saving.
4. Reopen `assembly.json` to retain formulas, refreshed values, suppressed features, and original mate indices. Parts, scripts, and STEP reflect active geometry. A standalone `.sc` file cannot update plugin-level cross-part formulas.

Complete example plan

```json
{
  "parameters": {"Span":"60", "Wall":"2", "Inner":"Span - 2 * Wall"},
  "parts": [{
    "name":"Base", "at":[0,0,0],
    "features":[
      {"kind":"box","op":"new","at":[0,0,0],"size":[60,32,8],
       "formulas":{"size.0":"Span"}},
      {"kind":"box","op":"cut","at":[2,2,2],"size":[56,28,8],
       "formulas":{"at.0":"Wall","at.1":"Wall","at.2":"Wall","size.0":"Inner","size.1":"32 - 2 * Wall"}}
    ]
  }]
}
```

- `parameters` supports 32 case-sensitive names of up to 32 ASCII letters, digits, or underscores, starting with a letter or underscore. Expressions support decimal numbers, unary signs, arithmetic, parentheses, and parameter references. Use mm, degrees for sweeps, and integer counts. Limits are 128 bytes per expression, depth 16, and absolute intermediate value 10⁹. Unknowns, cycles, division by zero, or invalid targets stop evaluation.
- Define `formulas` on each object. Parts can bind `at.0` through `at.2`. Features can bind `at` and `size` components, `height`, `diameter`, `radius`, `distance`, `points` coordinates, `thickness`, `dx`, `dy`, `end_diameter`, `angle`, `columns`, `rows`, `pitch_x`, `pitch_y`, `count`, `cx`, and `cy`. Arrays start at zero, so `points.1.0` means the second point's first coordinate. Numeric fields must exist. Edit bound vertices through parameters and preserve sketch constraints. Standard specifications, topology IDs, review limits, and motion relations remain fixed.
- With the same project `path` and `revision`, read-only `PCB_X` and `PCB_Y` give positive spans and `PCB_T` gives nominal thickness. The center is `PCB_X / 2`, `-PCB_Y / 2`. Bind `wall`, `gap`, `bottom`, `headroom`, `postDiameter`, `bore`, and `radius` on `enclosure`. Recalculate after board changes and inspect openings, datums, and models. The PCB stays unchanged.
- `solid_resolve` checks expressions and modeling arguments and returns the revised plan, `parameters.values`, and `parameters.suppressed`. It runs no CAD and creates no proposal. Use `solid` for recalculation, modeling, enclosure, and assembly checks. Both plans must fit 32 KiB.

#### Reorder, suppress, and restore

Drag features within a part or move them up and down. The first feature stays fixed. Reordering updates parent and child `mate.axes`. Mate indices start at 1 and include suppressed steps. Update indices manually in JSON.

- `suppressed:true` skips a secondary operation while preserving valid parameters and formulas. The first operation, standard hardware, and referenced mate datums cannot be suppressed.
- Shells, face offsets, fillets, and chamfers depend on earlier geometry. The panel locks their order and preceding operations. Suppress dependent face and edge operations first. Restore in modeling order before picking geometry again. Undo or reselect datums if rebuilding fails.

#### Four views, sections, and measurements

Choose a visible cube face or one of six orthographic directions. Four-view mode places the orbit view at upper left, top at upper right, front at lower left, and right at lower right. Standard view buttons affect only the orbit view. Pan fixed views by dragging and zoom each independently. Reset restores all views. Use full screen in narrow panels.

All views share selection, motion position, section, and measurement. Isolate one part or cut along X, Y, or Z. The slider uses a percentage of assembly bounds including motion. Reverse the retained side as needed. Bright lines show mesh intersections without solid caps.

Pick two visible points across views for straight distance and signed ΔXYZ in mm. A third click starts over. Moving the section, changing motion position, or toggling visibility clears measurements. Exploding disables sections and measurement. These actions preserve the plan and approval. Mesh accuracy depends on tessellation and picking.

For native measurements, rebuild a part in the tree and select faces in the model or list. Results use SolidCraft local geometry.

- Cylinders and holes report diameter and axis. Planes report normal.
- Two planes or two cylindrical faces report the smaller angle from 0° to 90°. Opposite directions count as parallel. Infinite-plane or axis spacing appears when the unit-vector cross-product magnitude is at most 1e-9. This numerical threshold has no manufacturing tolerance meaning.
- Compare native faces within one part. Use assembly STEP checks for actual clearance between parts.

#### Rebuild history and version comparison

1. Rebuild the ventilation tray and return to editing. Change Length from 80 to 90, Columns from 3 to 4, and Vent from 4 to 3.5. Apply and rebuild.
2. Choose the earlier baseline in version comparison. Orange outlines and translucent solids show the baseline. Cyan shows the current version. Inspect top view or each version separately. Both use initial assembly coordinates. The earlier-only view hides current PCB and enclosure references.
3. Check parameter values and estimated mass. The tray grows by 10 mm and about 1520.84 mm³. Parts match by name, so renames appear as removal and addition. Dimensions use assembly axes. Angle is the smallest rotation between poses. Inspect local geometry even with equal values. Overlay performs no solid Boolean difference.
4. Compare changed or one-sided static checks for initial clearance, requirement, overlap, and status. Missing results give no clearance or pass information. Consult full reports for motion, removal, fit, and process checks.
5. History holds four distinct plans in the active panel, including blocked rebuilds. Repeating a plan refreshes it. Project, revision, and scope isolate comparisons. Closing may remove history. Clearing history preserves saved files.
6. Restore the complete plan and formulas with undo and redo. History omits approvals. Rebuild and pass assembly checks again before saving.

#### Edit parts in the feature tree

Expand a part. Numbers give modeling order and +/− indicate addition or removal. Edit origins, dimensions, height, diameter, radius, and offsets here. Edit contours in the sketch editor. Only the last feature can be removed. Initial features and referenced axes are protected. Purchased geometry is read-only.

1. Load the plate and stepped pin. Select Plate and rebuild for face or edge picking. Orbit and zoom to inspect the complete local solid.
2. Select the top face, verify the highlight and native name, and add a 0.5 mm face offset. Positive moves outward and negative inward. Magnitudes range from 0.01 to 1000 mm.
3. Rebuild, pick the near upper straight edge, and add a 0.5 mm chamfer. Fillets work similarly. Add one operation at a time with undo and redo.
4. Rebuild the assembly and expect a 4.5 mm plate with 0.2 mm minimum pin clearance. Review snapshots and results before saving.

Panel-only `solid_topology` reads temporary native faces, edges, and meshes without registering a proposal. Beyond 2 MiB continue editing parameters without the snapshot. Reselect geometry after changes. Faces retain the native name. Edges store a local point and `targets` name. Seams and ambiguous names cannot be selected. Rebuild requires matching names and points within 0.00001 mm of the edge. Resizing a hole can invalidate an earlier chamfer. Undo or remove it and reselect. Older `edges`-only plans retain point selection. Confirm design intent after topology changes.

#### Materials and mass properties

Set `parts[].material` in the tree. Native choices are Steel, Stainless Steel, Aluminum, Brass, Copper, Titanium, Cast Iron, ABS Plastic, PLA, Nylon, Polycarbonate, Oak, and Glass. The aluminum plate and steel stepped pin total about 11.4872 g. A yellow marker indicates the initial center of gravity and hides in exploded or displaced views.

- Following [Backplane delivery checks](https://github.com/BackplaneWorks/Backplane/blob/5670bc1dc2b1358d3552ac81504619eb2f25bbbe/deploy/skills/mechanical-cad/references/delivery.md), use final assembly STEP volume and native density. Mass must agree with SolidCraft within 0.1%.
- `massProperties.parts` lists `densityGcm3`, `massG`, `centerMm`, and `inertiaGmm2` in initial assembly axes with inertia about each center. Total center is mass-weighted and inertia uses the parallel-axis theorem in g·mm².
- No materials means no report. Partial materials populate `missing` and suppress totals. `review.json` includes homogeneous planned parts only, excluding reference PCBA, shells, infill, finishes, and unmodeled items. Treat interfering assemblies as diagnostic. Confirm actual densities and fasteners.
- Run `cargo test -p airoom-plugin-hardware --lib -- solid_named_topology solid_hole_resize solid_mass --ignored` for named offsets, stale edges, incomplete materials, rotations, and inertia transfer.

#### System mass and center of gravity

Enable `plan.systemMass` and assign materials to all mechanical parts and standard hardware. Select a PCB to include components and optionally the enclosure. Omitting this field preserves mechanical-only checks and approvals. The following inputs are illustrative.

```json
{
  "systemMass": {
    "limitG": 20,
    "boardDensityGcm3": 1.85,
    "componentG": {"R1": 0.01, "R2": 0.02},
    "trayDensityGcm3": 1.1,
    "lidDensityGcm3": 1.1
  },
  "cables": [{
    "points": [[5,-5,5],[30,-5,5],[30,-23,5]],
    "diameter": 3, "radius": 6, "minRadius": 5, "allowance": 10,
    "gramsPerMeter": 25
  }]
}
```

Follow [Backplane delivery guidance](https://github.com/BackplaneWorks/Backplane/blob/5670bc1dc2b1358d3552ac81504619eb2f25bbbe/deploy/skills/mechanical-cad/references/delivery.md) to check final solids and installed quantities. Use initial assembly coordinates, mm, g, and a mass-weighted center.

| Installed item | Input and calculation |
| --- | --- |
| Mechanical parts and fasteners | Count each native material and STEP instance once. Exclude duplicate BOM counts and virtual access-check screws |
| Base and lid | Multiply STEP net volume converted to cm³ by `trayDensityGcm3` or `lidDensityGcm3`. Calibrate uniform effective density for printed parts |
| Bare PCB | Apply `boardDensityGcm3` to exported board STEP thickness and volume. Calibrate for missing copper or mask. Keep component densities separate |
| Components | `componentG` by unique reference. Use envelope XY center and nominal board thickness plus half-height, or negative half-height at the rear. Exclude DNP and padless footprints. Check through-hole, asymmetric, and estimated heights |
| Measured PCBA | Replace both board density and component masses with `"pcba":{"massG":5,"x":20,"y":-13,"z":1.2}`. Use assembly coordinates with −Y down. Reconfirm after board or placement changes |
| Cables | Multiply `cables[].gramsPerMeter` by installed centerline meters. Integrate straight and tangent arc lengths for the center. Exclude cut allowance. Check terminals, adhesive, and ties separately |

- `limitG` is optional. Masses and densities must be positive. Use measured PCBA beyond 256 unique references. Never mix board input methods. Switching clears the other fields and supports undo.
- `systemMass.items` lists category, name, mass, and center. Inspect `missing` for absent, duplicate, or unannotated references and other gaps. `unknownRefs` lists obsolete inputs. Clear obsolete values. Status `incomplete` displays only `knownMassG`, hides system center, and blocks saving.
- Complete reports include `massG`, `centerMm`, and `marginG` (limit minus estimate). `over_limit` blocks saving. Check overall `status`, coverage, and clearances independently.
- The yellow marker now represents the system. It hides during sectioning, isolation, measurement, explosion, noninitial motion, or missing reference meshes. Compare system mass and center separately in history. `massProperties` still reports mechanical inertia only.
- Run `cargo test -p airoom-plugin-hardware --lib system_mass` and `cargo test -p airoom-plugin-hardware --lib solid_system_mass -- --ignored`. The latter requires KiCad, kedit, SolidCraft, and Open CASCADE. Removing R2 mass, retaining obsolete references, or lowering the limit below the total must block saving.

#### Sketches and dimensions

Create an extrusion or revolution in an empty editor or switch between Plate and Pin contours. Snap vertices to 0.01, 0.1, 0.5, 1, or 5 mm or type values. Selection highlights the outgoing edge. Insert a midpoint to split it. Unlock adjacent edges before deleting a vertex. The graphical editor keeps 30 undo steps. Direct JSON changes clear history.

For extrude and revolve use `"dimensions":[{"edge":1,"dx":36,"dy":0}]`. Edges are one-based and the last returns to the first point. Signed dx and dy correspond to radius and height changes in a revolution. Lock dy to zero for horizontal and dx for vertical. Edits preserve the start and propagate along adjacent locks in the same direction. Conflicting closed loops fail.

Allow one dimension record per edge with either or both axes locked. Update `points` alongside manual JSON edits. The backend verifies differences within 0.0000001 mm and rejects zero-length, backtracking, overlapping, crossing, and degenerate contours. `assembly.json` retains dimensions and native scripts use solved points.

`angle` locks direction counterclockwise from positive horizontal within ±360°. `{"edge":2,"angle":90,"radius":3}` directs edge 2 upward with a tangent R3 arc at vertex 2. Angle edits preserve length. Dragging a locked endpoint moves the whole edge. Revolve R and Z map to X and Y. Manual coordinates must agree.

Radius accepts 0.01–1000 mm. Enter 0 in the panel to remove it. Dashed lines show the original untrimmed contour used by dimensions and angles. Rebuild derives two tangent points and an arc midpoint for native three-point arcs. Collinear corners, exhausted edges, and intersections with the trim triangle fail conservatively. Only tangent rounds between straight edges are supported.

#### Coaxial, distance, and contact mates

For a child with `parent` replace Pin's `at`, `turn`, and optional `tilt` with this mate. Keep the parent and features.

```json
{"mate":{"axes":[3,1],"plane":"bottom","distance":0,"angle":45}}
```

- `axes` lists one-based parent and child feature numbers. This uses plate hole 3 and pin revolution 1. Supported cylinder, revolve, and fastener axes require a surviving cylindrical STEP face. Omit axes to align local XY origins.
- `plane` uses STEP Z bounds. `bottom` and `top` align corresponding faces. `above` places child bottom on parent top and `below` does the reverse. `distance` offsets along parent +Z within ±1000 mm. `angle` rotates about Z within ±360°. `relative` gives solved placement and `pose` the world transform. Removing a mate resets relative placement with undo.
- Explicit `"contact":true` requires above or below, zero distance, and zero planned clearance. Preserve actual design requirements. Check up to 256 opposing horizontal face pairs. Separation above 0.000001 mm or area at most 0.000001 mm² yields `no_contact` and blocks saving. Point or line contact is insufficient. Verify forces, finish, tolerances, and fit separately.
- In an isolated zero-clearance test use above and contact. A 6 mm pin over a 6.4 mm hole should yield `no_contact`. Reduce the hole to 4 mm for about 15.708 mm² contact.

#### Fasteners, fit, and process checks

- `solid_example` indices 1 and 2 cover an M3 nut and brass standoff. Each purchased item has one `fastener` feature. Socket screws, nuts, and washers support M2, M2.5, M3, M4, M5, and M6. Screw lengths are 6, 8, 10, 12, 16, or 20 mm. The simplified standoff is M3 × 10. `hardware-bom.json` groups purchased items by specification without individual fabrication files. Verify supplier dimensions, engagement, and access.
- `mate.fit` requires a coaxial datum, `source`, and paired mm bounds for `bore`, `shaft`, and `required`. The interval from minimum bore minus maximum shaft through maximum bore minus minimum shaft must fit inside required clearance. STEP checks complete axially overlapping cylindrical faces in parent coordinates. Ambiguity, out-of-range diameters, or out-of-range clearance block saving.
- `drawings:true` adds four-view PDF drafts for custom parts. Check missing or overlapping dimensions and tolerances. Set `process` to `{"kind":"print","angle":45}`, `{"kind":"cnc","radius":1.5,"wall":1.5,"ratio":5}`, or `{"kind":"sheet","thickness":4}`. Local +Z governs print overhang and three-axis tool access. Sheet thickness and unfolding use copies. `screened` means no finding in that limited check. Inspect `review` and `unverified` separately from assembly approval.

#### Rotational and linear motion

Load the swing-arm example, `{"action":"solid_example","index":3}`, and send its plan to `solid`. Adjust motion in the multi-axis view.

```json
{"motion":{"part":"Arm","pivot":[0,0,0],"axis":[0,-1,0],"angle":90,"travel":[0,0,0],"steps":12}}
```

- Select a part positioned by `at`. Its descendants move with it as a rigid group. Keep a stationary part or reference PCB for a single moving group. Initial checks still cover contact, fit, clearance, and overlap.
- Use world coordinates. `pivot` lies on the axis, `axis` is nonzero, `angle` gives total rotation, and `travel` gives total translation. Apply right-hand rotation before translation. Scale both by `i / steps` including endpoints. For pure translation use zero angle and a nonzero axis. Limits are ±360°, ±1000 per coordinate or vector component, and 2–48 steps. Moving parts times fixed parts times (steps + 1) must fit 240. PCBA counts as one fixed part and the shells add two.
- `motion.frames` sorts by progress t from 0 to 1. `step` indexes the array. Each frame lists the worst pair, affected count, clearance requirement, measured gap, and overlap. Select red positions to inspect. Any failure blocks proposals. Without `adaptive`, even sampling can miss collisions between frames.
- The example clears both endpoints but overlaps by about 100.531 mm³ at 45°. Move Stop to `[30,7,30]` for 13 clear samples. The interactive view follows progress. Snapshots, static tables, and saved STEP retain the initial pose. `assembly.json` stores motion parameters and `review.json` stores samples.

#### Adaptive sweeps and joint limits

Choose a joint, enter limits, and enable adaptive checking. New panel motions default to adaptive. Earlier plans and the arm fixture preserve their original sampling.

```json
{"motion":{"part":"Arm","pivot":[0,0,0],"axis":[0,-1,0],"angle":90,"travel":[0,0,0],"steps":2,"joint":{"kind":"hinge","limits":[0,90]},"adaptive":true}}
```

- Without `joint` combine rotation and translation. A `hinge` requires zero travel. A `slider` requires zero angle and axial travel. Lower and upper limits must include zero and the endpoint. For a 3 mm reverse move use `"axis":[0,0,1],"travel":[0,0,-3],"angle":0,"joint":{"kind":"slider","limits":[-4,0]}`. Confirm physical limits independently.
- Following [Backplane assembly guidance](https://github.com/BackplaneWorks/Backplane/blob/c75b2338249b4c5ab4d6f260b6502b397d153c9b/deploy/skills/mechanical-cad/references/assembly.md), retain the initial pose and report coverage. For each interval, bound travel by translation length plus absolute angle in radians times the greatest moving bounding-box corner distance to the axis. Subtract this bound from the sum of endpoint clearance margins and halve the result for a lower bound on margin.
- A bound above 0.00001 mm needs no extra sample. Otherwise inspect the midpoint. With one failing endpoint, subdivide until the travel bound is at most 0.01 mm or resources run out. Preserve failures at both ends. Limits are 12 subdivision levels and 240 pair checks per motion. Reported overlaps describe sampled positions only.
- `motion.sweep` records `added` samples, pair `checks`, `covered` intervals, and `blocked` intervals. `unresolved` includes progress ranges and reasons `budget` or `depth`. Failures and unresolved intervals prevent saving. Only a fully covered sweep reports `marginBound`. STEP accuracy and rigid-body assumptions apply. Dynamics, forces, and deformation require separate analysis.
- Move Stop to `[22,7,9]` with the example motion. Uniform 0°, 45°, and 90° samples clear. Adaptive checking should detect interference at 22.5°. Move to `[30,7,30]` for a clear sweep. Test a slider exactly at clearance and budget exhaustion with `cargo test -p airoom-plugin-hardware --lib solid_sweep -- --ignored`.

#### Linked motion groups

Load the ratio or slider-crank fixture with `solid_example` index 4 or 5. Rebuild and select samples for group angles and axis-point displacement ΔXYZ.

- Define one limited driving hinge in world coordinates with zero translation. Add directly driven mechanisms to `motion.drives`. Driver, follower, rod, and slider must be distinct `at` parts in disjoint subtrees. Their descendants follow each rigid group.
- `gear` represents an external parallel-axis ratio. `teeth` gives positive driver and follower tooth counts. The follower axis through `pivot` points in the driver direction. Multiply driver angle by the negative driver-to-follower ratio. `limits` must include zero and the endpoint within one revolution. The two example arms move 180° and −90° and intersect at 45° driver rotation. Change Follower initial Z rotation from 202.5° to 0° and recheck.
- `crank` starts fully extended along `direction` perpendicular to the driving axis. `radius`, rod hole spacing `length`, and their positive difference must each reach 0.001 mm. Maximum length is 1000 mm. Slider limits use mm and negative retraction. Beyond a half-turn, check the full 2 × radius retraction. At radius 10 mm and length 24 mm, 90° rotation gives about 12.183 mm retraction.
- Motion parameters leave physical holes unchanged. Review initial axes, pins, and guides. Check tooth engagement, bearings, backlash, loads, and drive capacity separately.

Use the appropriate `drives` element for each example.

```json
{"kind":"gear","part":"Follower","pivot":[28,0,0],"teeth":[20,40],"limits":[-90,0]}
```

```json
{"kind":"crank","rod":"Rod","slider":"Slider","direction":[1,0,0],"radius":10,"length":24,"limits":[-20,0]}
```

`motion.groups` lists members and initial axis datums. `frames[].outputs` gives relative angle and axis displacement. Each pair between groups or between moving and stationary parts is tested once per frame. Initial frame count times pairs per frame cannot exceed 240. Adaptive checks sum both speed bounds. For crank radius r, length L, and absolute angular speed ω in radians per normalized progress, rod start speed is bounded by rω, rod angular speed by rω/L, and slider speed by 2rω.

#### Fixed cables and cut length

Load the cable and slider example with `solid_example` index 9 or merge these fields into a plan containing mechanical parts.

```json
{
  "cables": [{
    "points": [[13,-12,3],[13,20,3],[38,20,3],[38,20,18]],
    "diameter": 3, "radius": 6, "minRadius": 5,
    "allowance": 10, "available": 80
  }]
}
```

- Allow up to four fixed round cables with 2–12 assembly points each and ±1000 mm per axis. Endpoints are flat cut centers. Intermediate points are intersections of extended straight runs. Use +X right, −Y down, +Z up. Link dimensions and coordinates such as `points.0.2` to global parameters. Formula indices start at 0 and panel labels at P1.
- Tangent arcs of angle θ radians add Rθ and trim R tan(θ/2) from each adjoining run. Keep at least 0.01 mm straight after both trims. Remove duplicate, collinear, and reversing points. Turns support 0.01°–179.99°. Move points to accommodate bends while preserving the cable's minimum radius.

| Field | Range in mm | Meaning |
| --- | --- | --- |
| `diameter` | 0.1–100 | Insulated outer diameter |
| `radius` | 0.01–1000 | Centerline bend radius, greater than half the diameter at bends |
| `minRadius` | 0.01–1000 | Cable specification converted to centerline radius, checked only on bends |
| `allowance` | 0–10000 | Total extra cut length at both ends, excluded from geometry |
| `available` | 0–50000 | Optional available length per cable. Omission leaves spare length unknown |

Results in `cables[]` follow input order. `length` equals `straight` plus `arcLength`. `required` adds `allowance` and `spare` subtracts required from available. Insufficient radius or length blocks saving. Verify actual cable limits and termination allowances.

Following [Backplane assembly review](https://github.com/BackplaneWorks/Backplane/blob/5670bc1dc2b1358d3552ac81504619eb2f25bbbe/deploy/skills/mechanical-cad/references/assembly.md), cables act as fixed obstacles during static, motion, and removal checks. Open CASCADE sweeps a round section, checks self-intersection, and reads each STEP back for volume and bounds. Clearance checks include other cables, mechanical parts, shells, and PCBA with thickness correction. Failed or unresolved checks block saving. Each cable increases the checks per position under the shared motion budget.

1. Rebuild. The 40 mm slider clears the start, midpoint, and end. Adaptive checking should detect a collision at 10 mm and block saving.
2. Set P1–P3 Z to 10 mm and leave P4 unchanged. Expect about 59.8496 mm installed and 69.8496 mm cut length. Set availability to 65 mm and minimum radius to 7 mm for both findings.
3. Restore 80 mm and 5 mm, rebuild, and approve. Inspect `cable1.step`, `assembly.json`, and `review.json`. `assembly.step` contains mechanical parts only. Run `cargo test -p airoom-plugin-hardware --lib solid_cable -- --ignored`.

Cables stay fixed in assembly coordinates. Check flexible motion, sag, unmodeled terminals, and fatigue separately. System mass uses `gramsPerMeter` for installed length. Without adaptive checking, results apply to samples only.

#### Removal and reverse insertion

Add and reorder steps in the assembly path view or add this plan field.

```json
{"removal":[{"part":"Slider","direction":"+Z"},{"part":"Rod","direction":"+Z"}]}
```

1. Move one part per step from the initial assembly along a world ±X, ±Y, or ±Z direction. Other parts including descendants stay in place. List each part at most once and retain a fixed part, cable, or PCB. Cables, reference PCB, and shells stay fixed.
2. The computed distance carries the trailing edge beyond all remaining solids with clearance. Steps share 240 adaptive pair checks independently of operating motion. Select a step to inspect its 3D path. Removed parts hide in the interactive view. Snapshots and files retain initial positions.
3. `removal.steps` reports direction, distance, removed parts, and sweeps. Collision, insufficient clearance, or an unresolved interval stops review and blocks saving. `skipped` counts later steps. After complete success `insertion` gives the reverse order. Check static assembly, model coverage, and operating motion independently.
4. The crank fixture clears when lifting Slider then Rod. In reverse the rod strikes the slider. Pins are omitted. Verify threaded removal, flexible cables, hand clearance, and tool access separately.

#### Combined PCB, enclosure, and part preview

Enable the current PCB and loaded components, add the suggested enclosure, and rebuild. For an existing case copy the static `mechanical` plan into `plan.enclosure`. Use the same PCB revision and omit enclosure probes, plugs, and timelines. Tray and Lid are reserved names. The base, lid, and PCBA may touch each other and are checked for overlap. Planned mechanical parts must meet clearance against all three. `assembly.json` retains parameters. Export case manufacturing files separately from the enclosure panel.

Orbit by dragging, zoom with the wheel, and select by solid or name. Use names for transparent shells. With no motion, separate along Z. The motion slider selects a sample index and evaluates t for the pose and worst pair. Interaction preserves approval and initial positions. Combined STEP meshes share 2 MiB. If reference meshes fail or exceed the limit, inspect available parts and snapshots. Use STEP snapshots and numerical results when mechanical meshes exceed the limit or WebGL is unavailable. Agent responses and `review.json` omit interactive meshes.

## Acceptance and rollback

Run [standard and runtime tests](hardware-audit.md#installation-and-verification). Exercise both languages, rejected saves, stale inputs, and legacy designs without new fields. Rebuild expired proposals from the selected source. Preserve new independent directories during rollback and restore matching desktop, server, and MCP builds. Older versions may lack support for new fields.
