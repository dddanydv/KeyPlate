import type { PaperKey } from "./printTypes";

export type PaperStandard = "iso" | "ansi";

export interface PaperSizeSpec {
  key: Exclude<PaperKey, "custom">;
  standard: PaperStandard;
  label: string;
  widthMm: number;
  heightMm: number;
  widthIn: number;
  heightIn: number;
}

const STORAGE_KEY = "keyplate.paper.standard";

export const PAPER_SIZE_SPECS: PaperSizeSpec[] = [
  { key: "a4", standard: "iso", label: "A4", widthMm: 210, heightMm: 297, widthIn: 8.27, heightIn: 11.69 },
  { key: "a3", standard: "iso", label: "A3", widthMm: 297, heightMm: 420, widthIn: 11.69, heightIn: 16.54 },
  { key: "sra3", standard: "iso", label: "SRA3", widthMm: 320, heightMm: 450, widthIn: 12.6, heightIn: 17.72 },
  { key: "a5", standard: "iso", label: "A5", widthMm: 148, heightMm: 210, widthIn: 5.83, heightIn: 8.27 },
  { key: "letter", standard: "ansi", label: "Letter", widthMm: 215.9, heightMm: 279.4, widthIn: 8.5, heightIn: 11 },
  { key: "legal", standard: "ansi", label: "Legal", widthMm: 215.9, heightMm: 355.6, widthIn: 8.5, heightIn: 14 },
  { key: "tabloid", standard: "ansi", label: "Tabloid / Ledger", widthMm: 279.4, heightMm: 431.8, widthIn: 11, heightIn: 17 },
  { key: "super_b", standard: "ansi", label: "Super B (13×19\")", widthMm: 330.2, heightMm: 482.6, widthIn: 13, heightIn: 19 },
  { key: "statement", standard: "ansi", label: "Statement", widthMm: 139.7, heightMm: 215.9, widthIn: 5.5, heightIn: 8.5 },
];

function detectInitialStandard(): PaperStandard {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved === "iso" || saved === "ansi") return saved;
  } catch {
    // ignore
  }
  const lang = (typeof navigator !== "undefined" ? navigator.language : "") || "";
  return /-US\b|-CA\b/i.test(lang) ? "ansi" : "iso";
}

let currentStandard = $state<PaperStandard>(detectInitialStandard());

export function getPaperStandard(): PaperStandard {
  return currentStandard;
}

export function setPaperStandard(next: PaperStandard): void {
  currentStandard = next;
  try {
    localStorage.setItem(STORAGE_KEY, next);
  } catch {
    // ignore
  }
}

export function getDefaultPaperForStandard(std: PaperStandard = currentStandard): PaperKey {
  return std === "ansi" ? "letter" : "a4";
}

export function formatPaperOptionLabel(
  spec: PaperSizeSpec,
  std: PaperStandard = currentStandard
): string {
  if (std === "ansi") {
    const w = Number.isInteger(spec.widthIn) ? `${spec.widthIn}` : spec.widthIn.toFixed(2);
    const h = Number.isInteger(spec.heightIn) ? `${spec.heightIn}` : spec.heightIn.toFixed(2);
    return `${spec.label} (${w} × ${h} in)`;
  }
  const w = Number.isInteger(spec.widthMm) ? `${spec.widthMm}` : spec.widthMm.toFixed(1);
  const h = Number.isInteger(spec.heightMm) ? `${spec.heightMm}` : spec.heightMm.toFixed(1);
  return `${spec.label} (${w} × ${h} mm)`;
}

export function formatLengthMm(mm: number, std: PaperStandard = currentStandard): string {
  if (std === "ansi") {
    return `${(mm / 25.4).toFixed(2)} in`;
  }
  return `${mm % 1 === 0 ? mm.toFixed(0) : mm.toFixed(1)} mm`;
}

export function getGroupedPaperSpecs(std: PaperStandard = currentStandard): {
  primary: PaperSizeSpec[];
  secondary: PaperSizeSpec[];
} {
  const iso = PAPER_SIZE_SPECS.filter((p) => p.standard === "iso");
  const ansi = PAPER_SIZE_SPECS.filter((p) => p.standard === "ansi");
  return std === "ansi" ? { primary: ansi, secondary: iso } : { primary: iso, secondary: ansi };
}