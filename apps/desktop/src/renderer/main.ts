import "../shared/ipc";
import "./styles.css";

type Cell = { input: string; bold?: boolean; italic?: boolean; comment?: string };
type Address = { row: number; column: number };
type PivotLayout = { origin: string; rows: string; columns: string; values: string; slicerRange?: string; slicerValue?: string };
type ChartType = "column" | "bar" | "line" | "pie";
type ChartDefinition = { id: string; range: string; type: ChartType; title: string; showDataLabels: boolean };
type WorkbookSnapshot = { cells: Map<string, Cell>; pivots: Map<string, PivotLayout>; charts: Map<string, ChartDefinition> };
type WorksheetState = { id: string; name: string; cells: Map<string, Cell>; calculatedValues: Map<string, string>; pivots: Map<string, PivotLayout>; charts: Map<string, ChartDefinition> };

const ROW_HEIGHT = 24;
const COLUMN_WIDTH = 112;
const ROW_HEADER_WIDTH = 52;
const COLUMN_HEADER_HEIGHT = 26;
const MAX_ROWS = 1_048_576;
const MAX_COLUMNS = 16_384;

const app = document.querySelector<HTMLDivElement>("#app");
if (!app) throw new Error("App root was not found.");

app.innerHTML = `
  <section class="shell" aria-label="Fnext Sheets">
    <header class="titlebar">
      <div class="brand"><span class="brand-mark" aria-hidden="true">F</span><span>Fnext Sheets</span><span id="document-name" class="document-name">Book1</span></div>
      <div class="actions"><button id="undo" type="button" title="Undo (Ctrl+Z)">Undo</button><button id="redo" type="button" title="Redo (Ctrl+Shift+Z)">Redo</button><button id="new" type="button">New</button><button id="open" type="button">Open CSV</button><button id="import-legacy" type="button">Import Excel</button><button id="save" type="button">Save CSV</button><button id="open-workbook" type="button">Open Fnext</button><button id="open-secure" type="button">Open secure</button><button id="save-workbook" class="primary" type="button">Save Fnext</button><button id="save-secure" type="button">Secure save</button></div>
    </header>
    <nav class="ribbon" aria-label="Commands"><button type="button" data-command="bold"><b>B</b></button><button type="button" data-command="italic"><i>I</i></button><span></span><button type="button" data-command="sum">AutoSum</button><button type="button" data-command="pivot">PivotTable</button><button type="button" data-command="slicer">Slicer</button><button type="button" data-command="chart">Chart</button><button type="button" data-command="charts">Manage charts</button><button type="button" data-command="forecast">Forecast</button><button type="button" data-command="solver">Solver</button><button type="button" data-command="comment">Comment</button><button type="button" data-command="format">Format</button><button type="button" data-command="sort">Sort & Filter</button></nav>
    <section class="formula-row"><label for="name-box" class="visually-hidden">Selected cell</label><input id="name-box" aria-label="Selected cell" value="A1"/><span class="fx" aria-hidden="true">fx</span><label for="formula-bar" class="visually-hidden">Formula bar</label><input id="formula-bar" aria-label="Formula bar" autocomplete="off"/></section>
    <section class="sheet-tabs" aria-label="Worksheets"><div id="sheet-tabs" role="tablist"></div><button id="new-sheet" type="button" title="Add worksheet">+</button></section>
    <section id="grid-viewport" class="grid-viewport" aria-label="Spreadsheet grid" tabindex="0"><div id="grid-spacer" class="grid-spacer"></div><canvas id="grid" aria-label="Cells"></canvas><input id="cell-editor" class="cell-editor" aria-label="Edit cell" /></section>
    <footer class="statusbar"><span id="status">Ready</span><span>Rust calculation engine · local-first</span></footer>
    <dialog id="pivot-dialog" class="range-dialog"><form id="pivot-form"><header><strong id="pivot-dialog-title">Create PivotTable</strong></header><p>Choose equal-length ranges. The generated PivotTable is inserted at the selected cell.</p><label>Row labels <input id="pivot-rows" placeholder="A2:A20" required /></label><label>Column labels <input id="pivot-columns" placeholder="B2:B20" required /></label><label>Numeric values <input id="pivot-values" placeholder="C2:C20" required /></label><label>Slicer field (optional) <input id="pivot-slicer" placeholder="D2:D20" /></label><footer><button id="pivot-cancel" type="button">Cancel</button><button type="submit" class="primary">Save PivotTable</button></footer></form></dialog>
    <dialog id="chart-range-dialog" class="range-dialog"><form id="chart-range-form"><header><strong>Create column chart</strong></header><p>Choose a two-column range: labels first, numeric values second.</p><label>Chart range <input id="chart-range" placeholder="A1:B8" required /></label><footer><button id="chart-range-cancel" type="button">Cancel</button><button type="submit" class="primary">Create</button></footer></form></dialog>
    <dialog id="chart-dialog" class="chart-dialog"><form method="dialog"><header><strong id="chart-title">Chart</strong><button aria-label="Close chart" type="submit">×</button></header><canvas id="chart-canvas" width="720" height="400" aria-label="Chart preview"></canvas><section class="chart-editor" aria-label="Chart editor"><label>Type <select id="chart-type"><option value="column">Column</option><option value="bar">Bar</option><option value="line">Line</option><option value="pie">Pie</option></select></label><label>Source range <input id="chart-source-range" placeholder="A1:B8" /></label><label>Title <input id="chart-title-input" maxlength="80" /></label><label class="chart-check"><input id="chart-data-labels" type="checkbox" /> Show values</label><button id="chart-update" type="button" class="primary">Update chart</button></section></form></dialog>
    <dialog id="chart-manager-dialog" class="range-dialog"><form method="dialog"><header><strong>Manage charts</strong></header><p>Chart definitions are stored in Fnext workbooks.</p><label>Chart <select id="chart-manager-list"></select></label><footer><button id="chart-delete" type="button">Delete</button><button id="chart-open" type="button" class="primary">Open editor</button></footer></form></dialog>
    <dialog id="comment-dialog" class="range-dialog"><form id="comment-form"><header><strong>Add comment</strong></header><p id="comment-cell">Comment</p><label>Comment <textarea id="comment-text" maxlength="2000" rows="5"></textarea></label><footer><button id="comment-cancel" type="button">Cancel</button><button type="submit" class="primary">Save comment</button></footer></form></dialog>
    <dialog id="forecast-dialog" class="range-dialog"><form id="forecast-form"><header><strong>Forecast sheet</strong></header><p>Creates a native linear forecast spill at the selected cell.</p><label>Known X values <input id="forecast-x-range" placeholder="A2:A12" required /></label><label>Known Y values <input id="forecast-y-range" placeholder="B2:B12" required /></label><label>First future X <input id="forecast-start" type="number" step="any" required /></label><label>Forecast periods <input id="forecast-count" type="number" min="1" max="1000" value="6" required /></label><label>X step <input id="forecast-step" type="number" step="any" value="1" required /></label><footer><button id="forecast-cancel" type="button">Cancel</button><button type="submit" class="primary">Create forecast</button></footer></form></dialog>
    <dialog id="solver-dialog" class="range-dialog"><form id="solver-form"><header><strong>Solver</strong></header><p>Changes one numeric input until a formula cell reaches your target, maximum, or minimum.</p><label>Formula cell <input id="solver-target" placeholder="B10" required /></label><label>Objective <select id="solver-objective"><option value="value">Set to value</option><option value="max">Maximize</option><option value="min">Minimize</option></select></label><label id="solver-goal-label">Target value <input id="solver-goal" type="number" step="any" value="0" /></label><label>Changing cell <input id="solver-changing" placeholder="B2" required /></label><label>Minimum (optional) <input id="solver-minimum" type="number" step="any" /></label><label>Maximum (optional) <input id="solver-maximum" type="number" step="any" /></label><footer><button id="solver-cancel" type="button">Cancel</button><button type="submit" class="primary">Solve</button></footer></form></dialog>
    <dialog id="slicer-dialog" class="range-dialog"><form id="slicer-form"><header><strong>PivotTable slicer</strong></header><p id="slicer-description">Filter PivotTable records.</p><label>Show <select id="slicer-values"></select></label><footer><button id="slicer-cancel" type="button">Cancel</button><button type="submit" class="primary">Apply filter</button></footer></form></dialog>
    <dialog id="secure-save-dialog" class="range-dialog"><form id="secure-save-form"><header><strong>Encrypt workbook</strong></header><p>Uses AES-256-GCM encryption and an Ed25519 integrity signature. Keep this password safe.</p><label>Password <input id="secure-password" type="password" minlength="12" required /></label><label>Confirm password <input id="secure-password-confirm" type="password" minlength="12" required /></label><footer><button id="secure-save-cancel" type="button">Cancel</button><button type="submit" class="primary">Save encrypted workbook</button></footer></form></dialog>
    <dialog id="secure-open-dialog" class="range-dialog"><form id="secure-open-form"><header><strong>Open encrypted workbook</strong></header><p>Enter the workbook password, then choose the .fnext file.</p><label>Password <input id="secure-open-password" type="password" minlength="12" required /></label><footer><button id="secure-open-cancel" type="button">Cancel</button><button type="submit" class="primary">Choose workbook</button></footer></form></dialog>
  </section>`;

