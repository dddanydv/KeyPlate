import { t } from "./i18n.svelte";
import type { InputTrayInfo, PrinterAlert } from "./types";

export interface LocalizedAlert {
  label: string;
  tone: "info" | "warn" | "err";
}

export function translateTrayName(raw: string): string {
  const s = raw.trim();
  const low = s.toLowerCase();
  if (low.includes("bypass") || low.includes("manual")) return t("formatters.tray_bypass");
  const m = low.match(/tray\s*(\d+)/);
  if (m) return t("formatters.tray_n", { n: m[1] });
  if (low.includes("lct")) return t("formatters.tray_lct");
  return s;
}

export function translateTrayStatus(raw: string): string {
  const low = raw.toLowerCase();
  if (low.includes("vuoto") || low.includes("empty") || low === "0%") {
    return t("formatters.tray_empty");
  }
  if (low.includes("sconosciuto") || low.includes("unknown")) {
    return t("formatters.tray_available");
  }
  return raw;
}

export function trayFillPercent(tray: InputTrayInfo): number {
  if (tray.max_capacity > 0 && tray.current_level >= 0) {
    return Math.max(0, Math.min(100, Math.round((tray.current_level / tray.max_capacity) * 100)));
  }
  const m = tray.status_label.match(/(\d+)\s*%/);
  if (m) return Math.max(0, Math.min(100, Number(m[1])));
  return 0;
}

export function translateAlert(alert: PrinterAlert): LocalizedAlert {
  const raw = alert.description.trim();
  const low = raw.toLowerCase();

  if (low === "sleep" || low.includes("power save") || low.includes("standby")) {
    return { label: t("formatters.alert_standby"), tone: "info" };
  }

  const lowPaper = low.match(/low\s+paper\s*(?:tray\s*)?(\d+)/);
  if (lowPaper) {
    return { label: t("formatters.alert_low_paper", { n: lowPaper[1] }), tone: "warn" };
  }

  const noPaper = low.match(/(?:no|empty|out of)\s+paper\s*(?:tray\s*)?(\d+)/);
  if (noPaper) {
    return { label: t("formatters.alert_no_paper", { n: noPaper[1] }), tone: "err" };
  }

  if (low.includes("bypass") && (low.includes("empty") || low.includes("no paper"))) {
    return { label: t("formatters.alert_bypass_empty"), tone: "warn" };
  }
  if (low.includes("toner") && low.includes("low")) {
    return { label: t("formatters.alert_toner_low", { raw }), tone: "warn" };
  }
  if (low.includes("toner") && (low.includes("empty") || low.includes("replace"))) {
    return { label: t("formatters.alert_toner_empty", { raw }), tone: "err" };
  }
  if (low.includes("jam")) {
    return { label: t("formatters.alert_jam"), tone: "err" };
  }
  if (low.includes("cover") || low.includes("door")) {
    return { label: t("formatters.alert_cover"), tone: "err" };
  }
  if (low.includes("waste")) {
    return { label: t("formatters.alert_waste"), tone: "warn" };
  }

  const sev = alert.severity.toLowerCase();
  const tone = sev.includes("critic") || sev.includes("err") ? "err" : "warn";
  return { label: raw, tone };
}

export function translatePrinterStatus(raw: string | null | undefined): string {
  if (!raw) return t("formatters.status_unknown");
  const low = raw.toLowerCase();
  if (low.includes("idle") || low.includes("pronto")) return t("formatters.status_ready");
  if (low.includes("printing") || low.includes("stampa")) return t("formatters.status_printing");
  if (low.includes("warmup") || low.includes("riscald")) return t("formatters.status_warmup");
  return raw;
}

export function formatUptime(secs: number | null | undefined): string {
  if (secs == null) return "—";
  const d = Math.floor(secs / 86400);
  const h = Math.floor((secs % 86400) / 3600);
  const m = Math.floor((secs % 3600) / 60);
  return d > 0
    ? t("formatters.uptime_days", { d, h, m })
    : t("formatters.uptime_hm", { h, m });
}