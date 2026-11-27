# Fnext Sheets

Fnext Sheets is a local-first, open-source spreadsheet application. This repository is the Phase 0 foundation: a Rust workbook and formula engine, a CSV interchange layer, and a secure Electron desktop shell with a virtual canvas grid.

## Status

This is not an Excel-compatible replacement yet. It is a deliberately small, working base on which compatibility can be built without discarding data-model or security decisions later. The full parity inventory and delivery plan are in [implementation-fnext-excel.md](./implementation-fnext-excel.md).

Implemented now:

- Sparse Rust workbook model with sheets, formulas, typed cell values, styles and named ranges
- Formula tokenizer, parser and evaluator with references, ranges, dependency invalidation and circular-reference detection
- Core arithmetic, logical, text, aggregation and lookup functions
- CSV import/export with formula-injection protection on import
- Secure Electron process boundary (`contextIsolation`, sandboxed renderer, allow-listed IPC)
- Persistent Rust calculation worker; workbook recalculation no longer launches one process per formula
- Dynamic-array foundation with collision-safe two-dimensional spills and modern array functions
- Native `FORECAST.LINEAR` calculation, a linear Forecast Sheet tool and bounded single-input Solver
- Stored Fnext PivotTable layouts, a one-field PivotTable slicer, and a chart editor for column, bar, line and pie previews
- Persistent cell comments, plus a signed native `.fnext` workbook format with optional AES-256-GCM encryption
- Read-only Rust import of `.xls`, `.xlsb` and `.xlsx` files with worksheet tabs; Fnext never writes back to those source formats
- Automatic local crash-recovery save after each committed cell edit, plus explicit CSV export
- Canvas-rendered, virtualised grid with editing, selection, formula bar, keyboard navigation, AutoSum and undo/redo

## Quick start

```bash
rustup toolchain install stable
npm install
npm test
npm run dev
```

`npm run build` compiles the native engine and builds the desktop shell. The Rust toolchain is intentionally required; it is pinned in `rust-toolchain.toml`.

## Repository layout

```text
apps/desktop          Electron main/preload/renderer
crates/fnext-engine   Workbook model, dependency graph, formula runtime and CSV interchange
crates/fnext-cli      Developer CLI for testing calculation flows
packages/ooxml        OOXML interoperability boundary and conformance corpus metadata
```

## Security model

The renderer has no Node.js access. File-system operations stay in the main process behind a typed, allow-listed preload API. CSV values beginning with formula sigils are treated as plain values on import unless the caller explicitly opts out.

`.fnext` encryption is native to Fnext; it is not Excel's ECMA-376 agile-encryption format. A saved `.fnext` workbook is signed with a per-profile Ed25519 key and carries the public key required for integrity verification. It does not yet establish a public certificate identity.

## Development principles

- Keep the calculation engine UI-independent and browser-safe.
- Preserve unsupported file parts during file-format work rather than silently deleting them.
- Add a conformance test before adding a worksheet function.
- Do not enable macros or external connections without an explicit user decision.
# fnext-sheets
