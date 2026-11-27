import { app, BrowserWindow, dialog, ipcMain, shell } from "electron";
import { execFile, spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { createCipheriv, createDecipheriv, createPublicKey, generateKeyPairSync, randomBytes, scryptSync, sign, verify } from "node:crypto";
import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { basename, dirname, extname, join } from "node:path";
import { promisify } from "node:util";

const MAX_CSV_BYTES = 100 * 1024 * 1024;
const MAX_CALCULATION_CELLS = 100_000;
const MAX_CALCULATION_INPUT_BYTES = 16 * 1024 * 1024;
const MAX_LEGACY_IMPORT_CELLS = 100_000;
const FNEXT_FORMAT = "fnext-workbook";
const FNEXT_VERSION = 1;
type FormulaCell = { address: string; input: string };
type LegacyImport = { sheets: Array<{ name: string; cells: FormulaCell[] }> };
type WorkbookEnvelope = {
  format: typeof FNEXT_FORMAT;
  version: typeof FNEXT_VERSION;
  payload: string;
  encryption?: { algorithm: "AES-256-GCM"; salt: string; iv: string; tag: string };
  signature?: { algorithm: "Ed25519"; publicKey: string; value: string };
};
type PendingCalculation = {
  resolve: (values: Record<string, string>) => void;
  reject: (error: Error) => void;
  timeout: NodeJS.Timeout;
};

function createWindow(): BrowserWindow {
  const window = new BrowserWindow({
    width: 1320,
    height: 820,
    minWidth: 900,
    minHeight: 600,
    show: false,
    backgroundColor: "#f7f8fb",
    webPreferences: {
      preload: join(__dirname, "../preload/index.js"),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      webSecurity: true
    }
  });

  window.once("ready-to-show", () => window.show());
  window.webContents.setWindowOpenHandler(({ url }) => {
    if (url.startsWith("https://")) void shell.openExternal(url);
    return { action: "deny" };
  });
  window.webContents.on("will-navigate", (event, url) => {
    if (!url.startsWith("file:") && !url.startsWith("http://localhost:")) event.preventDefault();
  });
  if (process.env.ELECTRON_RENDERER_URL) void window.loadURL(process.env.ELECTRON_RENDERER_URL);
  else void window.loadFile(join(__dirname, "../renderer/index.html"));
  return window;
}

function isSafeFilename(value: unknown): value is string {
  return typeof value === "string" && value.length > 0 && value.length <= 128 && !value.includes("/") && !value.includes("\\") && value.endsWith(".csv");
}

function isSafeWorkbookFilename(value: unknown): value is string {
  return typeof value === "string" && value.length > 0 && value.length <= 128 && !value.includes("/") && !value.includes("\\") && value.endsWith(".fnext");
}

function isSafeCsv(value: unknown): value is string {
  return typeof value === "string" && Buffer.byteLength(value, "utf8") <= MAX_CSV_BYTES;
}

function isSafeWorkbookContent(value: unknown): value is string {
  if (typeof value !== "string" || Buffer.byteLength(value, "utf8") > MAX_CSV_BYTES) return false;
  try {
    return Boolean(JSON.parse(value)) && typeof JSON.parse(value) === "object";
  } catch {
    return false;
  }
}

function isSafePassword(value: unknown): value is string | undefined {
  return value === undefined || (typeof value === "string" && value.length >= 12 && value.length <= 1_024);
}

function signingKeyPath(): string { return join(app.getPath("userData"), "keys", "fnext-ed25519-private.pem"); }

async function signingKey(): Promise<{ privateKey: string; publicKey: string }> {
  const destination = signingKeyPath();
  try {
    const privateKey = await readFile(destination, "utf8");
    return { privateKey, publicKey: createPublicKey(privateKey).export({ type: "spki", format: "pem" }).toString() };
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "ENOENT") throw error;
    const { privateKey, publicKey } = generateKeyPairSync("ed25519");
    const privatePem = privateKey.export({ type: "pkcs8", format: "pem" }).toString();
    await mkdir(dirname(destination), { recursive: true });
    await writeFile(destination, privatePem, { encoding: "utf8", mode: 0o600 });
    return { privateKey: privatePem, publicKey: publicKey.export({ type: "spki", format: "pem" }).toString() };
  }
}