const viewport = required<HTMLDivElement>("grid-viewport");
const spacer = required<HTMLDivElement>("grid-spacer");
const canvas = required<HTMLCanvasElement>("grid");
const editor = required<HTMLInputElement>("cell-editor");
const formulaBar = required<HTMLInputElement>("formula-bar");
const nameBox = required<HTMLInputElement>("name-box");
const documentName = required<HTMLSpanElement>("document-name");
const status = required<HTMLSpanElement>("status");
const chartDialog = required<HTMLDialogElement>("chart-dialog");
const chartCanvas = required<HTMLCanvasElement>("chart-canvas");
const chartManagerDialog = required<HTMLDialogElement>("chart-manager-dialog");
const chartManagerList = required<HTMLSelectElement>("chart-manager-list");
const sheetTabs = required<HTMLDivElement>("sheet-tabs");
const chartTitle = required<HTMLHeadingElement>("chart-title");
const chartType = required<HTMLSelectElement>("chart-type");
const chartSourceRange = required<HTMLInputElement>("chart-source-range");
const chartTitleInput = required<HTMLInputElement>("chart-title-input");
const chartDataLabels = required<HTMLInputElement>("chart-data-labels");
const pivotDialog = required<HTMLDialogElement>("pivot-dialog");
const pivotDialogTitle = required<HTMLHeadingElement>("pivot-dialog-title");
const pivotRows = required<HTMLInputElement>("pivot-rows");
const pivotColumns = required<HTMLInputElement>("pivot-columns");
const pivotValues = required<HTMLInputElement>("pivot-values");
const pivotSlicer = required<HTMLInputElement>("pivot-slicer");
const chartRangeDialog = required<HTMLDialogElement>("chart-range-dialog");
const chartRange = required<HTMLInputElement>("chart-range");
const commentDialog = required<HTMLDialogElement>("comment-dialog");
const commentCell = required<HTMLParagraphElement>("comment-cell");
const commentText = required<HTMLTextAreaElement>("comment-text");
const forecastDialog = required<HTMLDialogElement>("forecast-dialog");
const forecastXRange = required<HTMLInputElement>("forecast-x-range");
const forecastYRange = required<HTMLInputElement>("forecast-y-range");
const forecastStart = required<HTMLInputElement>("forecast-start");
const forecastCount = required<HTMLInputElement>("forecast-count");
const forecastStep = required<HTMLInputElement>("forecast-step");
const solverDialog = required<HTMLDialogElement>("solver-dialog");
const solverTarget = required<HTMLInputElement>("solver-target");
const solverObjective = required<HTMLSelectElement>("solver-objective");
const solverGoal = required<HTMLInputElement>("solver-goal");
const solverGoalLabel = required<HTMLLabelElement>("solver-goal-label");
const solverChanging = required<HTMLInputElement>("solver-changing");
const solverMinimum = required<HTMLInputElement>("solver-minimum");
const solverMaximum = required<HTMLInputElement>("solver-maximum");
const slicerDialog = required<HTMLDialogElement>("slicer-dialog");
const slicerDescription = required<HTMLParagraphElement>("slicer-description");
const slicerValues = required<HTMLSelectElement>("slicer-values");
const secureSaveDialog = required<HTMLDialogElement>("secure-save-dialog");
const securePassword = required<HTMLInputElement>("secure-password");
const securePasswordConfirm = required<HTMLInputElement>("secure-password-confirm");
const secureOpenDialog = required<HTMLDialogElement>("secure-open-dialog");
const secureOpenPassword = required<HTMLInputElement>("secure-open-password");
let cells = new Map<string, Cell>();
let calculatedValues = new Map<string, string>();
let pivotLayouts = new Map<string, PivotLayout>();
let chartDefinitions = new Map<string, ChartDefinition>();
const worksheets = new Map<string, WorksheetState>();
let activeSheetId = "sheet-1";
const undoStack: WorkbookSnapshot[] = [];
const redoStack: WorkbookSnapshot[] = [];
let selected: Address = { row: 0, column: 0 };
let editing = false;
let filename = "Book1.csv";
let calculationVersion = 0;
let activeChartId: string | undefined;

worksheets.set(activeSheetId, { id: activeSheetId, name: "Sheet1", cells, calculatedValues, pivots: pivotLayouts, charts: chartDefinitions });

spacer.style.width = `${ROW_HEADER_WIDTH + MAX_COLUMNS * COLUMN_WIDTH}px`;
spacer.style.height = `${COLUMN_HEADER_HEIGHT + MAX_ROWS * ROW_HEIGHT}px`;

seedWorkbook();
renderSheetTabs();
updateHistoryButtons();
void recalculate();
void recoverAutosave();
resizeCanvas();
render();

new ResizeObserver(() => { resizeCanvas(); render(); }).observe(viewport);
viewport.addEventListener("scroll", render, { passive: true });
viewport.addEventListener("pointerdown", selectFromPointer);
viewport.addEventListener("dblclick", startEditing);
viewport.addEventListener("keydown", handleKeyboard);
formulaBar.addEventListener("keydown", (event) => { if (event.key === "Enter") { commit(formulaBar.value); viewport.focus(); } if (event.key === "Escape") { syncEditor(); viewport.focus(); } });
nameBox.addEventListener("keydown", (event) => { if (event.key === "Enter") { const address = parseAddress(nameBox.value); if (address) { selected = address; revealSelected(); syncEditor(); render(); } } });
editor.addEventListener("keydown", (event) => {
  if (event.key === "Enter") {
    event.preventDefault();
    event.stopPropagation();
    commit(editor.value);
    viewport.focus();
  }
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    stopEditing();
    viewport.focus();
  }
});
editor.addEventListener("blur", () => { if (editing) commit(editor.value); });

