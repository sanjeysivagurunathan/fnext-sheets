# Fnext Excel: Implementation Plan

A free, open-source spreadsheet application with full Microsoft Excel feature coverage, built from scratch to production quality. The desktop app is built with **Electron**.

> **How this inventory was made:** you didn't include a link, so I compiled the feature list from public sources (Excel feature guides, books and Microsoft's own feature descriptions) covering formulas, dynamic arrays, PivotTables, Power Query, Power Pivot, charts, Python in Excel, collaboration and Copilot. Before you freeze scope, walk through a real copy of Excel and add anything missing. Everything here is implemented independently, with no Microsoft code, assets or UI copied.

---

## 1. Goals and honest constraints

**Goal:** a spreadsheet that opens, edits and saves Excel files faithfully and does everything Excel does, free for everyone, on Windows, macOS and Linux.

"Every feature, no compromise" is the most expensive goal in desktop software. Excel has about 40 years of accumulated behaviour. Plan for **feature parity as a multi-year, continuously tracked target**, with a public parity matrix showing what is done.

| Hard area | Why it is hard | Approach |
|---|---|---|
| **File fidelity** (.xlsx, .xlsm, .xlsb, .xls, .csv) | Users judge the product by whether their existing workbooks open identically | Implement ECMA-376 / ISO 29500 (OOXML) fully; round-trip tests on a large corpus; preserve unknown parts rather than dropping them |
| **~500 worksheet functions** | Every function has edge cases and error behaviours | Spec-driven function library with a shared conformance test suite |
| **VBA macros** | VBA is a proprietary language and object model | Read/preserve `vbaProject.bin`; implement a VBA interpreter and the Excel object model in phases; offer JavaScript and Python as first-class scripting alternatives |
| **Copilot / AI** | Depends on large models | Pluggable provider: local models or the user's own API key; never required |
| **Linked data types** (Stocks, Geography, Currencies) | Depends on licensed live data | Provider interface with free sources (e.g., open datasets); live/licensed feeds are optional plug-ins |
| **Cloud co-authoring (OneDrive/SharePoint)** | Needs a service | Self-hostable sync server using CRDTs; no dependency on any vendor cloud |
| **3D Maps / geographic charts** | Needs map tiles and boundary data | OpenStreetMap-compatible tiles and open boundary datasets |
| **Power BI integration** | Proprietary service | Export/publish connectors as community plug-ins; open dashboards inside the app |

**Naming and licence**
- "Excel" is a Microsoft trademark. A product named "Fnext Excel" risks a trademark complaint. Consider a name without it (for example "Fnext Sheets") before public launch.
- **Licence:** engine and file-format libraries under Apache-2.0 (so others can embed them); desktop app under GPL-3.0 or AGPL-3.0 for the sync server. Contributor guide, code of conduct, security policy from day one.

---

## 2. Feature inventory

### 2.1 Grid and editing
- Up to 1,048,576 rows x 16,384 columns per sheet, multiple sheets, 3D references
- Cell editing, formula bar, autocomplete, function tooltips, formula auditing (trace precedents/dependents, evaluate formula, watch window)
- Fill handle and Flash Fill, Fill series, Paste Special (all modes), Format Painter
- Find/replace (regex-style wildcards), Go To Special, named ranges and Name Manager
- Undo/redo (deep, cross-operation), clipboard interop (HTML/CSV/TSV, images)
- Freeze panes, split panes, hide/group/outline rows and columns, row/column sizing, zoom
- Custom views, sheet and workbook protection, cell locking, protected ranges with passwords
- Comments, threaded comments, notes, @mentions

### 2.2 Formatting
- Number formats (full custom format codes), fonts, alignment, borders, fills, themes, cell styles
- **Conditional formatting:** rules, colour scales, data bars, icon sets, formula-based rules
- Tables (structured references, banding, total rows, slicers), merge cells, text wrap, orientation, indentation, shrink to fit
- Page layout, headers/footers, print areas, page breaks, print preview, PDF export

### 2.3 Formulas and calculation
- Complete operator set, relative/absolute/mixed references, cross-sheet and cross-workbook references
- **Function library (~500):** math, statistical, text, date/time, logical, lookup/reference, financial, engineering, information, database, cube, web, compatibility
- **Dynamic arrays:** spill ranges, `#` spill operator, FILTER, SORT, SORTBY, UNIQUE, SEQUENCE, RANDARRAY, XLOOKUP, XMATCH, LET, LAMBDA and its helpers (MAP, REDUCE, SCAN, BYROW, BYCOL, MAKEARRAY), TEXTSPLIT, VSTACK/HSTACK, TAKE/DROP, CHOOSECOLS/ROWS, GROUPBY and PIVOTBY
- Array formulas (legacy CSE), implicit intersection, iterative calculation, circular reference handling
- Calculation modes: automatic, manual, automatic except tables; multi-threaded recalculation; smart dependency graph with volatile-function handling
- What-If tools: Goal Seek, Scenario Manager, Data Tables, **Solver**, Forecast Sheet, Analysis ToolPak equivalents (regression, histogram, etc.)

