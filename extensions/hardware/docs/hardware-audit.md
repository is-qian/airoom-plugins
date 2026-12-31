# Hardware design and review

**English** · [简体中文](hardware-audit_zh.md) · [Documentation](../../../README.md#documentation)

[Components and pin checks](component-library.md) · [Engineering and acceptance](hardware-engineering.md) · [KiCad projects](kicad-integration.md) · [Agent handoff (Chinese)](../skills/hardware-design.md) · [Mechanical parameters (Chinese)](../skills/mechanical-design.md)

Chat and the hardware panel share the [Rust service](../backend/src/hardware/mod.rs). Select the worktree and project-relative path. A revision identifies the input files by digest. Review `contextId` binds the room, path, revision, tool versions, available manufacturing batch, and electrical and firmware inputs. Verify the project, worktree, and action too. Native KiCad files remain the deliverable. Users review proposals and save copies to new directories.

[Install and test](#installation-and-verification) · [Review a batch](#combined-review-and-manufacturing-batches) · [Check firmware](#stm32cubemx-pin-consistency) · [Budget power](#power-tree-and-load-budget) · [Check copper](#pcb-voltage-drop-and-current-density) · [Select a fabricator](#fabricator-presets)

## BMAD assignments

The architect and the task form share the enabled plugin’s [stage catalog](../bmad.json). Select the stages needed for hardware architecture, component selection, mechanical design, PCBA development, simulation, PCB layout, power and signal integrity, assembly checks, firmware pins, manufacturing or hardware review.

For an enclosure on an existing board, select mechanical design and add an assembly check if needed. If the board also changes, put mechanical constraints before layout and check the revised assembly after Build. A review can include assembly checks without adding a design stage.

To query the board, link the project and allow queries during plugin stages. Select required checks separately and supply the corresponding inputs for Assembly, Simulation or CubeMX. Plugin stages are read-only. Saving copies and operating devices require separate approval.

## Quick acceptance checks

1. Search for `R_0805` in an empty project. Preview the four-layer example and reject it. Check that the directory stays unchanged. Preview again, approve, inspect the drawings, and separately preview and save the production package.
2. Open the combined review on a complete project. Enable automatic rechecks and edit a sibling symbol library in a test copy. The visible panel polls about every five seconds. Only complete ERC and DRC runs support issue ID comparison. Changed component UUIDs can make an issue ID disappear.
3. Select a reference in the component check and switch between schematic and PCB. A drawing selection inserted into chat uses image percentages. Routing requires board coordinates.
4. Preview two value edits, add an optional note, approve the copy, and read back the new netlist and BOM. Branch again from the earlier version. Agents with worktree access can read notes via `history`. Keep sensitive data out of notes and treat them as editable project data.
5. In the mechanical view, edit corner radii, ribs, shared screws, and top access. An oversized plug should block saving. After correcting all conflicts, inspect `interference.json` and both SolidCraft reports.

## Combined review and manufacturing batches

Filter by severity (errors, warnings, unverified items, waivers) and source. Clear filters to see all rows. Insert any row into a draft or locate and annotate a reliable reference. Automatic results, annotations, and engineering judgments remain separate. Review is read-only and leaves production approval rules unchanged.

- **Design checks** use KiCad ERC and DRC, including schematic parity. Compare IDs only across two complete runs.
- **Placement and sourcing** read adjacent `placement.csv` and `<project>.factory.json`. Missing inputs leave the corresponding checks skipped. Combined review never selects a fabricator automatically. Missing MPNs, documents, and pin or pad discrepancies count by finding, so one part can contribute several rows.
- **Copper and layers** compare a fresh Gerber export with the current netlist and independently check `.gbr` and `.drl` files in the PCB's sibling `fab/` directory. Copper, mask, paste, silkscreen, and outline comparisons ignore KiCad timestamp lines. Missing, extra, or changed layers need inspection. Exporter versions can also change file contents.
- **Drills** compare file function, plating, layer span, diameter, and center or unordered slot endpoints. Duplicate cuts matter. Tool IDs, order, and slot direction do not. Supported KiCad files use `TF.FileFunction`, absolute decimal metric coordinates, G85, or straight milled slots. Rounding to nanometers is for comparison only. Incremental coordinates, ambiguous units, unknown commands, and parser errors leave the check unverified. A batch supports 100,000 cuts with up to 200 detailed differences and an omitted count.
- **Locations** use one-based file lines and original drill coordinates in mm. Missing cuts refer to the fresh export and additions to saved files. Moving one hole usually produces both rows. Check the coordinates, tool diameter, and revision and export the entire batch again.
- **Freshness** uses separate `revision` and `batchRevision` values. A new or edited batch invalidates the visible report without changing the design revision. Automatic mode reruns review after a change.

Agents call `hardware_query` with `action=review`. Check both revisions and `contextId` on each page. `summary` covers all results, `checks` describes coverage, and `rows` starts with source and severity. Filter with `query` and paginate with `offset`. See `g431` for pad distances, `drills` for differences and omitted counts, `gerbers` for layer totals, and the separate `batch` action for saved file digests.

### STM32G431 circuit screening

For confirmed STM32G431R LQFP64 parts, expand the MCU reference. The checks follow [ST DS12589 Rev 6, pages 19, 46, 68, 116–117](https://www.st.com/resource/en/datasheet/stm32g431r6.pdf#page=68). Select a candidate to locate it or insert a review request into a draft.

1. KiCad XML package pin numbers identify VDD, VSS, VDDA, VSSA, VBAT, and VREF+. Supply-to-return shorts and missing external connections are errors. Confirm split nets and names against the power design. No voltage measurement occurs.
2. Count fitted standard two-terminal capacitors across VDD and VSS. Screen for four 100 nF parts and one 4.7 µF part per supported MCU. Check ownership, effective capacitance, derating, and analog decoupling separately. Custom symbols and unparsed values can reduce counts.
3. On a PCB, inspect the planar pad-center distance from each VDD pin to its nearest same-net 100 nF candidate and the mounting side. Repeated candidates and unverifiable pads need review. The distance excludes routing detours, vias, and returns. No unconfirmed limit is imposed.
4. Check for 100 nF from PG10/NRST to return and direct or resistive bias on PB8/BOOT0. Verify reset mode, supervisor, bias values, and option bytes. Other packages require their own pin maps.

### USB-C power and external clocks

Expand the connector and MCU references. This screen covers passive sinks and directly connected HSE sources.

- `review.usbC` checks A9/B9 and A12/B12 on `USB_C_Receptacle_PowerOnly_6P` for pair connectivity and fitted external endpoints. Tied VBUS and ground, shared CC1/CC2, or CC tied to either rail are errors. Other receptacle symbols need review.
- [ST AN5225, page 10, table 6](https://www.st.com/resource/en/application_note/an5225-usb-typec-and-power-delivery-technology-stmicroelectronics.pdf#page=10) supplies the passive sink model. A5 and B5 each need a separate nominal 5.1 kΩ pull-down to receptacle ground. Fitted two-terminal R and R_Small values can use 5K1, 5.1k, or 5100 Ω. A differing single value warns. Missing, multiple, unknown, or additional connections require a role check. Limits are 32 connectors and 32 parts per CC line. Verify tolerance, current, negotiation, data, and fit independently.
- `review.g431[].clocks` checks PF0 and PF1 against [ST DS12589, pages 46, 98, 100–101](https://www.st.com/resource/en/datasheet/stm32g431r6.pdf#page=98). Direct ASE-xxxMHz output goes to PF0. Check supply and enable nets. For HSE bypass, frequencies above 26 through 48 MHz need voltage-range confirmation. Higher frequencies warn. Check enable control unless tied to supply.
- Direct two-terminal Crystal and Crystal_Small symbols use a 4–48 MHz screen and ground capacitor candidates at both ends. No candidate implies no conclusion about clock requirements. Check series resistance, integrated capacitors, parasitics, startup, firmware, waveform, and voltage separately. Limits are eight candidates per MCU and eight capacitors per end.

### MOSFET drive and protection

Verify G, S, D, nets, and resistance branches before entering voltage intervals and tolerances. Power, I²C, and MOSFET inputs share recalculate and clear controls. Reconfirm inputs after schematic changes. Agents key `plan.mosfet` by exact reference and check `mosfet.devices`, `mosfetRevision`, `powerRevision`, and `contextId`.

Example low-side N-channel switch. Confirm all assumptions against the device, driver, and operating conditions.

```json
{
  "mosfet": {
    "Q1": {
      "gateOnV": [2.9, 3.4], "gateOffV": [0, 0.15],
      "driveV": 2.5, "offV": 0.35,
      "vgsMinV": -8, "vgsMaxV": 8,
      "leakageUa": 2, "tolerancePct": 5
    }
  }
}
```

- Enter actual gate-to-ground intervals including driver and divider losses. Recognized ground is 0 V. Other recognized rails use `plan.power` voltage and deviation. Unknown source voltage suppresses VGS. Independent extremes give `[VGmin − VSmax, VGmax − VSmin]`, which can be conservative for tracking supplies.
- Compare signed VGS in both states with negative and positive ratings. Drive is VGS for N-channel and −VGS for P-channel. Compare minimum on-drive with `driveV` and maximum residual off-drive with `offV`. Use the drive that guarantees on-resistance at the intended load and temperature. Threshold voltage alone is insufficient. See [TI on gate drive](https://www.ti.com/document-viewer/lit/html/SSZTB57/GUID-27DBFF08-EA24-4E58-9671-1C64CA071828).
- High-impedance drive uses worst turn-on leakage in µA and maximum equivalent parallel gate-source bias resistance. With 47 kΩ ±5%, 2 µA gives 0.0987 V and 10 µA gives 0.4935 V, above the example 0.35 V limit. Other bias rails, unknown values, or zero-ohm shorts suppress this estimate. Check leakage direction, internal pulls, and transients.
- Verify gate-source Zener polarity and flyback diode orientation across a directly connected inductor for low-side N or high-side P switches. Check alternate protection when the direct path is absent. [TI SLYY168, page 56](https://www.ti.com/lit/eb/slyy168/slyy168.pdf#page=56) illustrates the topology. Independently assess clamp voltage, pulse energy, switching losses, dead time, heat, and waveforms.
- Supported fitted three-pin symbols include Q_NMOS, Q_PMOS, G/S/D permutations, 2N7000, 2N7002, BSS138, BSS84, AO3400A, and AO3401A. Pin functions must be unique. Drive candidates are direct or one resistor away. Limits are 32 devices, 32 gate components and eight inductor branches per device, and eight flyback diodes per branch. Invalid inputs, stale references, or exceeded limits fail this check independently.

### STM32CubeMX pin consistency

Select a fitted MCU and choose a local `.ioc` or paste a snapshot. The panel retains model, package, GPIO Signal, and GPIO_Label only. The file limit is 2 MiB and the filtered snapshot limit is 256 KiB. Enter one exact net and expected function per line, such as `TX485=USART2_TX`. Example `review` plan

```json
{
  "firmware": {
    "ref": "U1",
    "ioc": "Mcu.CPN=STM32G431RBT6\nMcu.Package=LQFP64\nPA2.Signal=USART2_TX\nPA3.Signal=USART2_RX",
    "expected": {"TX485":"USART2_TX","RX485":"USART2_RX"}
  }
}
```

1. KiCad netlist functions identify PA0–PK15, including suffixes matching physical pin numbers. Match by MCU and complete net name. Inspect model, package, labels, and physical pins. Duplicates or a missing MCU leave coverage incomplete.
2. Change PA2 to GPIO_Input and expect `ioc.signal`. Missing expected nets and unconfigured functions are errors. Review SWDIO and SWCLK separately. Unspecified functions, disconnected pins, and wildcard models require confirmation.
3. Inspect `firmware.pins` and CubeMX rows. `firmwareRevision` contributes to `contextId`. Rechecks keep the snapshot and budgets for the same design. A changed revision clears old inputs. Reselect an externally changed file. Clearing power and removing firmware are independent.
4. This comparison excludes full multiplexing tables, registers, generated HAL, runtime remapping, and physical signals. Compile and test on hardware.

### I²C pull-ups, voltage domains, and bus load

Enter pull-up voltage and absolute deviation in the power tree. Set bus mode, capacitance, resistor tolerance, and endpoint limits per line. Edits leave the last result visible until recalculation. Reuse inputs only in the same session and design revision.

1. Candidates come from the final net-name segment or fitted pin functions, including `I2C1_SDA` and `SCL2`. Pair names at the same hierarchy level. Alternate-function lists alone cannot establish bus use. No candidates means not applicable. Check unconventional names manually.
2. Combine fitted R and R_Small parts directly connected to one recognized rail. Pull-downs, unknown targets, zero or unknown resistances, and multiple pull-up rails suppress equivalent resistance and rise time. Check missing pulls, ambiguous pairs, endpoint supplies, and mismatched pair modes or rails. Limits are 32 lines, 64 pins per line, and 256 findings.
3. `capPf` is the worst total per line, including traces, devices, cables, and external capacitors. Direct C and C_Small parts to recognized ground establish a lower bound and count only once. Missing or insufficient totals suppress rise time. Use a common conservative `tolerancePct` or leave blank for nominal resistance.
4. Set `highMinV` to the highest required input high and `highMaxV` to the lowest permitted pin maximum. Compare with both rail extremes. Use the weakest guaranteed `sinkMa` at the same `volV`. Verify receiver low thresholds separately. Missing limits remain unverified.
5. The passive RC screen follows [TI SLVA689A, page 3](https://www.ti.com/lit/an/slva689/slva689.pdf#page=3). Modes 100, 400, and 1000 kHz allow 1000, 300, and 120 ns and 400, 400, and 550 pF respectively. With Ω, pF, ns, V, mA, and fractional tolerance t, worst rise time is `0.8473 × R × (1+t) × C / 1000`. Nominal resistance must be at least `1000 × (Vmax−VOL) / (IOL × (1−t))` and at most `1000 × tr_max / (0.8473 × C × (1+t))`. If the bounds cross, changing the resistor alone cannot solve it. `maxPf` applies the stricter timing or mode limit.

Read `i2c.lines` from `review`, then send `plan.i2c` by exact net name with `plan.power`. Verify `revision`, `powerRevision`, `i2cRevision`, and `contextId` on each page.

```json
{
  "power": {"VDD33": {"volts": 3.3, "toleranceV": 0.1}},
  "i2c": {
    "I2C1_SDA": {"modeKhz": 400, "capPf": 200, "tolerancePct": 5, "sinkMa": 3, "volV": 0.4, "highMinV": 2.4, "highMaxV": 3.6},
    "I2C1_SCL": {"modeKhz": 400, "capPf": 200, "tolerancePct": 5, "sinkMa": 3, "volV": 0.4, "highMinV": 2.4, "highMaxV": 3.6}
  }
}
```

With 1.5 kΩ per line to VDD33, expect 266.9 ns. Set SDA to 300 pF for `i2c.rise` or SCL to 3.35 V maximum for `i2c.domain`. Restore and recheck. Budget pull-up current by duty cycle. Verify internal pulls, bus switches, level translation, leakage, pin mux, open-drain configuration, waveforms, and protocol timing separately.

### Operating voltage from cached datasheets

Open datasheet review for an assigned MPN. `component_review.pdfTable` reads a SHA-256-verified PDF by exact part, page, header, row label, column count, and unit. Expand rows for source text. There is no automatic download. Check `pdfStatus` if the template, cache, digest, or reader is unavailable.

- Templates cover ST VDD and VBAT, Diodes VIN, TI VCC, and Abracon VDD. They retain typical values and compare minima and maxima. Conditional VDDA rows and absolute maximum ratings are excluded.
- `matched` means the selected limits agree with the library. `different` indicates a discrepancy. Check `incomplete` and `expected` for missing, duplicate, or unreadable rows. Extraction leaves the library and budget unchanged. Review conditions, footnotes, and the original device.
- In a G431 copy, change J1's R2 from 5.1k to 51k and Y1 from 8 MHz CMOS to 60 MHz CMOS. Expect `usb.value` and `hse.range`. Assigning the 8 MHz ASE MPN below should also produce `hse.part`. Restore and recheck. The original Y1 still requires an MPN.

### Power tree and load budget

Enter nominal voltage, absolute deviation, current limit, and standby, running, and peak currents per rail. Recalculate to replace the previous result. Inputs apply to the current workspace, room, project, session, and revision. Changes affect `powerRevision` and `contextId` and leave KiCad files untouched.

- Fitted KiCad `power_in` and `power_out` pins identify rails after removing recognized returns. Each reference counts once per rail. Supply separate currents for different domains. Include passives, external connections, leakage, and unmarked loads under other loads. Enter three explicit zeros for no load.
- Operating limits match exact MPN, package, and supply pin. Absolute ratings, candidate parts, and net names cannot establish operating voltage. Check `summary` and `rows` for both errors and missing evidence, including competing sources.
- Each mode is independent. Missing loads leave known subtotals and known overloads visible on affected rails and upstream. Power uses nominal voltage times current. Upstream power includes downstream loads, so avoid summing stages. For linear regulators enter only IQ at the input reference. Input current is output current plus IQ. Loss is input minus output power. Compare minimum input minus maximum output with the headroom required at load and temperature.
- Limits are 32 rails and 128 power-related parts. Negative supplies, sequencing, transients, and thermal coupling require separate work. Enable supply-side copper analysis per rail. Confirm real loads, supply conditions, and derating on hardware.

| Exact MPN | Scope | Source |
| --- | --- | --- |
| STM32G431RBT6 | VDD, VBAT, VDDA. Below 2.4 V on VDDA review each analog function | [ST DS12589 Rev 6, table 17](https://www.st.com/resource/en/datasheet/stm32g431r6.pdf#page=71) |
| AP2112K-3.3TRG1 | VIN, fixed output, linear regulation. Use the smaller of the entered limit and 600 mA. Verify conditions outside the 4.3 V input test | [Diodes DS39724, pages 3 and 8](https://www.diodes.com/assets/Datasheets/AP2112.pdf#page=8) |
| SN65HVD230DR, SN65HVD231DR, SN65HVD232DR | Common VCC range only. Verify functional pins separately | [TI SLOS346O, page 6](https://www.ti.com/lit/ds/symlink/sn65hvd230.pdf#page=6) |
| ASE-8.000MHZ-L-C-T | VDD and nominal frequency. Verify the exact part | [Abracon ASE, pages 1–3](https://abracon.com/Oscillators/ASEseries.pdf) |
| MAX3485ESA+ | VCC, no registered file digest | [ADI 19-0333 Rev 2, page 3](https://www.analog.com/media/en/technical-documentation/data-sheets/MAX3483-MAX3491.pdf#page=3) |

Pin `revision` with `inspect`, then read `power.rails`, `devices`, and `sources` through `review`. Compare `component_review` results for `supplyLimits` with physical pins. Use complete net names. This example uses V, mA, and mW. Omitted voltage deviation means nominal. Other missing values stay unknown. Check original documents when digests are missing.

```json
{
  "power": {
    "/Supply/VBUS": {
      "volts": 5, "toleranceV": 0.25, "limitMa": 500,
      "loadsMa": {"U2": [0.08, 0.08, 0.08]}, "extraMa": [0, 0, 0]
    },
    "VDD33": {
      "volts": 3.3, "toleranceV": 0.1, "limitMa": 400, "headroomV": 0.4,
      "loadsMa": {"U1": [1, 55, 100], "U3": [0.6, 25, 60], "U4": [0.1, 10, 50], "Y1": [2, 5, 10]},
      "extraMa": [1, 10, 50]
    }
  }
}
```

On a G431Control copy, expect a 270 mA VDD33 peak, 130 mA remaining, 270.08 mA upstream, and 459.4 mW nominal U2 loss. Y1 has no MPN. Try a 250 mA limit for overload, ±0.35 V for U1/U3/U4 voltage findings, and 3.8 V VBUS for insufficient headroom. Restore the example and remove Y1 current. Both levels should have empty `marginMa` and `powerMw`.

#### DC-DC efficiency and input budget

Confirm input, output, and reference. Candidates require a single common-ground input and output with no competing drivers in `Converter_DCDC` or `Regulator_Switching`. Supply pins must identify IN/VIN, OUT/VOUT, and ground. The service avoids inferring an output past an SW node. Until confirmed, enter total input current manually and review the unresolved relationship.

Enable conversion on the output rail and enter whole-stage efficiency (0.01–100%) per mode, including internal losses over the relevant operating range. For zero load use only no-load input current. Missing no-load data suppresses upstream margin for that mode while other overload checks continue. Verify disabled, idle, and loaded operation separately.

- Inspect `dcdcCandidate` and `drivers`, then add `"dcdc":{"ref":"U5","upstream":"/Supply/VIN12","efficiencyPct":[75,90,88],"noLoadMa":2.5}` to the output entry under `plan.power`. Remove U5 from upstream `loadsMa`. Double counting fails the power check.
- With fractional efficiency η, nominal input current is `Vout × Iout / (Vin × η)` and stage loss is `Vout × Iout × (1/η − 1)`. Check `worstMa` and `marginMa` using maximum output voltage and downstream current and minimum input voltage. Independent extremes across stages can be conservative. Idle loss is Vin times no-load current.
- See [ADI on efficiency and losses](https://www.analog.com/media/en/technical-documentation/data-sheets/ADP2442.pdf#page=31). Stage loss includes external components. Determine chip dissipation separately before estimating junction temperature. Verify voltage range, output capacity, and efficiency curves.

#### LDO temperature and derating

For a matched LDO, enter ambient temperature, board-specific junction-to-ambient resistance θJA, and design junction limit on the output rail. Leave all blank to skip. For example, extend the VDD33 entry with `"thermal":{"ambientC":40,"thetaJa":120,"limitC":115}`. Confirm package, board layout, and cooling conditions using [TI's LDO calculation](https://www.ti.com/lit/ug/ssqu006b/ssqu006b.pdf#page=39) and [thermal resistance guidance](https://www.ti.com/lit/an/slva422a/slva422a.pdf).

1. Unknown or inadequate headroom, missing load, or missing IQ suppresses the temperature estimate. Current checks remain independent.
2. Use highest Vin and lowest Vout. Worst loss in mW is `(Vin − Vout) × Iout_worst + Vin × IQ` for currents in mA. Rise in K is `loss_mW × θJA / 1000`. Add ambient for steady-state junction temperature. Treat the peak as sustained.
3. Divide permitted rise by θJA, subtract quiescent loss from allowable dissipation, and divide by the voltage difference. Use the smallest of the nonnegative thermal limit, part limit, and entered budget. Check `thermal.marginC` even at zero load. Compare electrical `marginMa` and derated `thermal.marginMa` separately.
4. The example gives 553.92 mW worst peak loss, about 106.47 °C and 304.67 mA derated capacity. At 55 °C ambient expect `power.hot`. A preceding U5 converting 12 ± 0.6 V to 5 ± 0.25 V at 88% peak efficiency with no additional input loads draws about 127.88 mA nominal and 141.34 mA worst case. A 135 mA budget should produce `power.over`.

#### PCB voltage drop and current density

Refill and save copper in KiCad. Review DRC and schematic parity. Expand the target rail in the power tree. Fill all three currents for each load and other loads, then specify source pad, process, and limits. Recalculate and select a pad reference to locate it. Clear the group to disable it. The design and budget revisions govern validity.

Add this example to VDD33. Confirm actual copper thickness, finished drill, minimum plating, temperature, drop budget, and current density. These values are illustrative.

```json
{
  "copper": {
    "sourcePad": "U2.5",
    "extraPad": "U3.3",
    "copperUm": 35,
    "platingUm": 20,
    "tempC": 60,
    "maxDropMv": 3,
    "traceAMm2": 40,
    "viaAMm2": 20
  }
}
```

- Each unique `reference.pin` must be an SMD pad centered on a track endpoint or via. A known source must match the unique `driverPads` entry. Otherwise confirm the external source. Assign all nonzero other loads to `extraPad` (50 mA peak at U3.3 here). The model divides current equally between same-reference supply pins on the same net. Verify this assumption. Upstream currents include worst downstream demand and must total `worstMa`.
- The DC model uses approximate [NIST copper data](https://nvlpubs.nist.gov/nistpubs/legacy/hb/nbshandbook100.pdf) of 0.01724 Ω·mm²/m at 20 °C and 0.00393/K. Resistance equals resistivity times length divided by area. Trace area is width times thickness. Barrel area is `π × plating × (finished diameter + plating)`. KiCad drill represents finished diameter. Vias use board thickness or segments between copper layer centers when a plane is present.
- Outer straight traces connect by same-layer endpoints. One optional filled inner polygon uses a 0.5 mm square grid. Neighbor centers connect only along continuous interior edges. Vias join their cells. Thickness is uniform. Plane hotspots use single-direction edge current. Inspect `hotspots` for layer, coordinates, mode, current, and area. Allowed current equals density limit times area. Per-mode maxima cannot resolve sub-grid crowding.
- Read `pads[].dropMv` and `minV`. Minimum pad voltage subtracts drop from minimum source voltage. Findings include `power.drop`, `power.density`, and `power.padLow` when a source meets the datasheet minimum but a pad falls below it. Copper loss sums pad current times drop. The results do not feed back into budgets, headroom, or temperatures.
- Allow at most four nets, each with 64 load pads, 2,048 traces, 256 standard through vias, and 32,000 cells. Check `power.copper` for missing inputs, disconnected paths, arcs, multiple or unfilled zones, unsupported holes, resource limits, or nonconvergence. Empty results cannot establish compliance.
- Scope excludes pad spreading, intermediate overlaps, parallel through-hole component paths, return drop, transients, and self-heating. Confirm current distribution, process, temperature, and measured waveforms. The separate `electrical` action retains a straight series estimate.

The fixture gives about 1.64254 mV drop at U3.3 at 270 mA peak. Apply each change independently.

| Change | Expected result |
| --- | --- |
| 1.5 mV, 30 A/mm² trace, 12 A/mm² barrel | U3.3, F.Cu trace, and via exceed limits |
| Reduce plating from 20 to 10 µm | About 2.05596 mV and 27.72 A/mm² barrel density |
| Increase deviation to ±0.299 V | Source minimum 3.001 V, U3.3 and U4.8 below 3 V at peak |
| Remove Y1 current | Known subtotal only, no rail drop result |

### Repeat the review

1. Save matching manufacturing data in an isolated project. Check fresh copper and the saved batch independently. Move one NPTH hole by 0.3 mm in X. Expect a new batch revision, unchanged count, one missing and one added position. Restore and rerun.
2. Change the G431 reset capacitor to 47 nF and disconnect BOOT0 bias. Inspect U1.7 and U1.61. Separately tie digital supply to ground in a copy and check pin-specific `supply.short` findings. Restore and compare revisions.
3. Omit factory and stock data. Their checks should stay skipped even with clean ERC and DRC.

## Capability checklist

| Area | Available operation | Boundary |
| --- | --- | --- |
| 1. Libraries | `library` searches project and standard symbols, pins, pad data, models, and outlines | Omit path and revision for an empty project. Two characters minimum and 60 standard results. Check inherited bases |
| 2. Schematic | `native` reads back netlist, BOM, and ERC | Inspect typography and wire intersections separately |
| 3. Evidence | `evidence` lists MPNs, document fields, pins, pads, and gaps | Verify pages, repeated units, and shared sheets |
| 4. Placement | Native move and place operations with drawing previews | No cross-agent planning approval |
| 5. Routing | Backplane kroute and local `route` queries and edits | Verify pair constraints and coupling |
| 6. Constraints | `production` checks width, drill, and specified straight lengths. `electrical` estimates impedance, coverage, drop, and temperature | Length excludes arcs and vias. No field solver |
| 7. Simulation | `simulate` runs bounded DC and transient models with custom KiCad and ngspice | Validate parameters individually |
| 8. Manufacturing | `fabrication` re-exports copper and drills. `batch` checks saved files against the netlist | Requires X2 pads and complete copper. Review opens, shorts, omissions, and unresolved results. No Lean proof |
| 9. Assembly | Compare layers, drill geometry, exclusions, and `placement.csv` side, coordinates, and optional Rot | Verify polarity, machine conventions, and physical tolerances separately |
| 10. Value edits | Update up to 32 schematic and PCB references | Value changes leave MPN, footprint, and DNP unchanged |
| 11. Stock | Local snapshot and per-board quantities | No live pricing, substitutions, or ordering |
| 12. Process | Dated project rules and [presets](#fabricator-presets) | KiCad rules stay intact |
| 13. Location | IDs, available coordinates, recognized references | Locate unreferenced geometry manually |
| 14. Cross-probing | Unique references across schematic and board | Arbitrary hierarchical UUIDs unsupported |
| 15. Annotations | SVG region, page, and revision in chat drafts | Bound to revision and drawing digest |
| 16. Refresh | Rediscover after agent completion or poll drawings every five seconds | No live stroke streaming |
| 17. Rechecks | Detect stale reports and compare issues in the current panel | Polling stops when closed |
| 18. Recovery | Save snapshots with parent digests | Keep directories to retain data |
| 19. Editing | Native staging, readback, and approval | No in-place writes or live co-editing |
| 20. Remote | Service-side worktree execution | No two-way SSH CAD mirror |
| 21. Engines | `discover` reports KiCad and optional engines | External shells and programmers manage versions separately |
| 22. Agents | Built-in tools, Codex App Server dynamic tools, Claude streaming CLI stdio MCP | Ordinary chat only. External clients require permissions and skills. Preserve existing Claude MCP arguments. Other clients and paid sessions remain unverified |
| 23. Skills | Design, routing, review, selection, and mechanical handoff with paged results | No automatic cross-version skill migration |
| 24. Resources | Two hardware requests per service process with timeouts | No shared scheduler for processes, programmers, or boards |
| 25. History | `history` returns notes, parents, and value changes | Saved project versions only |
| 26. Budgets | Input, output, routing search, and process limits | No task spending limit or automatic resume |

## Interpret coverage

- `skipped` means a check did not run, `incomplete` means insufficient coverage, and `failed` means execution failed. `different` identifies a batch discrepancy. `screened` describes a limited check and `matched` covers only the compared evidence. Review actual deliverables, assembly, procurement, and prototypes.
- For design generation, a failed or inconclusive installed [Gerber checker](../tools/airoom-gerber/README.md) removes that batch's manufacturing output. Without the checker the export remains marked skipped. Retain the MIT license for the three Backplane 69730fe modules.
- GLB includes the board and referenced standard STEP models. Inspect missing parts. Lightweight PCBA 3D uses envelopes. A single orthogonal outline is supported. Rectangular cases can use clips and optional SolidCraft trees. Verify model coverage for `solidCheck`.
- `plug` takes `reference`, `width`, `depth`, and `stop`. A rectangular plug moves along Z over the target front part. Stop measures the seated bottom above the board top. The window allows 0.2 mm per side. Saving checks the swept prism against both shells. `motion` handles an arbitrary straight sweep. Verify rotation, fit, cables, screw strength, and actual assembly separately.
- Hardware queries cannot approve, save revisions, or save enclosures. Other CLI permissions remain independent. Copies and timeouts provide no OS sandbox. Run external tools only on trusted projects.

## Interfaces and deployment

Use `hardware_query` with `action`. Start with `discover` and `inspect`, then reuse the relative project path and complete revision. Filter with `query` and paginate with `offset`. Limits are 40 rows and 32 KiB serialized. Submit `hardware-edit` for new proposals. Legacy single and batch `hardware-revision` requests remain readable. Treat project notes and files as data.

Search an empty project or simulate an independent test circuit using an open schematic path. V, I, R, and C use SI units. Node 0 is ground. Sweep multipliers apply to the first element. Limits are 64 parts and 16 operating points.

```json
{"action":"library","query":"Resistor_SMD:R_0805"}
```

```json
{"action":"simulate","path":"Board/Board.kicad_sch","plan":{"parts":[["V",1,0,5],["R",1,2,1000],["R",2,0,1000]],"sweep":[0.9,1,1.1]}}
```

Place an optional `Board.factory.json` beside the matching PCB. Replace the sample source and date with supplier data. Dimensions use mm. Stock matches schematic MPNs. Missing data needs review. These rules leave orders and router settings unchanged.

```json
{
  "source":"example",
  "date":"2026-01-02",
  "minTrace":0.2,
  "minDrill":0.2,
  "maxLength":{"SIG":4},
  "stock":{"P1":{"available":0,"lifecycle":"obsolete"}}
}
```

### Fabricator presets

Select a PCB and a fabricator to open process and materials. The default uses project rules alone. Reselect after changing projects or reopening the panel. Presets apply to the current review and export preview. They preserve `*.factory.json`, KiCad rules, and stock snapshots. No orders are placed.

Use `inspect` to pin the revision for `production`. The user-only `export` accepts the same plan.

```json
{"action":"production","path":"design/Board.kicad_pro","revision":"<revision>","plan":{"preset":"jlcpcb1oz"}}
```

The following screening limits in mm come from the 2026-12-24 snapshot of [JLCPCB](https://jlcpcb.com/capabilities/pcb-capabilities), [PCBWay](https://www.pcbway.com/capabilities.html), and [slot guidance](https://www.pcbway.com/pcb_prototype/Plated_through_slots.html). Confirm the actual stackup and process with the fabricator.

| Preset | Width and straight gap | Drill | Via ring | Plated pad ring | Plated slot | Non-plated slot |
| --- | --- | --- | --- | --- | --- | --- |
| `jlcpcb1oz` two layers | 0.10 | 0.15 | 0.05 | 0.18 | 0.50 | 1.00 |
| `jlcpcb1oz` multilayer | 0.09 | 0.15 | 0.05 | 0.15 | 0.35 | 1.00 |
| `pcbway1oz` | 0.10 | 0.15 | 0.15 | 0.15 | 0.50 | 0.80 |

Scope covers even-layer FR-4 with nominal 0.035 mm copper and conventional through holes. JLCPCB adds 0.25 mm via outer diameter and 0.50 mm round NPTH checks. Plated slots and PCBWay non-plated slots need at least 2:1 length to width. Ring checks cover centered drills and common regular pads. Width includes arcs. Gap checks compare straight copper edges on different nets on the same layer. Review pads, pours, same-net spacing, hole spacing, edges, mask bridges, panels, and special processes separately.

- Inspect `factory.limits`, `observed`, `source`, `asOf`, `findings`, and `incomplete`. Up to 1,000 findings appear in `rows`, with extra counts in `factory.omitted`. Missing stackup, special holes, arc gaps, or over four million spacing comparisons prevent a pass.
- With a preset, DFM or fabricator problems set `factory.exportBlocked` and stop production proposals. Stock, placement, ERC, DRC, and copper checks remain independent. Confirm the preset before approval and compare the summaries in `review.json` and `production.json` after saving.
- For BGA `native_example` 5, four vias with 0.55 mm diameter and 0.30 mm drills have 0.125 mm rings. PCBWay should flag four violations and block export. JLCPCB should allow remaining checks.

### Installation and verification

On Linux x86_64, prepare standard KiCad CLI, Rust, curl, tar, and uv before running the [optional installer](../scripts/install-hardware-linux.sh). It installs pinned Backplane KiCad 10.99.0-bp.17.3, SolidCraft 0.67.0, and isolated Python environments for IPC and CAD in user application data. Editing, Gerber, and MCP helpers ship beside the hardware executable. The standard export fixture used KiCad 9.0.8.

On Apple Silicon, install Xcode Command Line Tools and uv. Poppler enables text extraction from PDFs. Run the [macOS installer](../scripts/install-hardware-macos.sh) from the plugin checkout. The ARM64 binary in [Backplane KiCad bp.17.3](https://github.com/BackplaneWorks/Backplane_KiCad/releases/tag/backplane-kicad-v10.99.0-bp.17.3) requires **macOS 26 or later**. On earlier systems append `--without-backplane` to the last command and install [standard KiCad](https://www.kicad.org/download/macos/) separately to read compatible designs. Native edits, bundled model libraries and SPICE require the full installation.

```sh
uname -m
brew install uv poppler
bash extensions/hardware/scripts/install-hardware-macos.sh
```

Check that the first command prints `arm64`. The script verifies download digests, architecture and tool startup. It installs Backplane, [SolidCraft CLI](https://github.com/tangency-labs/solidcraft/releases/tag/v0.67.0) and two isolated Python 3.12 environments in `~/Library/Application Support/dev.airoom.desktop/`. It checks existing engines on subsequent runs. If a directory is incomplete, preserve it by moving it aside before retrying. Re-enable the extension, check its engine status, and test ERC, DRC, native preview, simulation and STEP assembly on a disposable project copy.

From the plugin repository, prepare an isolated `sample` with ecc83-pp and the full complex_hierarchy tree. Put a Rev B copy under `review/RGB4` and the four-layer Planes example with local libraries and legacy draft under `review/hw-Planes`. The integration tests require these fixtures and runtimes. The commands below skip Lean witness generation.

```sh
./plugin deps hardware
./plugin test-ui hardware
cargo build --locked -p airoom-gerber -p airoom-kedit
cargo test --locked -p airoom-plugin-hardware -p airoom-gerber -- --skip lean_witnesses --test-threads=1
AIROOM_KICAD_FIXTURE="$PWD/sample" AIROOM_REVIEW_FIXTURE="$PWD/review" cargo test -p airoom-plugin-hardware --lib hardware:: -- --ignored --test-threads=1
./plugin pack hardware
```

On a disposable board, confirm `batch` returns `matched`. Delete D01 drawing lines only from the front copper copy. Expect open circuits or incomplete coverage. Missing X2, wrong layer count, or parse failures must prevent a match. For rollback retain version notes, enclosure parameters, and new directories. Return to the previous binaries and original project. Older builds may lack support for new fields.