required<HTMLButtonElement>("new").addEventListener("click", () => {
  initialiseSingleSheet("Sheet1"); undoStack.length = 0; redoStack.length = 0; filename = "Book1.csv"; documentName.textContent = "Book1"; selected = { row: 0, column: 0 }; syncEditor(); render(); updateHistoryButtons(); status.textContent = "New workbook"; void autosave();
});
required<HTMLButtonElement>("open").addEventListener("click", async () => {
  const file = await window.fnext.openCsv();
  if (!file) return;
  initialiseSingleSheet("Sheet1"); populateFromCsv(file.content, true); undoStack.length = 0; redoStack.length = 0;
  filename = file.name.endsWith(".csv") ? file.name : `${file.name}.csv`; calculatedValues.clear(); void recalculate();
  documentName.textContent = filename.replace(/\.csv$/i, ""); selected = { row: 0, column: 0 }; syncEditor(); render(); updateHistoryButtons(); status.textContent = `Opened ${file.name}; formula-like CSV values are text for safety`; void autosave();
});
required<HTMLButtonElement>("import-legacy").addEventListener("click", () => { void importLegacyWorkbook(); });
required<HTMLButtonElement>("save").addEventListener("click", async () => {
  const saved = await window.fnext.saveCsv(filename, toCsv());
  status.textContent = saved ? `Saved ${filename}` : "Save cancelled";
});
required<HTMLButtonElement>("open-workbook").addEventListener("click", () => { void openFnextWorkbook(); });
required<HTMLButtonElement>("open-secure").addEventListener("click", () => { secureOpenPassword.value = ""; secureOpenDialog.showModal(); secureOpenPassword.focus(); });
required<HTMLButtonElement>("save-workbook").addEventListener("click", () => { void saveFnextWorkbook(); });
required<HTMLButtonElement>("save-secure").addEventListener("click", () => { securePassword.value = ""; securePasswordConfirm.value = ""; secureSaveDialog.showModal(); securePassword.focus(); });
required<HTMLButtonElement>("undo").addEventListener("click", undo);
required<HTMLButtonElement>("redo").addEventListener("click", redo);
document.querySelector<HTMLButtonElement>('[data-command="bold"]')?.addEventListener("click", () => toggleStyle("bold"));
document.querySelector<HTMLButtonElement>('[data-command="italic"]')?.addEventListener("click", () => toggleStyle("italic"));
document.querySelector<HTMLButtonElement>('[data-command="sum"]')?.addEventListener("click", insertAutoSum);
document.querySelector<HTMLButtonElement>('[data-command="pivot"]')?.addEventListener("click", createPivotTable);
document.querySelector<HTMLButtonElement>('[data-command="slicer"]')?.addEventListener("click", createSlicer);
document.querySelector<HTMLButtonElement>('[data-command="chart"]')?.addEventListener("click", createColumnChart);
document.querySelector<HTMLButtonElement>('[data-command="charts"]')?.addEventListener("click", manageCharts);
document.querySelector<HTMLButtonElement>('[data-command="forecast"]')?.addEventListener("click", createForecast);
document.querySelector<HTMLButtonElement>('[data-command="solver"]')?.addEventListener("click", createSolver);
document.querySelector<HTMLButtonElement>('[data-command="comment"]')?.addEventListener("click", createComment);
required<HTMLButtonElement>("pivot-cancel").addEventListener("click", () => pivotDialog.close());
required<HTMLButtonElement>("chart-range-cancel").addEventListener("click", () => chartRangeDialog.close());
required<HTMLButtonElement>("comment-cancel").addEventListener("click", () => commentDialog.close());
required<HTMLButtonElement>("forecast-cancel").addEventListener("click", () => forecastDialog.close());
required<HTMLButtonElement>("solver-cancel").addEventListener("click", () => solverDialog.close());
required<HTMLButtonElement>("slicer-cancel").addEventListener("click", () => slicerDialog.close());
required<HTMLButtonElement>("secure-save-cancel").addEventListener("click", () => secureSaveDialog.close());
required<HTMLButtonElement>("secure-open-cancel").addEventListener("click", () => secureOpenDialog.close());
required<HTMLFormElement>("pivot-form").addEventListener("submit", submitPivotTable);
required<HTMLFormElement>("chart-range-form").addEventListener("submit", submitColumnChart);
required<HTMLFormElement>("comment-form").addEventListener("submit", submitComment);
required<HTMLFormElement>("forecast-form").addEventListener("submit", submitForecast);
required<HTMLFormElement>("solver-form").addEventListener("submit", submitSolver);
required<HTMLFormElement>("slicer-form").addEventListener("submit", submitSlicer);
required<HTMLFormElement>("secure-save-form").addEventListener("submit", submitSecureSave);
required<HTMLFormElement>("secure-open-form").addEventListener("submit", submitSecureOpen);
required<HTMLButtonElement>("chart-update").addEventListener("click", updateChart);
required<HTMLButtonElement>("chart-open").addEventListener("click", openManagedChart);
required<HTMLButtonElement>("chart-delete").addEventListener("click", deleteManagedChart);
required<HTMLButtonElement>("new-sheet").addEventListener("click", addWorksheet);
solverObjective.addEventListener("change", () => { solverGoalLabel.hidden = solverObjective.value !== "value"; });