### 2.3b Data validation and tools
- Data validation (lists, custom, input/error messages, dropdown autocomplete), Text to Columns, Remove Duplicates, Sort and Filter (multi-level, custom lists, colour), Advanced Filter, Subtotal, Consolidate, Group/Ungroup

### 2.4 Charts and visuals
- Column, bar, line, area, pie, doughnut, scatter, bubble, radar, stock, surface, combo, histogram, Pareto, box and whisker, waterfall, funnel, treemap, sunburst, map charts
- Sparklines, chart templates, trendlines, error bars, secondary axes, data labels, chart elements, themes
- Shapes, text boxes, images, SmartArt equivalents, icons, WordArt-style text, camera tool, equation editor
- **PivotCharts**, slicers and timelines, 3D Maps

### 2.5 Analysis
- **PivotTables:** drag-drop fields, grouping (date/number), calculated fields/items, value field settings, show values as, filters, slicers, timelines, GETPIVOTDATA, refresh, data-model-backed pivots
- **Power Query:** connectors (files, folders, databases, web, OData, JSON/XML/Parquet), the **M language**, query editor UI with applied steps, merge/append, pivot/unpivot, grouping, parameters, functions, query folding, privacy levels, refresh scheduling
- **Power Pivot / Data Model:** relationships, star/snowflake schemas, hierarchies, KPIs, measures in **DAX**, calculated columns/tables, cube functions
- Analyze Data / Ideas (insights), Forecast, Quick Analysis, Data Types (Stocks, Geography and custom)

### 2.6 Programmability and extensibility
- **Macros:** macro recorder; VBA editor and interpreter with the Excel object model; .xlsm support
- **JavaScript scripting** (Office Scripts-style API) and add-in API (task panes, custom functions, ribbon commands)
- **Python in the grid:** `=PY()`-style cells running locally (Pyodide/embedded CPython), with pandas, matplotlib and DataFrame spill
- COM/OLE-style automation via a local scripting API and CLI; external data connections (ODBC, JDBC where possible), web queries, RTD-style real-time data
- Add-in marketplace (open registry), custom functions in JS/Python

### 2.7 Collaboration and sharing
- Real-time co-authoring (CRDT), presence, comments and @mentions, change tracking and version history, shared workbooks and review (accept/reject changes)
- Share by link or file; password-protect and encrypt workbooks (AES, ECMA-376 agile encryption); digital signatures; document inspector; protected view for downloaded files
- Export: PDF, CSV, HTML, ODS, JSON, Parquet; import from ODS, CSV, TSV, JSON, Google Sheets (via export)

### 2.8 AI (Copilot equivalents)
- Natural-language to formula, explain formula, data cleanup suggestions, chart suggestions, summarise tables, generate PivotTables, "ask your data"
- Provider-agnostic, local-model default, per-workbook opt-in and clear data-flow notice

### 2.9 Accessibility and localisation
- Full keyboard operation with Excel-compatible shortcuts, screen reader support (ARIA/UIA/NSAccessibility), high contrast, zoom
- 40+ UI languages, RTL, locale-aware function names and separators, 1900/1904 date systems

---

## 3. Architecture

### 3.1 Principles
1. **The engine is separate from the app.** All spreadsheet logic lives in a headless library with no UI, usable from the desktop app, a CLI, a server and the browser (WASM).
2. **Performance first.** The grid must stay smooth at millions of cells.
3. **Round-trip safety.** Never lose data the app doesn't understand.

### 3.2 Repo layout

```
apps/
  desktop/            Electron app (main, preload, renderer)
  sync-server/        Self-hostable collaboration server
  web/                Optional browser build (same engine via WASM)
packages/
  engine/             Core: workbook model, dependency graph, calc (Rust -> WASM + native addon)
  functions/          Function library + conformance tests
  formula/            Parser, AST, evaluator, array/spill logic, LAMBDA runtime
  ooxml/              xlsx/xlsm/xlsb reader+writer (streaming), encryption, signatures
  legacy-formats/     .xls (BIFF), .ods, CSV/TSV, others
  grid/               Canvas/WebGL grid renderer (virtualised)
  charts/             Chart engine + OOXML chart compatibility
  pivot/              PivotTable/PivotChart engine
  query/              Power Query (M) parser, evaluator, connectors
  model/              Data Model and DAX engine (columnar, backed by DuckDB or a custom store)
  scripting/          VBA interpreter, JS runtime, Python runtime, object model
  collab/             CRDT layer and sync protocol
  ai/                 LLM provider adapters
  ui/                 Design system and ribbon
  i18n/               Locale data, translations, function name tables
tools/                Conformance runners, corpus manager, benchmarks
```

