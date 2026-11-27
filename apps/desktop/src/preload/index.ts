import { contextBridge, ipcRenderer } from "electron";
import type { DesktopApi } from "../shared/ipc";

const api: DesktopApi = {
  openCsv: () => ipcRenderer.invoke("workbook:open-csv"),
  openLegacyWorkbook: () => ipcRenderer.invoke("workbook:open-legacy"),
  saveCsv: (suggestedName, content) => ipcRenderer.invoke("workbook:save-csv", suggestedName, content),
  openWorkbook: (password) => ipcRenderer.invoke("workbook:open", password),
  saveWorkbook: (suggestedName, content, password) => ipcRenderer.invoke("workbook:save", suggestedName, content, password),
  autosave: (suggestedName, content) => ipcRenderer.invoke("workbook:autosave", suggestedName, content),
  recoverAutosave: () => ipcRenderer.invoke("workbook:recover-autosave"),
  calculate: (cells) => ipcRenderer.invoke("workbook:calculate", cells),
  appVersion: () => ipcRenderer.invoke("app:version")
};

contextBridge.exposeInMainWorld("fnext", Object.freeze(api));