function required<T extends HTMLElement>(id: string): T { const element = document.getElementById(id); if (!element) throw new Error(`Missing #${id}`); return element as T; }
function key(address: Address): string { return `${address.row}:${address.column}`; }
function addressName(address: Address): string { return `${columnName(address.column)}${address.row + 1}`; }
function columnName(column: number): string { let output = ""; let value = column + 1; while (value > 0) { const remainder = (value - 1) % 26; output = String.fromCharCode(65 + remainder) + output; value = Math.floor((value - 1) / 26); } return output; }
function parseAddress(value: string): Address | null { const match = /^\$?([A-Za-z]{1,3})\$?([1-9]\d*)$/.exec(value.trim()); if (!match?.[1] || !match[2]) return null; let column = 0; for (const letter of match[1].toUpperCase()) column = column * 26 + letter.charCodeAt(0) - 64; const row = Number(match[2]); return row <= MAX_ROWS && column <= MAX_COLUMNS ? { row: row - 1, column: column - 1 } : null; }
function parseRange(value: string): { start: Address; end: Address } | null { const [first, second, ...extra] = value.trim().split(":"); if (extra.length || !first || !second) return null; const a = parseAddress(first); const b = parseAddress(second); if (!a || !b) return null; return { start: { row: Math.min(a.row, b.row), column: Math.min(a.column, b.column) }, end: { row: Math.max(a.row, b.row), column: Math.max(a.column, b.column) } }; }
function makeWorksheet(id: string, name: string): WorksheetState { return { id, name, cells: new Map(), calculatedValues: new Map(), pivots: new Map(), charts: new Map() }; }
function initialiseSingleSheet(name: string): void { calculationVersion += 1; const sheet = makeWorksheet("sheet-1", name); worksheets.clear(); worksheets.set(sheet.id, sheet); activeSheetId = sheet.id; cells = sheet.cells; calculatedValues = sheet.calculatedValues; pivotLayouts = sheet.pivots; chartDefinitions = sheet.charts; activeChartId = undefined; renderSheetTabs(); }
function activateWorksheet(id: string): void { const sheet = worksheets.get(id); if (!sheet || id === activeSheetId) return; calculationVersion += 1; activeSheetId = id; cells = sheet.cells; calculatedValues = sheet.calculatedValues; pivotLayouts = sheet.pivots; chartDefinitions = sheet.charts; activeChartId = undefined; selected = { row: 0, column: 0 }; undoStack.length = 0; redoStack.length = 0; syncEditor(); renderSheetTabs(); render(); updateHistoryButtons(); void recalculate(); }
function renderSheetTabs(): void { sheetTabs.replaceChildren(); worksheets.forEach((sheet) => { const button = document.createElement("button"); button.type = "button"; button.role = "tab"; button.textContent = sheet.name; button.className = sheet.id === activeSheetId ? "active" : ""; button.setAttribute("aria-selected", String(sheet.id === activeSheetId)); button.addEventListener("click", () => activateWorksheet(sheet.id)); sheetTabs.append(button); }); }
function addWorksheet(): void { let number = worksheets.size + 1; let name = `Sheet${number}`; while ([...worksheets.values()].some((sheet) => sheet.name.toLocaleUpperCase() === name.toLocaleUpperCase())) { number += 1; name = `Sheet${number}`; } const id = `sheet-${Date.now()}-${number}`; worksheets.set(id, makeWorksheet(id, name)); activateWorksheet(id); status.textContent = `${name} added`; }
function rangeCellCount(range: { start: Address; end: Address }): number { return (range.end.row - range.start.row + 1) * (range.end.column - range.start.column + 1); }
function getCell(address: Address): Cell | undefined { return cells.get(key(address)); }
function valueAt(address: Address): string { const input = getCell(address)?.input ?? ""; return displayValue(input, address); }
function rangeHasNumber(range: { start: Address; end: Address }): boolean { for (let row = range.start.row; row <= range.end.row; row += 1) for (let column = range.start.column; column <= range.end.column; column += 1) { const value = valueAt({ row, column }).trim(); if (value && Number.isFinite(Number(value))) return true; } return false; }
function cloneCells(source: Map<string, Cell>): Map<string, Cell> { return new Map([...source].map(([coordinates, cell]) => [coordinates, { ...cell }])); }
function clonePivots(source: Map<string, PivotLayout>): Map<string, PivotLayout> { return new Map([...source].map(([origin, layout]) => [origin, { ...layout }])); }
function cloneCharts(source: Map<string, ChartDefinition>): Map<string, ChartDefinition> { return new Map([...source].map(([id, chart]) => [id, { ...chart }])); }
function snapshotWorkbook(): WorkbookSnapshot { return { cells: cloneCells(cells), pivots: clonePivots(pivotLayouts), charts: cloneCharts(chartDefinitions) }; }
function rememberUndo(): void { undoStack.push(snapshotWorkbook()); if (undoStack.length > 100) undoStack.shift(); redoStack.length = 0; updateHistoryButtons(); }
function restoreWorkbook(snapshot: WorkbookSnapshot): void { calculationVersion += 1; cells.clear(); snapshot.cells.forEach((cell, coordinates) => cells.set(coordinates, { ...cell })); pivotLayouts.clear(); snapshot.pivots.forEach((layout, origin) => pivotLayouts.set(origin, { ...layout })); chartDefinitions.clear(); snapshot.charts.forEach((chart, id) => chartDefinitions.set(id, { ...chart })); activeChartId = undefined; calculatedValues.clear(); syncEditor(); render(); void recalculate(); updateHistoryButtons(); void autosave(); }
function undo(): void { const snapshot = undoStack.pop(); if (!snapshot) return; redoStack.push(snapshotWorkbook()); restoreWorkbook(snapshot); status.textContent = "Undo"; }
function redo(): void { const snapshot = redoStack.pop(); if (!snapshot) return; undoStack.push(snapshotWorkbook()); restoreWorkbook(snapshot); status.textContent = "Redo"; }
function updateHistoryButtons(): void { required<HTMLButtonElement>("undo").disabled = undoStack.length === 0; required<HTMLButtonElement>("redo").disabled = redoStack.length === 0; }
function toggleStyle(style: "bold" | "italic"): void { const existing = getCell(selected); if (!existing) return; rememberUndo(); cells.set(key(selected), { ...existing, [style]: !existing[style] }); render(); status.textContent = `${style === "bold" ? "Bold" : "Italic"} toggled`; }
function insertAutoSum(): void { if (selected.row === 0) { status.textContent = "Select a cell below the values to AutoSum."; return; } rememberUndo(); const range = `${columnName(selected.column)}1:${columnName(selected.column)}${selected.row}`; cells.set(key(selected), { ...getCell(selected), input: `=SUM(${range})` }); syncEditor(); render(); status.textContent = `Inserted SUM(${range})`; void recalculate(); void autosave(); }
function createPivotTable(): void { const existing = pivotLayouts.get(key(selected)); pivotDialogTitle.textContent = existing ? "Edit PivotTable" : "Create PivotTable"; pivotRows.value = existing?.rows ?? ""; pivotColumns.value = existing?.columns ?? ""; pivotValues.value = existing?.values ?? ""; pivotSlicer.value = existing?.slicerRange ?? ""; pivotDialog.showModal(); pivotRows.focus(); }
function formulaTextLiteral(value: string): string { return `"${value.replaceAll("\"", "\"\"")}"`; }
function pivotFormula(layout: PivotLayout): string { const fields = [layout.rows, layout.columns, layout.values]; if (layout.slicerRange && layout.slicerValue !== undefined) fields.push(layout.slicerRange, formulaTextLiteral(layout.slicerValue)); return `=PIVOTBY(${fields.join(",")})`; }
function submitPivotTable(event: SubmitEvent): void { event.preventDefault(); const rowRange = pivotRows.value.trim(); const columnRange = pivotColumns.value.trim(); const valueRange = pivotValues.value.trim(); const slicerRange = pivotSlicer.value.trim(); const parsed = [rowRange, columnRange, valueRange].map(parseRange); if (parsed.some((range) => !range)) { status.textContent = "PivotTable ranges must use A1 notation, for example A2:A20."; return; } const [rowSource, columnSource, valueSource] = parsed as [{ start: Address; end: Address }, { start: Address; end: Address }, { start: Address; end: Address }]; const slicerSource = slicerRange ? parseRange(slicerRange) : undefined; if ((slicerRange && !slicerSource) || ![rowSource, columnSource, valueSource, ...(slicerSource ? [slicerSource] : [])].every((range) => rangeCellCount(range) === rangeCellCount(rowSource))) { status.textContent = "PivotTable and slicer ranges must contain the same number of cells."; return; } if (!rangeHasNumber(valueSource)) { status.textContent = "The numeric-values range has no numbers. For a two-column label/value list, use Chart instead."; return; } pivotDialog.close(); rememberUndo(); const previous = pivotLayouts.get(key(selected)); const layout: PivotLayout = { origin: addressName(selected), rows: rowRange, columns: columnRange, values: valueRange, ...(slicerRange ? { slicerRange, ...(previous?.slicerRange === slicerRange && previous.slicerValue !== undefined ? { slicerValue: previous.slicerValue } : {}) } : {}) }; pivotLayouts.set(key(selected), layout); cells.set(key(selected), { ...getCell(selected), input: pivotFormula(layout) }); syncEditor(); render(); status.textContent = previous ? "PivotTable updated" : "PivotTable created"; void recalculate(); void autosave(); }
function createSlicer(): void { const layout = pivotLayouts.get(key(selected)); if (!layout) { status.textContent = "Select the PivotTable formula cell, then choose Slicer."; return; } if (!layout.slicerRange) { status.textContent = "Edit this PivotTable and provide a Slicer field first."; return; } const range = parseRange(layout.slicerRange); if (!range) { status.textContent = "This PivotTable's slicer field is invalid."; return; } const values = new Map<string, string>(); for (let row = range.start.row; row <= range.end.row; row += 1) for (let column = range.start.column; column <= range.end.column; column += 1) { const value = valueAt({ row, column }); if (value) values.set(value.toLocaleUpperCase(), value); } if (!values.size) { status.textContent = "The slicer field has no values."; return; } slicerValues.replaceChildren(); const all = document.createElement("option"); all.value = ""; all.textContent = "All items"; slicerValues.append(all); [...values.values()].sort((left, right) => left.localeCompare(right)).forEach((value) => { const option = document.createElement("option"); option.value = value; option.textContent = value; slicerValues.append(option); }); slicerValues.value = layout.slicerValue ?? ""; slicerDescription.textContent = `Filter ${addressName(selected)} using ${layout.slicerRange}.`; slicerDialog.showModal(); slicerValues.focus(); }
function submitSlicer(event: SubmitEvent): void { event.preventDefault(); const layout = pivotLayouts.get(key(selected)); if (!layout?.slicerRange) { slicerDialog.close(); return; } const selectedValue = slicerValues.value; const { slicerValue: _slicerValue, ...base } = layout; const updated: PivotLayout = selectedValue ? { ...base, slicerValue: selectedValue } : base; if (pivotFormula(updated) !== pivotFormula(layout)) rememberUndo(); pivotLayouts.set(key(selected), updated); cells.set(key(selected), { ...getCell(selected), input: pivotFormula(updated) }); slicerDialog.close(); calculatedValues.clear(); syncEditor(); render(); status.textContent = selectedValue ? `PivotTable filtered to ${selectedValue}` : "PivotTable filter cleared"; void recalculate(); void autosave(); }
function createColumnChart(): void { chartRange.value = ""; chartRangeDialog.showModal(); chartRange.focus(); }
function chartData(range: string): Array<{ label: string; value: number }> { const parsed = parseRange(range); if (!parsed || parsed.start.column + 1 !== parsed.end.column || parsed.end.row - parsed.start.row > 500) return []; const data = []; for (let row = parsed.start.row; row <= parsed.end.row; row += 1) { const label = valueAt({ row, column: parsed.start.column }); const value = Number(valueAt({ row, column: parsed.start.column + 1 })); if (label && Number.isFinite(value)) data.push({ label, value }); } return data; }
function submitColumnChart(event: SubmitEvent): void { event.preventDefault(); const range = chartRange.value.trim(); if (!parseRange(range)) { status.textContent = "A chart range must use A1 notation, for example A1:B8."; return; } const data = chartData(range); if (!data.length) { status.textContent = "A chart needs exactly two columns, up to 501 rows, and label/value pairs."; return; } chartRangeDialog.close(); rememberUndo(); const id = `chart-${Date.now()}`; const definition: ChartDefinition = { id, range, type: "column", title: "Column chart", showDataLabels: false }; chartDefinitions.set(id, definition); activeChartId = id; renderChart(definition, data); chartDialog.showModal(); void autosave(); }
function updateChart(): void { const definition = activeChartId ? chartDefinitions.get(activeChartId) : undefined; if (!definition) return; const nextType = chartType.value; const range = chartSourceRange.value.trim(); if (!["column", "bar", "line", "pie"].includes(nextType) || !parseRange(range)) { status.textContent = "Use a valid two-column source range, for example A1:B8."; return; } const next = { ...definition, range, type: nextType as ChartType, title: chartTitleInput.value.trim() || "Chart", showDataLabels: chartDataLabels.checked }; const data = chartData(next.range); if (!data.length) { status.textContent = "This chart's source range needs label/value pairs in exactly two columns."; return; } if (next.range !== definition.range || next.type !== definition.type || next.title !== definition.title || next.showDataLabels !== definition.showDataLabels) { rememberUndo(); chartDefinitions.set(next.id, next); } renderChart(next, data); status.textContent = "Chart updated"; void autosave(); }
function populateChartManager(): void { chartManagerList.replaceChildren(); [...chartDefinitions.values()].forEach((chart) => { const option = document.createElement("option"); option.value = chart.id; option.textContent = `${chart.title} · ${chart.range}`; chartManagerList.append(option); }); }
function manageCharts(): void { if (!chartDefinitions.size) { status.textContent = "Create a chart first."; return; } populateChartManager(); chartManagerDialog.showModal(); chartManagerList.focus(); }
function openManagedChart(): void { const definition = chartDefinitions.get(chartManagerList.value); if (!definition) return; const data = chartData(definition.range); if (!data.length) { status.textContent = "This chart's source range no longer has label/value pairs."; return; } activeChartId = definition.id; chartManagerDialog.close(); renderChart(definition, data); chartDialog.showModal(); }
function deleteManagedChart(): void { const id = chartManagerList.value; if (!chartDefinitions.has(id)) return; rememberUndo(); chartDefinitions.delete(id); activeChartId = activeChartId === id ? undefined : activeChartId; if (!chartDefinitions.size) { chartManagerDialog.close(); status.textContent = "Chart deleted"; void autosave(); return; } populateChartManager(); status.textContent = "Chart deleted"; void autosave(); }
function createComment(): void { commentCell.textContent = `Comment for ${addressName(selected)}`; commentText.value = getCell(selected)?.comment ?? ""; commentDialog.showModal(); commentText.focus(); }
function submitComment(event: SubmitEvent): void { event.preventDefault(); const comment = commentText.value.trim(); const existing = getCell(selected); if (!existing && !comment) { commentDialog.close(); return; } rememberUndo(); if (comment) cells.set(key(selected), { ...existing, input: existing?.input ?? "", comment }); else if (existing?.input) { const { comment: _comment, ...withoutComment } = existing; cells.set(key(selected), withoutComment); } else cells.delete(key(selected)); commentDialog.close(); render(); status.textContent = comment ? `Comment saved for ${addressName(selected)}` : `Comment removed from ${addressName(selected)}`; void autosave(); }
function rangeHasOnlyNumbers(range: { start: Address; end: Address }): boolean { let count = 0; for (let row = range.start.row; row <= range.end.row; row += 1) for (let column = range.start.column; column <= range.end.column; column += 1) { const value = valueAt({ row, column }).trim(); if (!value || !Number.isFinite(Number(value))) return false; count += 1; } return count > 0; }
function createForecast(): void { forecastXRange.value = ""; forecastYRange.value = ""; forecastStart.value = ""; forecastCount.value = "6"; forecastStep.value = "1"; forecastDialog.showModal(); forecastXRange.focus(); }
function submitForecast(event: SubmitEvent): void { event.preventDefault(); const xRange = forecastXRange.value.trim(); const yRange = forecastYRange.value.trim(); const x = parseRange(xRange); const y = parseRange(yRange); const start = Number(forecastStart.value); const count = Number(forecastCount.value); const step = Number(forecastStep.value); if (!x || !y || rangeCellCount(x) !== rangeCellCount(y) || !rangeHasOnlyNumbers(x) || !rangeHasOnlyNumbers(y)) { status.textContent = "Forecast needs equal-length X and Y ranges containing only numbers."; return; } if (!Number.isFinite(start) || !Number.isInteger(count) || count < 1 || count > 1000 || !Number.isFinite(step)) { status.textContent = "Enter a valid first X, 1–1000 periods, and numeric step."; return; } forecastDialog.close(); rememberUndo(); pivotLayouts.delete(key(selected)); cells.set(key(selected), { ...getCell(selected), input: `=FORECAST.LINEAR(SEQUENCE(${count},1,${start},${step}),${yRange},${xRange})` }); calculatedValues.clear(); syncEditor(); render(); status.textContent = "Forecast formula created"; void recalculate(); void autosave(); }
function createSolver(): void { solverTarget.value = getCell(selected)?.input.startsWith("=") ? addressName(selected) : ""; solverChanging.value = ""; solverObjective.value = "value"; solverGoal.value = "0"; solverMinimum.value = ""; solverMaximum.value = ""; solverGoalLabel.hidden = false; solverDialog.showModal(); solverTarget.focus(); }
function calculationInputs(overrides: Map<string, string> = new Map()): Array<{ address: string; input: string }> { const inputs = [...cells.entries()].map(([coordinates, cell]) => { const [row, column] = coordinates.split(":").map(Number); return { address: addressName({ row: row ?? 0, column: column ?? 0 }), input: overrides.get(coordinates) ?? cell.input }; }); overrides.forEach((input, coordinates) => { if (cells.has(coordinates)) return; const [row, column] = coordinates.split(":").map(Number); inputs.push({ address: addressName({ row: row ?? 0, column: column ?? 0 }), input }); }); return inputs; }
async function evaluatedNumber(address: Address, changing: Address, value: number): Promise<number> { const values = await window.fnext.calculate(calculationInputs(new Map([[key(changing), String(value)]]))); const result = Number(values[addressName(address)]); if (!Number.isFinite(result)) throw new Error(`${addressName(address)} did not calculate to a number.`); return result; }
function optionalNumber(input: HTMLInputElement): number | undefined { const value = input.value.trim(); if (!value) return undefined; const number = Number(value); return Number.isFinite(number) ? number : undefined; }
function constrain(value: number, minimum: number | undefined, maximum: number | undefined): number { return Math.min(maximum ?? Number.POSITIVE_INFINITY, Math.max(minimum ?? Number.NEGATIVE_INFINITY, value)); }
async function submitSolver(event: SubmitEvent): Promise<void> { event.preventDefault(); const target = parseAddress(solverTarget.value); const changing = parseAddress(solverChanging.value); const objective = solverObjective.value; const goal = Number(solverGoal.value); const minimum = optionalNumber(solverMinimum); const maximum = optionalNumber(solverMaximum); const changingInput = changing ? getCell(changing)?.input : undefined; if (!target || !changing || !getCell(target)?.input.startsWith("=") || changingInput === undefined || changingInput.startsWith("=") || !Number.isFinite(Number(changingInput))) { status.textContent = "Solver needs a formula target and a separate numeric changing cell."; return; } if (!["value", "max", "min"].includes(objective) || (objective === "value" && !Number.isFinite(goal)) || (solverMinimum.value && minimum === undefined) || (solverMaximum.value && maximum === undefined) || (minimum !== undefined && maximum !== undefined && minimum > maximum)) { status.textContent = "Check the objective and optional limits."; return; } solverDialog.close(); status.textContent = "Solving…"; try { let bestX = constrain(Number(changingInput), minimum, maximum); let bestY = await evaluatedNumber(target, changing, bestX); if (objective === "value") { const tolerance = 1e-8 * Math.max(1, Math.abs(goal)); let trialX = constrain(bestX + Math.max(Math.abs(bestX) * 0.01, 1), minimum, maximum); let trialY = await evaluatedNumber(target, changing, trialX); for (let iteration = 0; iteration < 32 && Math.abs(bestY - goal) > tolerance; iteration += 1) { const denominator = trialY - bestY; let nextX = denominator === 0 ? bestX + Math.max(Math.abs(bestX) * 0.01, 1) : trialX - ((trialY - goal) * (trialX - bestX)) / denominator; nextX = constrain(nextX, minimum, maximum); if (!Number.isFinite(nextX) || nextX === trialX) break; bestX = trialX; bestY = trialY; trialX = nextX; trialY = await evaluatedNumber(target, changing, trialX); } bestX = trialX; bestY = trialY; if (Math.abs(bestY - goal) > tolerance) throw new Error("Solver could not reach the target within 32 iterations."); } else { let step = Math.max(Math.abs(bestX) * 0.1, 1); for (let iteration = 0; iteration < 48 && step > 1e-9; iteration += 1) { const candidates = [constrain(bestX - step, minimum, maximum), constrain(bestX + step, minimum, maximum)].filter((candidate, index, all) => candidate !== bestX && all.indexOf(candidate) === index); const outcomes = await Promise.all(candidates.map(async (candidate) => ({ x: candidate, y: await evaluatedNumber(target, changing, candidate) }))); const next = outcomes.sort((left, right) => objective === "max" ? right.y - left.y : left.y - right.y)[0]; const improves = next && (objective === "max" ? next.y > bestY : next.y < bestY); if (next && improves) { bestX = next.x; bestY = next.y; } else step /= 2; } }
    rememberUndo(); cells.set(key(changing), { ...getCell(changing), input: String(bestX) }); calculatedValues.clear(); syncEditor(); render(); status.textContent = `Solver set ${addressName(changing)} to ${bestX} (${addressName(target)} = ${bestY})`; void recalculate(); void autosave();
  } catch (error) { status.textContent = error instanceof Error ? error.message : "Solver failed."; } }
