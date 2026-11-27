import { existsSync } from "node:fs";

const required = ["README.md"];
const missing = required.filter((file) => !existsSync(new URL(`../${file}`, import.meta.url)));

if (missing.length > 0) {
  console.error(`OOXML corpus metadata is incomplete: ${missing.join(", ")}`);
  process.exitCode = 1;
} else {
  console.log("OOXML preservation boundary is documented; add corpus fixtures before enabling XLSX save.");
}
