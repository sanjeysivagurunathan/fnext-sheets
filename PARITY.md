# Feature parity matrix

The project measures parity by tested user-visible behaviour, not by a claimed percentage.

| Area | Status | Evidence / next gate |
|---|---|---|
| Workbook cell model | In progress | Sparse Rust store, styles IDs, multiple sheets and names; add dimensions/merges/tables |
| Formula grammar | In progress | Arithmetic, references, ranges, functions, dependency graph and a persistent native calculation worker; add sheet refs, arrays and structured references |
| Worksheet functions | In progress | Core functions plus native `FORECAST.LINEAR`; add conformance vectors before further functions |
| Dynamic arrays | In progress | Collision-safe two-dimensional spills and `#` spill references; `SEQUENCE`, `FILTER`, `UNIQUE`, `SORT`, `TAKE`, `DROP`, `VSTACK`, `HSTACK`, `TRANSPOSE`, `TOCOL`, `TOROW`, `GROUPBY` and `PIVOTBY`; add LAMBDA and remaining array functions |
| Pivot analysis | In progress | Stored Fnext PivotTable layouts, summed `PIVOTBY`, editable field ranges, and one-field interactive slicers; add grouping, calculated fields, multi-select slicers and PivotCharts |
| Charts | In progress | Stored Fnext chart definitions with editable title, labels, and column/bar/line/pie previews; add embedded chart objects, axes, more chart types and OOXML chart interchange |
| Analysis tools | In progress | Linear Forecast Sheet spills and bounded one-variable Solver; add multi-variable Solver, scenarios, data tables and confidence intervals |
| Comments | In progress | Persistent single-author cell comments in Fnext workbooks; add threaded comments, mentions and review state |
| Security | In progress | Native `.fnext` workbooks can be AES-256-GCM encrypted and Ed25519 integrity-signed with a local key; add interoperable ECMA-376 agile encryption, certificate management and XLSX signatures |
| CSV | In progress | UTF-8 import/export and formula injection protection; add locale delimiters and encoding detection |
| Legacy Excel import | In progress | Read-only Rust import for `.xls`, `.xlsb`, and `.xlsx`, including worksheet tabs; no Excel-format save, styles, charts, pivot-cache, macro or full formula-interchange fidelity yet |
| OOXML/XLSX | Planned | Preservation boundary defined; no XLSX save is exposed until corpus tests exist |
| Grid UX | In progress | Virtual canvas rendering, edit/navigation, formula bar, AutoSum, 100-step undo/redo and local crash recovery; add ranges, clipboard and accessibility audit |
| Formatting | In progress | Bold/italic rendering in the grid and style IDs in the engine; add durable style tables, number formats, borders and fills |
| Charts, pivots, query | Planned | Engine packages not yet created |
| VBA / scripting | Planned | Keep macros disabled and preserved once OOXML support lands |
| Collaboration | Planned | Requires CRDT protocol and self-hosted server |

“Planned” means it is not represented as compatible in the application UI. “In progress” means a narrow, tested subset exists.