function worksheetDocument(sheet: WorksheetState): object { return { id: sheet.id, name: sheet.name, cells: [...sheet.cells.entries()].map(([coordinates, cell]) => ({ address: addressName({ row: Number(coordinates.split(":")[0]), column: Number(coordinates.split(":")[1]) }), ...cell })), pivots: [...sheet.pivots.values()], charts: [...sheet.charts.values()] }; }
function workbookDocument(): string { return JSON.stringify({ version: 2, activeSheetId, sheets: [...worksheets.values()].map(worksheetDocument) }); }
function decodeWorksheet(item: unknown, fallbackId: string, fallbackName: string): WorksheetState { if (!item || typeof item !== "object") throw new Error("Workbook contains an invalid worksheet."); const raw = item as { id?: unknown; name?: unknown; cells?: unknown; pivots?: unknown; charts?: unknown }; const id = typeof raw.id === "string" && /^[A-Za-z0-9_-]{1,64}$/.test(raw.id) ? raw.id : fallbackId; const name = typeof raw.name === "string" && raw.name.trim().length > 0 && raw.name.length <= 31 ? raw.name.trim() : fallbackName; if (!Array.isArray(raw.cells) || !Array.isArray(raw.pivots) || !Array.isArray(raw.charts)) throw new Error("Workbook contains an invalid worksheet."); const sheet = makeWorksheet(id, name); for (const item of raw.cells) { if (!item || typeof item !== "object") throw new Error("Workbook contains an invalid cell."); const cell = item as { address?: unknown; input?: unknown; bold?: unknown; italic?: unknown; comment?: unknown }; const address = typeof cell.address === "string" ? parseAddress(cell.address) : null; if (!address || typeof cell.input !== "string" || cell.input.length > 32_767 || (cell.comment !== undefined && (typeof cell.comment !== "string" || cell.comment.length > 2_000)) || sheet.cells.has(key(address))) throw new Error("Workbook contains an invalid cell."); sheet.cells.set(key(address), { input: cell.input, ...(cell.bold === true ? { bold: true } : {}), ...(cell.italic === true ? { italic: true } : {}), ...(typeof cell.comment === "string" && cell.comment ? { comment: cell.comment } : {}) }); }
  for (const item of raw.pivots) { if (!item || typeof item !== "object") throw new Error("Workbook contains an invalid PivotTable."); const pivot = item as PivotLayout; const origin = parseAddress(pivot.origin); const slicerIsValid = pivot.slicerRange === undefined || (typeof pivot.slicerRange === "string" && Boolean(parseRange(pivot.slicerRange))); if (!origin || ![pivot.rows, pivot.columns, pivot.values].every((range) => typeof range === "string" && parseRange(range)) || !slicerIsValid || (pivot.slicerValue !== undefined && typeof pivot.slicerValue !== "string") || sheet.pivots.has(key(origin))) throw new Error("Workbook contains an invalid PivotTable."); sheet.pivots.set(key(origin), { origin: pivot.origin, rows: pivot.rows, columns: pivot.columns, values: pivot.values, ...(pivot.slicerRange ? { slicerRange: pivot.slicerRange } : {}), ...(pivot.slicerValue !== undefined ? { slicerValue: pivot.slicerValue } : {}) }); }
  for (const item of raw.charts) { if (!item || typeof item !== "object") throw new Error("Workbook contains an invalid chart."); const chart = item as ChartDefinition; if (typeof chart.id !== "string" || !/^[A-Za-z0-9_-]{1,80}$/.test(chart.id) || sheet.charts.has(chart.id) || !parseRange(chart.range) || !["column", "bar", "line", "pie"].includes(chart.type) || typeof chart.title !== "string" || chart.title.length > 80 || typeof chart.showDataLabels !== "boolean") throw new Error("Workbook contains an invalid chart."); sheet.charts.set(chart.id, { ...chart }); }
  return sheet; }
