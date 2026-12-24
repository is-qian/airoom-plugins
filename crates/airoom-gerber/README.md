# airoom-gerber

The worker checks the copper connectivity of one staged KiCad fabrication set against a newly exported KiCad XML netlist. The parent creates a private working directory containing `nets.xml` and `fab/`, passes the expected copper layer count and reads `copper.json`. The worker runs outside the app to isolate resource exhaustion and parser failures.

The three files under [src/upstream](src/upstream) come from [Backplane 69730fe](https://github.com/BackplaneWorks/Backplane/tree/69730fe2aa95316229e8f16f71877e3b2f295194/native/host/src/kicad/gerber) under the [MIT license](src/upstream/LICENSE). Keep the license with any binary distribution. The host adapter uses XML pin records, requires X2 pad annotations and a complete layer stack, and treats parser notes, undeclared pads, reported net ties and inconclusive extraction as incomplete. A match applies to electrical connectivity only. This integration does not run Lean.
