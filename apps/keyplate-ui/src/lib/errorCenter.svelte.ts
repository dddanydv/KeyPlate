import { t } from "./i18n.svelte";

export interface AppErrorEntry {
  id: string;
  timestamp: number;
  source: string;
  summary: string;
  detail: string;
}

const MAX_ERRORS = 80;

let entries = $state<AppErrorEntry[]>([]);
let activeToast = $state<AppErrorEntry | null>(null);
let toastTimer: ReturnType<typeof setTimeout> | null = null;

export function humanizeError(raw: unknown): { summary: string; detail: string } {
  const detail = (raw instanceof Error ? raw.message : String(raw ?? "")).trim();
  const low = detail.toLowerCase();

  if (low.includes("404") && (low.includes("spooler") || low.includes("/api/"))) {
    return { summary: t("errors.msg_spooler_outdated"), detail };
  }
  if (low.includes("in attesa di approvazione") || low.includes("pending")) {
    return { summary: t("errors.msg_pending_approval"), detail };
  }
  if (low.includes("credenziali non valide") || low.includes("invalid credentials")) {
    return { summary: t("errors.msg_bad_credentials"), detail };
  }
  if (low.includes("password attuale non corretta")) {
    return { summary: t("errors.msg_wrong_current_password"), detail };
  }
  if (low.includes("già in uso") || low.includes("già esistente")) {
    return { summary: t("errors.msg_username_taken"), detail };
  }
  if (low.includes("401") || low.includes("autenticazione") || low.includes("token")) {
    return { summary: t("errors.msg_auth_required"), detail };
  }
  if (low.includes("403") || low.includes("permessi") || low.includes("solo un admin") || low.includes("sola lettura")) {
    return { summary: t("errors.msg_forbidden"), detail };
  }
  if (low.includes("timeout") || low.includes("timed out")) {
    return { summary: t("errors.msg_timeout"), detail };
  }
  if (
    low.includes("non raggiungibile") ||
    low.includes("connection refused") ||
    low.includes("failed to fetch") ||
    low.includes("network")
  ) {
    return { summary: t("errors.msg_unreachable"), detail };
  }
  if (low.includes("snmp")) {
    return { summary: t("errors.msg_snmp_failed"), detail };
  }
  if (low.includes("ppd")) {
    return { summary: t("errors.msg_ppd_error"), detail };
  }
  if (low.includes("wsd") || low.includes("scanner") || low.includes("escl")) {
    return { summary: t("errors.msg_scanner_failed"), detail };
  }
  if (low.includes("pdf")) {
    return { summary: t("errors.msg_pdf_error"), detail };
  }
  return { summary: t("errors.msg_generic"), detail };
}

export function reportError(source: string, raw: unknown, showToast = true): AppErrorEntry {
  const { summary, detail } = humanizeError(raw);
  const entry: AppErrorEntry = {
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    timestamp: Math.floor(Date.now() / 1000),
    source,
    summary,
    detail: detail || summary,
  };
  entries = [entry, ...entries].slice(0, MAX_ERRORS);

  if (showToast) {
    activeToast = entry;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      if (activeToast?.id === entry.id) activeToast = null;
    }, 7000);
  }
  return entry;
}

export function getErrorLog(): AppErrorEntry[] {
  return entries;
}

export function getActiveToast(): AppErrorEntry | null {
  return activeToast;
}

export function dismissToast(): void {
  activeToast = null;
  if (toastTimer) {
    clearTimeout(toastTimer);
    toastTimer = null;
  }
}

export function clearErrorLog(): void {
  entries = [];
  dismissToast();
}