function loadWorkbookDocument(content: string): void { let parsed: { version?: unknown; activeSheetId?: unknown; sheets?: unknown; cells?: unknown; pivots?: unknown; charts?: unknown }; try { parsed = JSON.parse(content) as typeof parsed; } catch { throw new Error("This Fnext workbook is malformed."); } let nextSheets: WorksheetState[]; if (parsed.version === 1) nextSheets = [decodeWorksheet({ id: "sheet-1", name: "Sheet1", cells: parsed.cells, pivots: parsed.pivots, charts: parsed.charts }, "sheet-1", "Sheet1")]; else if (parsed.version === 2 && Array.isArray(parsed.sheets) && parsed.sheets.length > 0 && parsed.sheets.length <= 255) nextSheets = parsed.sheets.map((sheet, index) => decodeWorksheet(sheet, `sheet-${index + 1}`, `Sheet${index + 1}`)); else throw new Error("Unsupported Fnext workbook content."); if (new Set(nextSheets.map((sheet) => sheet.id)).size !== nextSheets.length || new Set(nextSheets.map((sheet) => sheet.name.toLocaleUpperCase())).size !== nextSheets.length) throw new Error("Workbook has duplicate worksheets."); const chosenId = typeof parsed.activeSheetId === "string" && nextSheets.some((sheet) => sheet.id === parsed.activeSheetId) ? parsed.activeSheetId : nextSheets[0]?.id; const chosen = chosenId ? nextSheets.find((sheet) => sheet.id === chosenId) : undefined; if (!chosen) throw new Error("Workbook does not contain a usable worksheet."); calculationVersion += 1; worksheets.clear(); nextSheets.forEach((sheet) => worksheets.set(sheet.id, sheet)); activeSheetId = chosen.id; cells = chosen.cells; calculatedValues = chosen.calculatedValues; pivotLayouts = chosen.pivots; chartDefinitions = chosen.charts; activeChartId = undefined; undoStack.length = 0; redoStack.length = 0; selected = { row: 0, column: 0 }; syncEditor(); renderSheetTabs(); render(); updateHistoryButtons(); void recalculate(); }
async function saveFnextWorkbook(password?: string): Promise<void> { try { const suggested = filename.replace(/\.(csv|fnext|xls|xlsb|xlsx)$/i, "") + ".fnext"; const security = await window.fnext.saveWorkbook(suggested, workbookDocument(), password); if (!security) { status.textContent = "Save cancelled"; return; } filename = suggested; documentName.textContent = suggested.replace(/\.fnext$/i, ""); status.textContent = security === "encrypted-and-signed" ? "Encrypted and signed workbook saved" : "Signed Fnext workbook saved"; } catch (error) { status.textContent = error instanceof Error ? error.message : "Could not save Fnext workbook"; } }
async function openFnextWorkbook(password?: string): Promise<void> { try { const file = await window.fnext.openWorkbook(password); if (!file) return; loadWorkbookDocument(file.content); filename = file.name; documentName.textContent = file.name.replace(/\.fnext$/i, ""); status.textContent = file.security === "encrypted-and-signed" ? "Opened encrypted, signature-verified workbook" : file.security === "signed" ? "Opened signature-verified workbook" : "Opened unsigned workbook"; } catch (error) { status.textContent = error instanceof Error ? error.message : "Could not open Fnext workbook"; } }
async function importLegacyWorkbook(): Promise<void> { try { const imported = await window.fnext.openLegacyWorkbook(); if (!imported) return; loadWorkbookDocument(JSON.stringify({ version: 2, sheets: imported.sheets.map((sheet, index) => ({ id: `legacy-${index + 1}`, name: sheet.name, cells: sheet.cells, pivots: [], charts: [] })) })); filename = imported.name; documentName.textContent = imported.name; status.textContent = `Imported ${imported.sheets.length} worksheet${imported.sheets.length === 1 ? "" : "s"} from ${imported.sourceFormat.toUpperCase()} — save as .fnext to preserve edits.`; } catch (error) { status.textContent = error instanceof Error ? error.message : "Could not import legacy workbook"; } }
function submitSecureSave(event: SubmitEvent): void { event.preventDefault(); if (securePassword.value !== securePasswordConfirm.value) { status.textContent = "The passwords do not match."; return; } const password = securePassword.value; securePassword.value = ""; securePasswordConfirm.value = ""; secureSaveDialog.close(); void saveFnextWorkbook(password); }
function submitSecureOpen(event: SubmitEvent): void { event.preventDefault(); const password = secureOpenPassword.value; secureOpenPassword.value = ""; secureOpenDialog.close(); void openFnextWorkbook(password); }

function resizeCanvas(): void {
  const ratio = window.devicePixelRatio || 1;
  const { clientWidth, clientHeight } = viewport;
  canvas.width = Math.ceil(clientWidth * ratio); canvas.height = Math.ceil(clientHeight * ratio);
  canvas.style.width = `${clientWidth}px`; canvas.style.height = `${clientHeight}px`;
}