function deriveKey(password: string, salt: Buffer): Buffer { return scryptSync(password, salt, 32, { maxmem: 64 * 1024 * 1024 }); }

function signaturePayload(payload: string, encryption?: WorkbookEnvelope["encryption"]): Buffer {
  return Buffer.from(JSON.stringify({ payload, encryption: encryption ?? null }), "utf8");
}

async function encodeWorkbook(content: string, password?: string): Promise<string> {
  const { privateKey, publicKey } = await signingKey();
  let payload: string;
  let encryption: WorkbookEnvelope["encryption"];
  if (password) {
    const salt = randomBytes(16);
    const iv = randomBytes(12);
    const cipher = createCipheriv("aes-256-gcm", deriveKey(password, salt), iv);
    payload = Buffer.concat([cipher.update(content, "utf8"), cipher.final()]).toString("base64");
    encryption = { algorithm: "AES-256-GCM", salt: salt.toString("base64"), iv: iv.toString("base64"), tag: cipher.getAuthTag().toString("base64") };
  } else {
    payload = Buffer.from(content, "utf8").toString("base64");
  }
  const signature = sign(null, signaturePayload(payload, encryption), privateKey).toString("base64");
  const envelope: WorkbookEnvelope = { format: FNEXT_FORMAT, version: FNEXT_VERSION, payload, ...(encryption ? { encryption } : {}), signature: { algorithm: "Ed25519", publicKey, value: signature } };
  return JSON.stringify(envelope);
}

function decodeWorkbook(serialized: string, password?: string): { content: string; security: "unsigned" | "signed" | "encrypted-and-signed" } {
  let envelope: WorkbookEnvelope;
  try { envelope = JSON.parse(serialized) as WorkbookEnvelope; } catch { throw new Error("This is not a valid Fnext workbook."); }
  if (envelope.format !== FNEXT_FORMAT || envelope.version !== FNEXT_VERSION || typeof envelope.payload !== "string") throw new Error("Unsupported Fnext workbook format.");
  if (envelope.signature) {
    if (envelope.signature.algorithm !== "Ed25519" || typeof envelope.signature.publicKey !== "string" || typeof envelope.signature.value !== "string" || !verify(null, signaturePayload(envelope.payload, envelope.encryption), envelope.signature.publicKey, Buffer.from(envelope.signature.value, "base64"))) throw new Error("Workbook signature could not be verified.");
  }
  let content: string;
  if (envelope.encryption) {
    if (envelope.encryption.algorithm !== "AES-256-GCM" || !password) throw new Error("This workbook is encrypted. Choose Open secure and supply its password.");
    try {
      const decipher = createDecipheriv("aes-256-gcm", deriveKey(password, Buffer.from(envelope.encryption.salt, "base64")), Buffer.from(envelope.encryption.iv, "base64"));
      decipher.setAuthTag(Buffer.from(envelope.encryption.tag, "base64"));
      content = Buffer.concat([decipher.update(Buffer.from(envelope.payload, "base64")), decipher.final()]).toString("utf8");
    } catch { throw new Error("The password is incorrect or the encrypted workbook is damaged."); }
  } else {
    content = Buffer.from(envelope.payload, "base64").toString("utf8");
  }
  if (!isSafeWorkbookContent(content)) throw new Error("Workbook content is malformed.");
  return { content, security: envelope.encryption ? "encrypted-and-signed" : envelope.signature ? "signed" : "unsigned" };
}

function autosavePath(): string {
  return join(app.getPath("userData"), "recovery", "autosave.csv");
}

