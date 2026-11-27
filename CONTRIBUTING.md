# Contributing

This project targets long-term spreadsheet compatibility. A small change in calculation or file handling can corrupt a workbook, so every feature needs an executable test.

## Local checks

Install stable Rust through `rustup`, Node.js 22 or later, then run:

```bash
npm install
npm run check
npm test
```

## Contribution rules

- Keep the Rust engine independent of Electron, Node.js and UI state.
- Add tests for every function's normal, error and coercion paths.
- Preserve unknown OOXML parts; unsupported does not mean disposable.
- Do not add renderer IPC. Extend `apps/desktop/src/shared/ipc.ts`, validate the request in the main process, and expose only the narrow operation from preload.
- Never enable macros, external links or connections by default.

## Function implementation checklist

1. Add a conformance test with arrays, blanks, errors and text coercion where applicable.
2. Implement it in `crates/fnext-engine/src/formula.rs`.
3. Record any intentional incompatibility in the parity matrix before merge.
