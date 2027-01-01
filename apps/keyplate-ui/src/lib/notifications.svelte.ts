import { invoke } from "@tauri-apps/api/core";
import { isTauriRuntime } from "./api";
import { getAndroidBridge } from "./settingsApi";

export type NotificationKind =
  | "job_completed"
  | "job_error"
  | "new_hold"
  | "snmp_alert"
  | "update"
  | "test";

export interface NotificationPrefs {
  enabled: boolean;
  onJobCompleted: boolean;
  onJobError: boolean;
  onNewHold: boolean;
  onSnmpAlerts: boolean;
  onUpdates: boolean;
}

const STORAGE_KEY = "keyplate.notifications.prefs.v1";

const DEFAULT_PREFS: NotificationPrefs = {
  enabled: true,
  onJobCompleted: true,
  onJobError: true,
  onNewHold: true,
  onSnmpAlerts: true,
  onUpdates: true,
};

function loadPrefs(): NotificationPrefs {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...DEFAULT_PREFS };
    const parsed = JSON.parse(raw) as Partial<NotificationPrefs>;
    return {
      enabled: parsed.enabled ?? DEFAULT_PREFS.enabled,
      onJobCompleted: parsed.onJobCompleted ?? DEFAULT_PREFS.onJobCompleted,
      onJobError: parsed.onJobError ?? DEFAULT_PREFS.onJobError,
      onNewHold: parsed.onNewHold ?? DEFAULT_PREFS.onNewHold,
      onSnmpAlerts: parsed.onSnmpAlerts ?? DEFAULT_PREFS.onSnmpAlerts,
      onUpdates: parsed.onUpdates ?? DEFAULT_PREFS.onUpdates,
    };
  } catch {
    return { ...DEFAULT_PREFS };
  }
}

let prefs = $state<NotificationPrefs>(loadPrefs());
const recentKeys = new Map<string, number>();

export function getNotificationPrefs(): NotificationPrefs {
  return prefs;
}

export function updateNotificationPrefs(patch: Partial<NotificationPrefs>): void {
  prefs = { ...prefs, ...patch };
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // ignore
  }
}

function isKindEnabled(kind: NotificationKind): boolean {
  if (kind === "test") return true;
  if (!prefs.enabled) return false;
  switch (kind) {
    case "job_completed":
      return prefs.onJobCompleted;
    case "job_error":
      return prefs.onJobError;
    case "new_hold":
      return prefs.onNewHold;
    case "snmp_alert":
      return prefs.onSnmpAlerts;
    case "update":
      return prefs.onUpdates;
  }
}

export async function requestNotificationPermission(): Promise<"granted" | "denied" | "prompt"> {
  const androidBridge = getAndroidBridge();
  if (androidBridge) {
    try {
      const res = androidBridge.requestNotificationPermission();
      if (res === "granted" || res === "denied") return res;
      return "prompt";
    } catch {
      // fallback to Tauri plugin
    }
  }
  if (isTauriRuntime()) {
    try {
      const state = await invoke<string>("request_notification_permission");
      if (state === "granted" || state === "denied") return state;
      return "prompt";
    } catch {
      return "denied";
    }
  }
  if (typeof window === "undefined" || !("Notification" in window)) {
    return "denied";
  }
  if (Notification.permission === "granted") return "granted";
  if (Notification.permission === "denied") return "denied";
  try {
    const res = await Notification.requestPermission();
    return res === "granted" ? "granted" : res === "denied" ? "denied" : "prompt";
  } catch {
    return "denied";
  }
}

export async function notifyLocal(
  kind: NotificationKind,
  title: string,
  body: string,
  dedupeKey?: string
): Promise<boolean> {
  if (!isKindEnabled(kind)) return false;

  if (dedupeKey) {
    const now = Date.now();
    const prev = recentKeys.get(dedupeKey) ?? 0;
    if (now - prev < 15_000) return false;
    recentKeys.set(dedupeKey, now);
    if (recentKeys.size > 120) {
      for (const [k, ts] of recentKeys) {
        if (now - ts > 60_000) recentKeys.delete(k);
      }
    }
  }

  if (isTauriRuntime()) {
    try {
      await invoke("send_local_notification", { title, body });
      return true;
    } catch {
      return false;
    }
  }

  if (typeof window !== "undefined" && "Notification" in window && Notification.permission === "granted") {
    try {
      new Notification(title, { body, icon: "/keyplate-icon.png" });
      return true;
    } catch {
      return false;
    }
  }

  return false;
}