let autosaveQueue = Promise.resolve();

async function writeAutosave(name: string, content: string): Promise<void> {
  const destination = autosavePath();
  await mkdir(dirname(destination), { recursive: true });
  const temporary = `${destination}.${process.pid}.${Date.now()}.tmp`;
  await writeFile(temporary, content, { encoding: "utf8", mode: 0o600 });
  await rename(temporary, destination);
  await writeFile(`${destination}.name`, name, { encoding: "utf8", mode: 0o600 });
}

function isFormulaCell(value: unknown): value is FormulaCell {
  if (!value || typeof value !== "object") return false;
  const cell = value as Record<string, unknown>;
  return typeof cell.address === "string" && /^[A-Za-z]{1,3}[1-9]\d*$/.test(cell.address) && typeof cell.input === "string" && cell.input.length <= 32_767;
}

function isLegacyImport(value: unknown): value is LegacyImport {
  if (!value || typeof value !== "object" || !Array.isArray((value as LegacyImport).sheets)) return false;
  const sheets = (value as LegacyImport).sheets;
  return sheets.length > 0 && sheets.every((sheet) => sheet && typeof sheet.name === "string" && sheet.name.length > 0 && sheet.name.length <= 31 && Array.isArray(sheet.cells) && sheet.cells.every(isFormulaCell)) && sheets.reduce((count, sheet) => count + sheet.cells.length, 0) <= MAX_LEGACY_IMPORT_CELLS;
}

function engineExecutable(): string | null {
  const extension = process.platform === "win32" ? ".exe" : "";
  const path = app.isPackaged
    ? join(process.resourcesPath, "engine", `fnext-cli${extension}`)
    : join(__dirname, "../../../../target/debug", `fnext-cli${extension}`);
  return existsSync(path) ? path : null;
}

const execFileAsync = promisify(execFile);

async function importLegacyWorkbook(path: string): Promise<LegacyImport> {
  const executable = engineExecutable();
  if (!executable) throw new Error("The Rust import engine has not been built. Run cargo build --workspace first.");
  const { stdout } = await execFileAsync(executable, ["import", path], { maxBuffer: 32 * 1024 * 1024, windowsHide: true });
  let imported: unknown;
  try { imported = JSON.parse(stdout); } catch { throw new Error("The legacy import engine returned invalid data."); }
  if (!isLegacyImport(imported)) throw new Error("The legacy workbook contains unsupported or excessive cell data.");
  return imported;
}

/** A single local Rust calculation process for the lifetime of the app.
 * The renderer communicates only through validated IPC, never directly with
 * a child process or the filesystem. */
class CalculationWorker {
  #process: ChildProcessWithoutNullStreams | undefined;
  #buffer = "";
  #nextId = 1;
  #pending = new Map<number, PendingCalculation>();