function render(): void {
  const ratio = window.devicePixelRatio || 1;
  canvas.style.transform = `translate(${viewport.scrollLeft}px, ${viewport.scrollTop}px)`;
  const context = canvas.getContext("2d");
  if (!context) return;
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  const width = viewport.clientWidth; const height = viewport.clientHeight;
  context.clearRect(0, 0, width, height); context.fillStyle = "#fff"; context.fillRect(0, 0, width, height);
  const firstColumn = Math.max(0, Math.floor((viewport.scrollLeft - ROW_HEADER_WIDTH) / COLUMN_WIDTH));
  const firstRow = Math.max(0, Math.floor((viewport.scrollTop - COLUMN_HEADER_HEIGHT) / ROW_HEIGHT));
  const lastColumn = Math.min(MAX_COLUMNS - 1, firstColumn + Math.ceil(width / COLUMN_WIDTH) + 1);
  const lastRow = Math.min(MAX_ROWS - 1, firstRow + Math.ceil(height / ROW_HEIGHT) + 1);
  context.fillStyle = "#f6f7f9"; context.fillRect(0, 0, width, COLUMN_HEADER_HEIGHT); context.fillRect(0, 0, ROW_HEADER_WIDTH, height);
  context.strokeStyle = "#e4e7ec"; context.lineWidth = 1; context.font = "12px system-ui, sans-serif"; context.textBaseline = "middle";
  for (let column = firstColumn; column <= lastColumn; column += 1) { const x = ROW_HEADER_WIDTH + column * COLUMN_WIDTH - viewport.scrollLeft; context.beginPath(); context.moveTo(x + 0.5, 0); context.lineTo(x + 0.5, height); context.stroke(); context.fillStyle = "#5b6472"; context.textAlign = "center"; context.fillText(columnName(column), x + COLUMN_WIDTH / 2, COLUMN_HEADER_HEIGHT / 2); }
  for (let row = firstRow; row <= lastRow; row += 1) { const y = COLUMN_HEADER_HEIGHT + row * ROW_HEIGHT - viewport.scrollTop; context.beginPath(); context.moveTo(0, y + 0.5); context.lineTo(width, y + 0.5); context.stroke(); context.fillStyle = "#5b6472"; context.textAlign = "right"; context.fillText(String(row + 1), ROW_HEADER_WIDTH - 8, y + ROW_HEIGHT / 2); }
  context.fillStyle = "#182230"; context.textAlign = "left";
  for (let row = firstRow; row <= lastRow; row += 1) for (let column = firstColumn; column <= lastColumn; column += 1) { const address = { row, column }; const cell = getCell(address); const input = cell?.input ?? ""; const value = input ? displayValue(input, address) : calculatedValues.get(key(address)); if (!value && !cell?.comment) continue; const x = ROW_HEADER_WIDTH + column * COLUMN_WIDTH - viewport.scrollLeft; const y = COLUMN_HEADER_HEIGHT + row * ROW_HEIGHT - viewport.scrollTop; context.save(); context.font = `${cell?.bold ? "600 " : ""}${cell?.italic ? "italic " : ""}12px system-ui, sans-serif`; context.beginPath(); context.rect(x + 4, y + 1, COLUMN_WIDTH - 8, ROW_HEIGHT - 2); context.clip(); if (value) context.fillText(value, x + 5, y + ROW_HEIGHT / 2); context.restore(); if (cell?.comment) { context.fillStyle = "#e04f5f"; context.beginPath(); context.moveTo(x + COLUMN_WIDTH - 9, y + 1); context.lineTo(x + COLUMN_WIDTH - 1, y + 1); context.lineTo(x + COLUMN_WIDTH - 1, y + 9); context.fill(); context.fillStyle = "#182230"; } }
  const x = ROW_HEADER_WIDTH + selected.column * COLUMN_WIDTH - viewport.scrollLeft; const y = COLUMN_HEADER_HEIGHT + selected.row * ROW_HEIGHT - viewport.scrollTop;
  context.strokeStyle = "#207245"; context.lineWidth = 2; context.strokeRect(x + 1, y + 1, COLUMN_WIDTH - 2, ROW_HEIGHT - 2); context.fillStyle = "#207245"; context.fillRect(x + COLUMN_WIDTH - 4, y + ROW_HEIGHT - 4, 5, 5);
}

