# airoom-gerber

The worker checks the copper connectivity of one staged KiCad fabrication set against a newly exported KiCad XML netlist. The parent creates a private working directory containing `nets.xml` and `fab/`, passes the expected copper layer count and reads `copper.json`. The worker runs outside the app to isolate resource exhaustion and parser failures.

The three files under [src/upstream](src/upstream) come from [Backplane 69730fe](https://github.com/BackplaneWorks/Backplane/tree/69730fe2aa95316229e8f16f71877e3b2f295194/native/host/src/kicad/gerber) under the [MIT license](src/upstream/LICENSE). Keep the license with any binary distribution. The host adapter uses XML pin records, requires X2 pad annotations and a complete layer stack, and treats parser notes, undeclared pads, reported net ties and inconclusive extraction as incomplete. The copper check covers electrical connectivity only. This integration does not run Lean.

For a saved batch the parent also stages a fresh export under `fresh/`. The worker compares absolute metric KiCad Excellon cuts as multisets, using file function, diameter and centre or unordered slot endpoints. The `drills` result records totals and omitted differences. Unknown syntax or incomplete tool data prevents a match. The parent separately compares Gerber layers and verifies that the batch fingerprint stayed unchanged.
