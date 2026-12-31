const PREFLIGHT_KEY = "keyplate.prepress.auto_preflight";
const TAC_WARN_KEY = "keyplate.prepress.tac_warn_pct";

function readBool(key: string, fallback: boolean): boolean {
  try {
    const raw = localStorage.getItem(key);
    if (raw === "1") return true;
    if (raw === "0") return false;
  } catch {
    // ignore
  }
  return fallback;
}

function readNum(key: string, fallback: number, min: number, max: number): number {
  try {
    const n = Number(localStorage.getItem(key));
    if (Number.isFinite(n) && n >= min && n <= max) return Math.round(n);
  } catch {
    // ignore
  }
  return fallback;
}

let autoPreflight = $state<boolean>(readBool(PREFLIGHT_KEY, true));
let defaultTacWarnPct = $state<number>(readNum(TAC_WARN_KEY, 300, 240, 340));

export function getAutoPreflight(): boolean {
  return autoPreflight;
}

export function setAutoPreflight(next: boolean): void {
  autoPreflight = next;
  try {
    localStorage.setItem(PREFLIGHT_KEY, next ? "1" : "0");
  } catch {
    // ignore
  }
}

export function getDefaultTacWarnPct(): number {
  return defaultTacWarnPct;
}

export function setDefaultTacWarnPct(pct: number): void {
  const clamped = Math.max(240, Math.min(340, Math.round(pct)));
  defaultTacWarnPct = clamped;
  try {
    localStorage.setItem(TAC_WARN_KEY, String(clamped));
  } catch {
    // ignore
  }
}