function selectFromPointer(event: PointerEvent): void { if (event.target === editor) return; if (editing) commit(editor.value); const bounds = canvas.getBoundingClientRect(); const column = Math.floor((event.clientX - bounds.left + viewport.scrollLeft - ROW_HEADER_WIDTH) / COLUMN_WIDTH); const row = Math.floor((event.clientY - bounds.top + viewport.scrollTop - COLUMN_HEADER_HEIGHT) / ROW_HEIGHT); if (row < 0 || column < 0) return; selected = { row, column }; syncEditor(); render(); viewport.focus(); }
function startEditing(): void { editing = true; const x = ROW_HEADER_WIDTH + selected.column * COLUMN_WIDTH - viewport.scrollLeft; const y = COLUMN_HEADER_HEIGHT + selected.row * ROW_HEIGHT - viewport.scrollTop; editor.value = getCell(selected)?.input ?? ""; editor.style.left = `${x + 1}px`; editor.style.top = `${y + 1}px`; editor.style.width = `${COLUMN_WIDTH - 2}px`; editor.style.height = `${ROW_HEIGHT - 2}px`; editor.hidden = false; editor.focus(); editor.select(); }
function stopEditing(): void { editing = false; editor.hidden = true; }
function commit(input: string): void { const previous = getCell(selected); if ((previous?.input ?? "") !== input) rememberUndo(); if (input) cells.set(key(selected), { ...previous, input }); else if (previous?.comment) cells.set(key(selected), { comment: previous.comment, input: "" }); else cells.delete(key(selected)); if (input !== previous?.input) pivotLayouts.delete(key(selected)); calculatedValues.clear(); stopEditing(); syncEditor(); render(); status.textContent = `${addressName(selected)} updated`; void recalculate(); void autosave(); }
function clearSelected(): void { if (!getCell(selected)) return; rememberUndo(); cells.delete(key(selected)); pivotLayouts.delete(key(selected)); calculatedValues.clear(); stopEditing(); syncEditor(); render(); status.textContent = `${addressName(selected)} cleared`; void recalculate(); void autosave(); }
function syncEditor(): void { nameBox.value = addressName(selected); formulaBar.value = getCell(selected)?.input ?? ""; }
function revealSelected(): void { const x = ROW_HEADER_WIDTH + selected.column * COLUMN_WIDTH; const y = COLUMN_HEADER_HEIGHT + selected.row * ROW_HEIGHT; if (x < viewport.scrollLeft || x + COLUMN_WIDTH > viewport.scrollLeft + viewport.clientWidth) viewport.scrollLeft = Math.max(0, x - ROW_HEADER_WIDTH); if (y < viewport.scrollTop || y + ROW_HEIGHT > viewport.scrollTop + viewport.clientHeight) viewport.scrollTop = Math.max(0, y - COLUMN_HEADER_HEIGHT); }
function handleKeyboard(event: KeyboardEvent): void {
  // The in-cell editor lives inside the viewport, so its keyboard events
  // bubble here. Edit-mode keys must be left entirely to the native input.
  if (editing || event.target === editor) return;
  if (event.metaKey || event.ctrlKey) {
    if (event.key.toLowerCase() === "z") {
      event.preventDefault();
      if (event.shiftKey) redo(); else undo();
      return;
    }
    if (event.key.toLowerCase() === "y") {
      event.preventDefault();
      redo();
      return;
    }
  }
  if (event.key === "F2" || event.key === "Enter") {
    event.preventDefault();
    startEditing();
    return;
  }
  if (event.key === "Delete" || event.key === "Backspace") {
    event.preventDefault();
    clearSelected();
    return;
  }
  const delta: Record<string, [number, number]> = {
    ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1], Tab: [0, event.shiftKey ? -1 : 1]
  };
  const move = delta[event.key];
  if (move) {
    event.preventDefault();
    selected = { row: Math.max(0, selected.row + move[0]), column: Math.max(0, selected.column + move[1]) };
    revealSelected();
    syncEditor();
    render();
  } else if (event.key.length === 1 && !event.metaKey && !event.ctrlKey && !event.altKey) {
    event.preventDefault();
    startEditing();
    editor.value = event.key;
  }
}
function displayValue(input: string, address?: Address): string { return input.startsWith("=") ? calculatedValues.get(key(address ?? selected)) ?? input : input; }
function seedWorkbook(): void { const examples: Array<[string, string]> = [["A1", "Fnext Sheets"], ["A3", "Type in any cell"], ["A4", "The native Rust engine handles calculation."], ["C3", "=SUM(1,2,3)"]]; examples.forEach(([address, input]) => { const parsed = parseAddress(address); if (parsed) cells.set(key(parsed), { input }); }); syncEditor(); }
function parseCsv(content: string): string[][] { const rows: string[][] = [[]]; let field = ""; let quoted = false; for (let index = 0; index < content.length; index += 1) { const character = content[index]; const next = content[index + 1]; if (character === '"' && quoted && next === '"') { field += character; index += 1; } else if (character === '"') quoted = !quoted; else if (character === "," && !quoted) { rows.at(-1)?.push(field); field = ""; } else if (character === "\n" && !quoted) { if (field.endsWith("\r")) field = field.slice(0, -1); rows.at(-1)?.push(field); rows.push([]); field = ""; } else field += character; } if (field || rows.at(-1)?.length) rows.at(-1)?.push(field); return rows.filter((row) => row.length); }
function sanitizeCsvInput(input: string): string { return /^[=+\-@]/.test(input) ? `'${input}` : input; }
function populateFromCsv(content: string, protectFormulaInjection: boolean): void { cells.clear(); parseCsv(content).forEach((row, rowIndex) => row.forEach((input, column) => { const value = protectFormulaInjection ? sanitizeCsvInput(input) : input; if (value) cells.set(key({ row: rowIndex, column }), { input: value }); })); }
function toCsv(): string { let maxRow = 0; let maxColumn = 0; cells.forEach((_cell, coordinates) => { const [row, column] = coordinates.split(":").map(Number); maxRow = Math.max(maxRow, row ?? 0); maxColumn = Math.max(maxColumn, column ?? 0); }); const records: string[] = []; for (let row = 0; row <= maxRow; row += 1) { const record: string[] = []; for (let column = 0; column <= maxColumn; column += 1) { const input = getCell({ row, column })?.input ?? ""; record.push(/[",\r\n]/.test(input) ? `"${input.replaceAll('"', '""')}"` : input); } records.push(record.join(",")); } return records.join("\r\n"); }
function renderChart(definition: ChartDefinition, data: Array<{ label: string; value: number }>): void { chartTitle.textContent = definition.title; chartType.value = definition.type; chartSourceRange.value = definition.range; chartTitleInput.value = definition.title; chartDataLabels.checked = definition.showDataLabels; const context = chartCanvas.getContext("2d"); if (!context) return; const width = chartCanvas.width; const height = chartCanvas.height; const colors = ["#207245", "#4f8ecb", "#f29d49", "#9b6cc2", "#dc6173", "#5e9f98", "#c7a63a"]; context.clearRect(0, 0, width, height); context.fillStyle = "#fff"; context.fillRect(0, 0, width, height); context.fillStyle = "#182230"; context.font = "600 16px system-ui, sans-serif"; context.textAlign = "center"; context.fillText(definition.title, width / 2, 26);
  if (definition.type === "pie") { const total = data.reduce((sum, point) => sum + Math.max(0, point.value), 0); if (total <= 0) { context.font = "14px system-ui, sans-serif"; context.fillText("Pie charts need at least one positive value", width / 2, height / 2); return; } let start = -Math.PI / 2; const centerX = width / 2; const centerY = height / 2 + 8; const radius = Math.min(width, height) * 0.31; data.forEach((point, index) => { const angle = (Math.max(0, point.value) / total) * Math.PI * 2; context.fillStyle = colors[index % colors.length] ?? "#207245"; context.beginPath(); context.moveTo(centerX, centerY); context.arc(centerX, centerY, radius, start, start + angle); context.closePath(); context.fill(); const middle = start + angle / 2; context.fillStyle = "#fff"; context.font = "600 11px system-ui, sans-serif"; context.textAlign = "center"; context.fillText(definition.showDataLabels ? `${point.label}: ${point.value}` : point.label, centerX + Math.cos(middle) * radius * 0.63, centerY + Math.sin(middle) * radius * 0.63); start += angle; }); return; }
  const padding = { top: 48, right: 24, bottom: 70, left: 58 }; const plotWidth = width - padding.left - padding.right; const plotHeight = height - padding.top - padding.bottom; const max = Math.max(...data.map((point) => point.value), 0); const min = Math.min(...data.map((point) => point.value), 0); const span = max - min || 1; const xFor = (index: number): number => padding.left + ((index + 0.5) * plotWidth) / data.length; const yFor = (value: number): number => height - padding.bottom - ((value - min) / span) * plotHeight; const zeroY = yFor(0); context.strokeStyle = "#cfd5de"; context.lineWidth = 1; context.beginPath(); context.moveTo(padding.left, padding.top); context.lineTo(padding.left, height - padding.bottom); context.lineTo(width - padding.right, height - padding.bottom); context.stroke(); context.font = "12px system-ui, sans-serif"; context.textAlign = "right"; for (let tick = 0; tick <= 4; tick += 1) { const value = min + (span * tick) / 4; const y = yFor(value); context.strokeStyle = "#eaecf0"; context.beginPath(); context.moveTo(padding.left, y); context.lineTo(width - padding.right, y); context.stroke(); context.fillStyle = "#475467"; context.fillText(String(Number(value.toFixed(2))), padding.left - 8, y + 4); }
  if (definition.type === "line") { context.strokeStyle = colors[0] ?? "#207245"; context.lineWidth = 3; context.beginPath(); data.forEach((point, index) => { const x = xFor(index); const y = yFor(point.value); if (index === 0) context.moveTo(x, y); else context.lineTo(x, y); }); context.stroke(); data.forEach((point, index) => { const x = xFor(index); const y = yFor(point.value); context.fillStyle = colors[0] ?? "#207245"; context.beginPath(); context.arc(x, y, 4, 0, Math.PI * 2); context.fill(); if (definition.showDataLabels) { context.fillStyle = "#182230"; context.textAlign = "center"; context.fillText(String(point.value), x, y - 9); } }); }
  if (definition.type === "column") { const barWidth = Math.max(4, (plotWidth / data.length) * 0.62); data.forEach((point, index) => { const x = xFor(index); const y = yFor(point.value); context.fillStyle = colors[index % colors.length] ?? "#207245"; context.fillRect(x - barWidth / 2, Math.min(y, zeroY), barWidth, Math.abs(zeroY - y)); if (definition.showDataLabels) { context.fillStyle = "#182230"; context.textAlign = "center"; context.fillText(String(point.value), x, Math.min(y, zeroY) - 7); } }); }
  if (definition.type === "bar") { const rowHeight = plotHeight / data.length; const maximum = Math.max(...data.map((point) => Math.abs(point.value)), 1); data.forEach((point, index) => { const y = padding.top + index * rowHeight + rowHeight * 0.18; const barWidth = (Math.abs(point.value) / maximum) * (plotWidth - 108); context.fillStyle = colors[index % colors.length] ?? "#207245"; context.fillRect(padding.left + 96, y, barWidth, rowHeight * 0.64); context.fillStyle = "#475467"; context.textAlign = "right"; context.fillText(point.label.slice(0, 16), padding.left + 88, y + rowHeight * 0.44); if (definition.showDataLabels) { context.fillStyle = "#182230"; context.textAlign = "left"; context.fillText(String(point.value), padding.left + 102 + barWidth, y + rowHeight * 0.44); } }); }
  if (definition.type !== "bar") data.forEach((point, index) => { const x = xFor(index); context.save(); context.translate(x, height - padding.bottom + 12); context.rotate(-Math.PI / 4); context.fillStyle = "#475467"; context.textAlign = "right"; context.fillText(point.label.slice(0, 18), 0, 0); context.restore(); }); }
async function autosave(): Promise<void> { try { const recoveryName = filename.endsWith(".csv") ? filename : "Autosaved Book.csv"; await window.fnext.autosave(recoveryName, toCsv()); status.textContent = "Autosaved locally"; } catch (error) { status.textContent = error instanceof Error ? error.message : "Autosave failed"; } }
async function recoverAutosave(): Promise<void> { try { const recovery = await window.fnext.recoverAutosave(); if (!recovery) return; calculationVersion += 1; populateFromCsv(recovery.content, false); calculatedValues.clear(); filename = recovery.name; documentName.textContent = filename.replace(/\.csv$/i, ""); selected = { row: 0, column: 0 }; syncEditor(); render(); void recalculate(); status.textContent = "Recovered locally autosaved draft"; } catch (error) { status.textContent = error instanceof Error ? error.message : "Could not recover autosaved draft"; } }
async function recalculate(): Promise<void> { const version = ++calculationVersion; const inputs = [...cells.entries()].map(([coordinates, cell]) => { const [row, column] = coordinates.split(":").map(Number); return { address: addressName({ row: row ?? 0, column: column ?? 0 }), input: cell.input }; }); if (!inputs.some((cell) => cell.input.startsWith("="))) return; try { const values = await window.fnext.calculate(inputs); if (version !== calculationVersion) return; Object.entries(values).forEach(([address, value]) => { const parsed = parseAddress(address); if (parsed) calculatedValues.set(key(parsed), value); }); render(); } catch (error) { if (version === calculationVersion) status.textContent = error instanceof Error ? error.message : "Calculation unavailable"; } }
