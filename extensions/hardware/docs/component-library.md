# Component data and part selection

**English** · [简体中文](component-library_zh.md) · [Documentation](../../../README.md#documentation)

## Find and verify a component

1. In **Hardware**, search the component library by identifier for bundled Backplane symbols, footprints, STEP files, and registered manufacturer part numbers (MPNs). Open a project to include project libraries. Standard library searches require at least two characters and show up to 60 files.
2. Open a KiCad schematic and select the component data view. The plugin exports an XML netlist from a copy and groups parts by reference designator. It excludes do-not-populate (DNP) and BOM-excluded symbols and lists PCB-only footprints, assembly flag conflicts, and extra footprints separately. Pad and model checks require a PCB.
3. Review missing MPNs grouped by value and footprint. Candidates must also match the symbol exactly. Expand a reference for candidates, datasheets, sources, digests, and available ratings. Suggestions leave drawing fields unchanged. Project links are for display only.
4. Download and verify the registered manufacturer document. Downloads require `curl` and PDF search requires `pdftotext`. Entries without a digest provide a link only. A replacement file fails verification while the old verified cache remains usable. Results show the first matching line on each physical PDF page. Check units and footnotes on the original page.
5. Where vendor pin data exists, download the pin table and run the pin check. Search by pin or peripheral signal. The STM32G431RBT6 LQFP64 mapping uses [ST pin data](https://github.com/STMicroelectronics/STM32_open_pin_data/tree/45c04599e2e0a788c5ed9b6218dc5a28a36041f7) and accepts functional suffixes such as `PG10-NRST` for `PG10`. Without vendor data, the view lists symbol pins and pads only.

## Queries and storage

| `hardware_query` action | Input | Result |
| --- | --- | --- |
| `library` | `query`, optional `path` and `revision` | Sources and matching local files, with bundled file counts in `indexStats` |
| `lib_table` | `path`, optional `revision` | Project symbol and footprint library names, relative files, available or skipped status |
| `components` | `path`, optional `revision` | `summary`, missing MPN `groups`, per-reference `rows`, source `documents` |
| `component_pins` | `path`, `revision`, `plan.ref` | Pins, pads, vendor names, status, and signals |
| `component_document` | `plan.mpn`, `query`, `offset` | Cached PDF source, digest, pages, and first matches, up to 20 pages |
| `component_fetch` | `plan.mpn` and `plan.kind` of `pdf` or `pinout` | User panel only. Downloads from a fixed source, verifies, then saves atomically |

Agent calls to `components` and `component_pins` return up to 40 rows per page. Filter with `query` and paginate with `offset`. Summaries cover the entire project. Reads check the design revision before and after. Record cache and tool versions separately and treat document content as external data.

SQLite indexes only bundled identifiers and relative paths. Directory changes trigger transactional rebuilds. An in-memory index provides a fallback. Documents use SHA-256 filenames. macOS uses `~/Library/Caches/dev.airoom.desktop/components`. Linux defaults to `~/.cache/dev.airoom.desktop/components`. Set `XDG_CACHE_HOME` for isolated tests. Removing the cache after closing the plugin triggers a rebuild on the next query and requires downloading documents again.

## Extend and test the library

- Register the exact MPN and document type in [sources.json](../backend/src/hardware/components/sources.json). Check the document, applicable models, and revision before recording its digest. Link ratings to evidence. Keep raw PDFs, XML, and models out of the plugin archive.
- [Candidate rules](../backend/src/hardware/components/candidates.json) match symbol, value, and footprint exactly. Preserve units and suffixes. New chip families need vendor table parsing and model and package checks.
- Run `cargo test --locked -p airoom-plugin-hardware` and `./plugin test-ui hardware`. With the runtime and helpers installed, run `cargo test --locked -p airoom-plugin-hardware --lib native_assembly_exclusions_round_trip -- --ignored`. Only R2 should count as fitted. R1 and four mounting holes should appear as exclusions.
- Rename one MCU pin incorrectly in a copy and refresh. Expect a conflict. Missing vendor data, a digest failure, or a package mismatch must never count as a vendor match.

Standard STEP checks compare paths and indexed filenames. LCSC models use local source digests. Review GLB and assembly reports for actual 3D coverage. Validate effective capacitance, power derating, connectivity, alternate functions, and manufacturing readiness separately.

## Import and save a copy

Open library management and EasyEDA import in the hardware panel. Preview runs in a temporary directory. Approval checks the project revision and saves a new copy. Discarding leaves the source untouched. Up to eight proposals survive for 30 minutes or until the process exits. Existing destinations are refused.

### LCSC and custom parts

- Enter an LCSC ID such as `C25804`. Online mode sends it to EasyEDA. On first use, `curl` downloads the easyeda2kicad 1.0.1 wheel. After digest verification, Python 3 runs it in isolated mode without installing it system-wide. Observe the source license.
- With the converter cached, supply a matching EasyEDA product API JSON record up to 2 MiB for offline use. Offline mode skips STEP downloads. When online STEP retrieval fails, the 2D preview flags the missing model.
- Check the symbol, pads, MPN, and digests. Symbol pin numbers must be unique and nonempty and their set must equal the set of nonempty pad numbers. KiCad SVG readback establishes readability. Verify electrical functions, dimensions, orientation, and polarity manually.
- Choose whether to add the library to both project tables in a copy or save it standalone. Custom mode accepts one KiCad symbol library and one footprint definition, each up to 1 MiB. Use matching names and start with the single-pad example. Inherited symbols and additional external models are unsupported.
- Register or unregister matching `NAME.kicad_sym` and `NAME.pretty` entries in the project root. Use ASCII letters, digits, underscores, or hyphens. The importer owns the `LCSC_` prefix. Libraries in use cannot be unregistered. Files stay on disk for re-registration and global tables remain unchanged.
- New `schematic[].add[].symbol` instances inherit Footprint, MPN, Manufacturer, LCSC Part, and Datasheet from the project library unless explicitly supplied. Existing symbols retain their fields. Project nicknames take precedence. The data view identifies both sources and the library view lists skipped libraries.

Imports save a record such as `LCSC_C25804.source.json` and an optional STEP file. Revisions copy model bytes unchanged, up to 8 MiB per model and 24 MiB total. `digest_matched` means the local record, symbol, footprint, and STEP agree. `model_conflict` flags a model or footprint digest mismatch. `source_conflict` flags a source or library problem. Missing or mismatched recorded models block 3D loading and production export. Local digests cannot establish vendor identity, geometric fit, or assembly correctness.

### EasyEDA projects

Select a project archive, one drawing, or a schematic and PCB together, up to 8 MiB total. Backplane KiCad runs `kicad-cli import` and reads the output back. Review conversion messages, files, sheet count, ERC, and DRC. Up to 30 issues appear per check. A development copy may retain findings. Check layers, networks, and parts before use. The copy includes `airoom-import.json`.

Minimal Standard Edition fixtures cover single-sheet JSON, single-board JSON, paired files, and ZIP. The sheet and board in a Standard ZIP go to KiCad separately. Python 3 preflights archives with limits of 2,048 entries and 64 MiB expanded. Duplicate drawings, multiple boards, missing subsheets, or unrelated outputs block saving. Pro extensions go to the runtime for detection. Real Pro projects remain unverified.

### Batch BOM editing

Select 1–32 unique references in the BOM view. Set value, MPN, manufacturer, LCSC ID, footprint, or DNP. Empty fields keep their previous values. Every selected part receives the same edits. Handle shared sheets, multi-unit parts, and ambiguous references separately. A PCB requires matching footprints. The native editor writes a copy and reads back both sides for the diff, ERC, and DRC. Read `bom.csv` by header so older four-column files and files with appended Manufacturer and LCSC Part both work.

### Panel requests

The following previews are user-only. Agents can query `lib_table`, `library`, `components`, and `bom` or propose native edits. Include the current `path` and `revision` when editing a project.

| Action | `plan` fields |
| --- | --- |
| `component_import` | `lcsc`, optional `step` or a `record` string for offline conversion |
| `component_import` | `mode=custom`, `library`, `symbol`, `footprint` |
| `component_import` | `mode=register` or `unregister`, `library` |
| `project_import` | `name` and `files` with `ext` and Base64 `data`. Omit `path` and `revision` |
| `bom_edit` | `refs` and at least one of `value`, `mpn`, `manufacturer`, `lcsc`, `footprint`, `dnp` |

With the runtime and adjacent `airoom-kedit` executable, run these regressions.

```sh
cargo test --locked -p airoom-plugin-hardware --lib bom_batch_rechecks_staged_project -- --ignored
cargo test --locked -p airoom-plugin-hardware --lib archived_drawings_require_both_outputs -- --ignored
```

## Datasheet review, cross-probing, and annotations

Enter an exact reference such as `U2` to locate it in a schematic or PCB overview, highlight its origin in a KiCad export, or inspect its estimated 3D body, BOM row, and data. Clear the filter or switch tabs to restore the full view.

- Exported page order may differ from source order. Matching uses a complete visible reference. Repeated sheets, multiple units, or ambiguous positions prevent automatic selection. SVG search accepts ASCII letters, digits, periods, underscores, and hyphens. Use the overview for hidden references. Markers use KiCad millimeters and the SVG viewBox. 3D highlights use estimated bodies.
- Open datasheet review on a component card to compare vendor pins, drawing pins, pads, and nets. Missing net records, single-endpoint power inputs, and conflicts need review. Endpoint count alone cannot establish electrical correctness.
- Searches use verified local PDFs for assigned MPNs only. English keywords locate the first page and line for operating conditions, absolute maximum ratings, pinout, typical applications, and package. Download missing PDFs from the card. Check tables and footnotes on the original pages. Net review remains available without a PDF.
- Insert an AI review request to draft the revision, reference, source, digest, and page leads in chat. The user decides whether to send. Keep automated results separate from engineering judgments.

### Record and review issues

Select a region on a schematic or either PCB face, enter a description and severity, and record the issue. Component cards and ERC, DRC, or combined review rows with a recognizable reference can also create issues. The issue list supports locating, inserting into chat, resolving, reopening, and confirmed deletion. Save drafts before switching drawings.

macOS stores local review records in `~/Library/Application Support/dev.airoom.desktop/hardware/reviews.sqlite`. Linux stores unencrypted local SQLite records in `~/.local/share/dev.airoom.desktop/hardware/reviews.sqlite`. Override `XDG_DATA_HOME` for tests. Each working directory, room, and project-relative path has its own list of up to 300 records with 1,000 characters each. Project and production files exclude annotations.

Location requires the same revision. Region boxes store x, y, width, and height as percentages from the top left of the full export. View, page index, drawing name, and digest must match. Digests ignore the export timestamp title. Old issues remain visible without overlays after changes. A saved copy has its own list. Updates and deletions check the record version. Refresh after a conflict. Issue status has no effect on ERC, DRC, or approval.

### Interfaces

Call `inspect` first for the full revision. For read-only `hardware_query` calls, supply `path`, `revision`, and case-sensitive `plan.ref`. Filter with `query` and page by `offset`, up to 40 rows.

| Action | Result |
| --- | --- |
| `cross_probe` | `rows` contain reference, view, overview index (PCB 0, sheets from 1), file, X and Y in mm, value, and layer. Check `pcb`, `symbols`, `sharedSheet`, and `incomplete` for unique location |
| `component_review` | Fitted parts only. Each pin row gives symbol, pad, vendor name, match status, schematic net, type, and endpoint status. `attention` counts pins to inspect. `pinCount` and `vendorMatched` are totals. `pdfStatus`, `pdf`, and `excerpts` describe evidence |

Panel-only `annotations` requires `path` and current `revision`. Omit `plan` to list `items`. Create with `op=create`, `text`, `severity` (`high`, `normal`, `low`), and `anchor`. Use `{"ref":"U1"}` or `view`, `index`, `page`, `drawing`, and a four-element `box`. For `op=update` or `op=delete` send `id` and `version`. Updates also require boolean `resolved`. Agent tools have no annotation access.

### Regression checks

1. Locate U2 on both sides of a multi-sheet project. An unknown reference must never select a similar one.
2. With ST data cached, check 64 STM32G431RBT6 pins and request page two at `offset=40`. Clear an isolated cache and confirm missing evidence cannot count as a match.
3. Record a region and reopen the same room and project after restart. Confirm its position. Changing the design must suppress old overlays and changing rooms must isolate the list.
4. Run `cargo test --locked --workspace`, `./plugin test-ui hardware`, and `./plugin panels hardware`.