### 3.3 Electron desktop design

**Processes**
- **Main process:** window lifecycle, menus, file dialogs, auto-update, native integration, protocol/file associations (.xlsx, .xlsm, .csv), crash reporting. Keep it thin.
- **Renderer (sandboxed):** the UI only. `contextIsolation: true`, `nodeIntegration: false`, `sandbox: true`, a strict CSP, and no remote code loading.
- **Preload bridge:** a small, typed, schema-validated IPC surface. Every IPC message is validated in the main process.
- **Utility/worker processes:**
  - *Calc worker* hosts the engine (WASM or native addon) so recalculation never blocks the UI.
  - *File worker* parses and writes large files in streaming mode.
  - *Query worker* runs Power Query and DAX.
  - *Script host* runs VBA/JS/Python macros in a separate sandboxed process with explicit permissions.

**Rendering:** the grid is drawn on **canvas/WebGL**, not DOM cells, with row/column virtualisation, dirty-region redraws, sub-pixel text rendering and GPU-accelerated scrolling. The ribbon, task panes and dialogs use the UI framework (React).

**Why this design:** Electron gives a cross-platform UI quickly, but memory overhead and startup time are its weak spots. Mitigate with a lean main process, lazy-loaded modules, a native/WASM engine, a snapshot of the app shell at startup, and a performance budget enforced in CI.

**Packaging and delivery**
- Windows (NSIS and MSI), macOS (signed and notarised DMG, universal), Linux (deb, rpm, AppImage, Flatpak, Snap)
- Auto-update with signed, staged rollouts and rollback; code-signing certificates
- Crash reports and anonymous diagnostics are **opt-in only**
- Portable mode for locked-down environments

### 3.4 Engine design
- **Cell store:** sparse, chunked storage with typed columns for dense ranges; string interning; compact style table.
- **Dependency graph:** incremental, range-aware (interval trees for range dependencies), topological recalculation, parallel evaluation of independent chains, volatile function tracking.
- **Formula pipeline:** tokenizer, parser (Excel grammar including structured references), AST, compiled bytecode, optimised evaluators for hot paths.
- **Numeric fidelity:** IEEE 754 doubles with Excel's display rounding, 15-digit precision behaviour, date serial systems, financial function accuracy, and documented, tested deviations.
- **Dynamic arrays:** spill engine with collision detection (`#SPILL!`), reference tracking for the `#` operator.
- **Large data:** memory-mapped files, streaming import, and the Data Model on a columnar store for millions of rows beyond the sheet limit.

### 3.5 File format strategy
- Treat the OOXML package as the source of truth. Parse into the engine's model, and **retain unrecognised parts and extension lists** so they round-trip untouched.
- Streaming SAX-style reader/writer so a 1 GB workbook doesn't need 10 GB of RAM.
- A growing **corpus** of public and synthetic workbooks (formulas, charts, pivots, styles, macros, encrypted files) with golden-file comparisons.

### 3.6 Collaboration design
- CRDT (Yjs or Automerge-style) for cell, style and structure changes; operational semantics for row/column insertion and formula reference adjustment.
- Self-hosted sync server (WebSocket), end-to-end encryption option, offline editing with merge on reconnect, version history, permissions.

### 3.7 Security
- Macro sandbox with permission prompts; macros from untrusted files are off by default
- **Protected View** for files from the internet or email attachments
- Safe handling of external links/connections (prompt before refresh), formula injection warnings on CSV import
- Fuzzing of all file parsers; memory-safe languages (Rust) for parsing and the engine
- Dependency scanning, SBOM, reproducible builds, signed releases, a security disclosure policy

---

## 4. Roadmap

Estimates assume **15 to 25 engineers** over about 30 months for broad parity. A smaller team should expect a longer timeline and should ship strictly in phases.

### Phase 0: Foundations (months 1 to 3)
- Licence, governance, CI/CD, performance and conformance harnesses
- Engine skeleton, cell store, formula parser/evaluator, 150 core functions
- OOXML read/write for cells, styles and sheets
- Electron shell: secure window setup, IPC layer, canvas grid prototype
- **Exit:** open a 100k-row .xlsx, scroll at 60 fps, edit a formula, save and reopen in other spreadsheet apps without loss

