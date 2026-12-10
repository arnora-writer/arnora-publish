/** Wording for the Export all report. */
import type { EditionExport, ExportAllReport } from "./types";

/** "3 of 4 editions exported", or "All 2 editions exported". */
export function exportAllSummary(report: ExportAllReport): string {
  const total = report.editions.length;
  const done = report.editions.filter((e) => !e.error).length;
  const editions = (n: number) => `${n} edition${n === 1 ? "" : "s"}`;
  if (total === 0) return "This book has no editions yet.";
  if (done === total)
    return total === 1 ? "The edition was exported." : `All ${editions(total)} exported.`;
  if (done === 0) return `None of the ${editions(total)} could be exported.`;
  return `${done} of ${editions(total)} exported.`;
}

/** The line under an edition: what happened, in a few words. */
export function editionOutcome(e: EditionExport): string {
  if (e.error && e.files.length === 0) return e.error;
  const parts = [`${e.files.length} file${e.files.length === 1 ? "" : "s"}`];
  if (e.warnings) parts.push(`${e.warnings} warning${e.warnings === 1 ? "" : "s"}`);
  if (e.epubcheckPassed === true) parts.push("EPUBCheck passed");
  if (e.epubcheckPassed === false) parts.push("EPUBCheck found problems");
  const text = parts.join(", ");
  return e.error ? `${text}. ${e.error}` : text;
}

export function editionTone(e: EditionExport): "success" | "warning" | "error" {
  if (e.error && e.files.length === 0) return "error";
  if (e.error || e.warnings || e.epubcheckPassed === false) return "warning";
  return "success";
}
