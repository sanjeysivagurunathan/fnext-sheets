export interface WorkbookFile {
  name: string;
  content: string;
}

export interface StoredWorkbookFile extends WorkbookFile {
  security: "unsigned" | "signed" | "encrypted-and-signed";
}

export interface FormulaCell {
  address: string;
  input: string;
}

export interface LegacyWorkbookFile {
  name: string;
  sourceFormat: "xls" | "xlsb" | "xlsx";
  sheets: Array<{ name: string; cells: FormulaCell[] }>;
}

export interface DesktopApi {
  openCsv(): Promise<WorkbookFile | null>;
  openLegacyWorkbook(): Promise<LegacyWorkbookFile | null>;
  saveCsv(suggestedName: string, content: string): Promise<boolean>;
  openWorkbook(password?: string): Promise<StoredWorkbookFile | null>;
  saveWorkbook(suggestedName: string, content: string, password?: string): Promise<"unsigned" | "signed" | "encrypted-and-signed" | null>;
  autosave(suggestedName: string, content: string): Promise<void>;
  recoverAutosave(): Promise<WorkbookFile | null>;
  calculate(cells: FormulaCell[]): Promise<Record<string, string>>;
  appVersion(): Promise<string>;
}

declare global {
  interface Window {
    fnext: DesktopApi;
  }
}

export {};