### Phase 1: Usable spreadsheet (months 3 to 8)
- Full editing UX, formatting, number format engine, tables, sort/filter, data validation, named ranges
- ~350 functions; calculation engine with dependency graph and multithreading
- Core charts (10 types), conditional formatting, find/replace, paste special, freeze panes, print/PDF
- Undo/redo, clipboard interop, CSV import/export, autosave and crash recovery
- Ribbon UI, keyboard shortcuts, accessibility baseline, installers for all three OSs
- **Exit:** a typical office user can replace their daily spreadsheet use

### Phase 2: Modern Excel (months 8 to 14)
- Dynamic arrays, LET/LAMBDA, XLOOKUP and the full new-function set (~500 functions)
- PivotTables, PivotCharts, slicers, timelines; complete chart library; sparklines
- Goal Seek, Scenario Manager, Data Tables, Solver, Forecast
- Comments, threaded comments, protection, encryption, digital signatures
- File fidelity pass: .xlsb and .xls import, chart/pivot round-trip tests at scale

### Phase 3: Data platform (months 14 to 20)
- **Power Query:** M parser/evaluator, query editor UI, connectors, merge/append/unpivot, parameters
- **Data Model and DAX:** relationships, measures, calculated columns, cube functions, model-backed pivots
- Linked data types with pluggable providers; 3D Maps
- Large-data performance work (columnar store, streaming, query folding)

### Phase 4: Programmability (months 20 to 26)
- Macro recorder, JavaScript scripting and add-in API with the task-pane host
- **Python in the grid** via a sandboxed local runtime
- **VBA:** preserve/read macros first, then interpreter and Excel object model coverage in tiers (Range/Worksheet/Workbook, then charts, pivots, UserForms, API calls)
- Add-in registry and custom functions

### Phase 5: Collaboration and AI (months 26 to 30)
- Real-time co-authoring, sync server, version history, review/track changes
- AI assistant: formula generation, explanations, cleaning, chart suggestions, "ask your data"
- Localisation (40+ languages), RTL, advanced accessibility audit

### Phase 6: Hardening and parity (ongoing)
- Third-party security audit and penetration test, large-scale file corpus testing
- Public parity matrix, community function/test contributions, plug-in ecosystem
- Performance tuning and memory reduction releases

---

## 5. Quality gates

- **Function conformance:** every function has spec-derived test vectors, edge cases (errors, empty cells, text/number coercion, arrays), and differential tests against other spreadsheet engines.
- **File round-trip:** open then save then reopen on thousands of workbooks; compare cell values, formulas, styles, charts, pivots and defined names.
- **Performance budgets enforced in CI:** cold start, open time for 100 MB files, scroll frame time, recalculation of 1M-formula workbooks, memory per million cells.
- **Numerical accuracy:** financial, statistical and engineering functions validated against reference implementations.
- **Fuzzing:** all parsers (OOXML, BIFF, M, DAX, VBA) fuzzed continuously.
- **Accessibility:** screen reader and keyboard-only test passes each release.
- **Release hygiene:** semantic versioning, changelog, upgrade notes, staged rollout, one-click rollback.

---

## 6. Risks

| Risk | Mitigation |
|---|---|
| Scope is enormous | Phase releases; public parity matrix; engine-first design; prioritise by real-world usage |
| Electron memory and startup cost | Native/WASM engine, canvas grid, lazy loading, performance budgets in CI |
| File-fidelity regressions | Corpus testing, preserve unknown parts, golden files, user-reported-file triage |
| VBA complexity | Tiered rollout, preserve macros even when they can't run, JS/Python alternatives |
| Numerical or financial function bugs | Reference test suites; clear documented deviations |
| Trademark ("Excel") and look-alike UI | Rename before launch; original icons, UI and wording |
| Funding for a multi-year build | Foundation, sponsors, grants, optional paid support/hosting for the sync server |
| Macro/file security | Sandbox, Protected View, signed releases, security audits |

---

## 7. Immediate next steps (first 4 weeks)

1. Decide the name and licences; create the repo and governance files.
2. Write the **parity matrix** (feature, status, test coverage) and publish it.
3. Build the formula parser and 50 core functions with a conformance test harness before any UI.
4. Spike the **Electron + canvas grid** with 1M rows to prove scroll and edit performance.
5. Build the OOXML reader for cells/styles/sheets and start the file corpus.
6. Set up CI for Windows, macOS and Linux builds with code-signing placeholders.