  async calculate(cells: FormulaCell[]): Promise<Record<string, string>> {
    this.start();
    const id = this.#nextId++;
    return new Promise<Record<string, string>>((resolve, reject) => {
      const timeout = setTimeout(() => {
        this.#pending.delete(id);
        reject(new Error("Calculation timed out."));
      }, 5_000);
      this.#pending.set(id, { resolve, reject, timeout });
      this.#process?.stdin.write(`${JSON.stringify({ id, cells })}\n`, (error) => {
        if (!error) return;
        const pending = this.#pending.get(id);
        if (!pending) return;
        clearTimeout(pending.timeout);
        this.#pending.delete(id);
        pending.reject(error);
      });
    });
  }

  dispose(): void {
    this.#process?.kill();
    this.#process = undefined;
    this.failAll(new Error("Calculation worker stopped."));
  }

  private start(): void {
    if (this.#process && !this.#process.killed) return;
    const executable = engineExecutable();
    if (!executable) throw new Error("The Rust calculation engine has not been built. Run `cargo build --workspace` first.");
    const process = spawn(executable, ["serve"], { stdio: "pipe", windowsHide: true });
    this.#process = process;
    process.stdout.setEncoding("utf8");
    process.stdout.on("data", (chunk: string) => this.readResponses(chunk));
    process.on("error", (error) => this.failAll(error));
    process.on("exit", (code) => {
      if (this.#process === process) this.#process = undefined;
      this.failAll(new Error(`Calculation worker exited${code === null ? "" : ` (${code})`}.`));
    });
  }

  private readResponses(chunk: string): void {
    this.#buffer += chunk;
    let newline = this.#buffer.indexOf("\n");
    while (newline >= 0) {
      const line = this.#buffer.slice(0, newline);
      this.#buffer = this.#buffer.slice(newline + 1);
      this.handleResponse(line);
      newline = this.#buffer.indexOf("\n");
    }
  }

  private handleResponse(line: string): void {
    try {
      const response = JSON.parse(line) as { id?: unknown; values?: unknown; error?: unknown };
      if (typeof response.id !== "number") throw new Error("Worker returned a malformed response.");
      const pending = this.#pending.get(response.id);
      if (!pending) return;
      clearTimeout(pending.timeout);
      this.#pending.delete(response.id);
      if (typeof response.error === "string") {
        pending.reject(new Error(response.error));
        return;
      }
      if (!Array.isArray(response.values)) throw new Error("Worker returned malformed cell values.");
      const values: Record<string, string> = {};
      for (const value of response.values) {
        if (!value || typeof value !== "object") throw new Error("Worker returned malformed cell values.");
        const cell = value as { address?: unknown; value?: unknown };
        if (typeof cell.address !== "string" || typeof cell.value !== "string") throw new Error("Worker returned malformed cell values.");
        values[cell.address] = cell.value;
      }
      pending.resolve(values);
    } catch (error) {
      this.failAll(error instanceof Error ? error : new Error("Calculation worker failed."));
    }
  }

  private failAll(error: Error): void {
    for (const pending of this.#pending.values()) {
      clearTimeout(pending.timeout);
      pending.reject(error);
    }
    this.#pending.clear();
  }
}

const calculationWorker = new CalculationWorker();

function registerIpc(): void {
  ipcMain.handle("app:version", () => app.getVersion());
  ipcMain.handle("workbook:open-csv", async () => {
    const response = await dialog.showOpenDialog({
      title: "Open CSV",
      properties: ["openFile"],
      filters: [{ name: "CSV files", extensions: ["csv", "tsv", "txt"] }]
    });
    const filePath = response.filePaths[0];
    if (response.canceled || !filePath) return null;
    const stat = await import("node:fs/promises").then(({ stat }) => stat(filePath));
    if (stat.size > MAX_CSV_BYTES) throw new Error("Selected file is larger than 100 MB.");
    return { name: basename(filePath), content: await readFile(filePath, "utf8") };
  });
  ipcMain.handle("workbook:open-legacy", async () => {
    const response = await dialog.showOpenDialog({
      title: "Import legacy workbook",
      properties: ["openFile"],
      filters: [{ name: "Excel workbooks", extensions: ["xls", "xlsb", "xlsx"] }]
    });
    const filePath = response.filePaths[0];
    if (response.canceled || !filePath) return null;
    const extension = extname(filePath).slice(1).toLowerCase();
    if (extension !== "xls" && extension !== "xlsb" && extension !== "xlsx") throw new Error("Choose an .xls, .xlsb, or .xlsx workbook.");
    const stat = await import("node:fs/promises").then(({ stat }) => stat(filePath));
    if (stat.size > MAX_CSV_BYTES) throw new Error("Selected workbook is larger than 100 MB.");
    const imported = await importLegacyWorkbook(filePath);
    return { name: basename(filePath), sourceFormat: extension, ...imported };
  });
  ipcMain.handle("workbook:save-csv", async (_event, suggestedName: unknown, content: unknown) => {
    if (!isSafeFilename(suggestedName) || !isSafeCsv(content)) throw new Error("Invalid save request.");
    const response = await dialog.showSaveDialog({
      title: "Save CSV",
      defaultPath: suggestedName,
      filters: [{ name: "CSV files", extensions: ["csv"] }]
    });
    if (response.canceled || !response.filePath) return false;
    if (extname(response.filePath).toLowerCase() !== ".csv") throw new Error("Only CSV export is currently supported.");
    await writeFile(response.filePath, content, { encoding: "utf8", mode: 0o600 });
    return true;
  });
  ipcMain.handle("workbook:open", async (_event, password: unknown) => {
    if (!isSafePassword(password)) throw new Error("A workbook password must be at least 12 characters.");
    const response = await dialog.showOpenDialog({
      title: password ? "Open secure workbook" : "Open Fnext workbook",
      properties: ["openFile"],
      filters: [{ name: "Fnext workbooks", extensions: ["fnext"] }]
    });
    const filePath = response.filePaths[0];
    if (response.canceled || !filePath) return null;
    const stat = await import("node:fs/promises").then(({ stat }) => stat(filePath));
    if (stat.size > MAX_CSV_BYTES) throw new Error("Selected workbook is larger than 100 MB.");
    const decoded = decodeWorkbook(await readFile(filePath, "utf8"), password);
    return { name: basename(filePath), ...decoded };
  });
  ipcMain.handle("workbook:save", async (_event, suggestedName: unknown, content: unknown, password: unknown) => {
    if (!isSafeWorkbookFilename(suggestedName) || !isSafeWorkbookContent(content) || !isSafePassword(password)) throw new Error("Invalid workbook save request.");
    const response = await dialog.showSaveDialog({
      title: password ? "Save encrypted workbook" : "Save Fnext workbook",
      defaultPath: suggestedName,
      filters: [{ name: "Fnext workbooks", extensions: ["fnext"] }]
    });
    if (response.canceled || !response.filePath) return null;
    if (extname(response.filePath).toLowerCase() !== ".fnext") throw new Error("Fnext workbooks use the .fnext extension.");
    await writeFile(response.filePath, await encodeWorkbook(content, password), { encoding: "utf8", mode: 0o600 });
    return password ? "encrypted-and-signed" : "signed";
  });
  ipcMain.handle("workbook:autosave", async (_event, suggestedName: unknown, content: unknown) => {
    if (!isSafeFilename(suggestedName) || !isSafeCsv(content)) throw new Error("Invalid autosave request.");
    autosaveQueue = autosaveQueue.catch(() => undefined).then(() => writeAutosave(suggestedName, content));
    await autosaveQueue;
  });
  ipcMain.handle("workbook:recover-autosave", async () => {
    try {
      const [content, name] = await Promise.all([
        readFile(autosavePath(), "utf8"),
        readFile(`${autosavePath()}.name`, "utf8")
      ]);
      return { name: isSafeFilename(name) ? name : "Recovered Book.csv", content };
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "ENOENT") return null;
      throw error;
    }
  });
  ipcMain.handle("workbook:calculate", async (_event, cells: unknown) => {
    if (!Array.isArray(cells) || cells.length > MAX_CALCULATION_CELLS || !cells.every(isFormulaCell) || cells.reduce((size, cell) => size + Buffer.byteLength(cell.address, "utf8") + Buffer.byteLength(cell.input, "utf8"), 0) > MAX_CALCULATION_INPUT_BYTES) {
      throw new Error("Invalid calculation request.");
    }
    return calculationWorker.calculate(cells);
  });
}

app.whenReady().then(() => {
  registerIpc();
  createWindow();
  app.on("activate", () => { if (BrowserWindow.getAllWindows().length === 0) createWindow(); });
});

app.on("window-all-closed", () => { if (process.platform !== "darwin") app.quit(); });
app.on("before-quit", () => calculationWorker.dispose());
