import { APP_VERSION } from "./appVersion";
import { t } from "./i18n.svelte";
import { notifyLocal } from "./notifications.svelte";
import { checkAppUpdate, type UpdateCheckDto } from "./settingsApi";

const SKIPPED_VERSION_KEY = "keyplate.update.skipped.v1";
const NOTIFIED_VERSION_KEY = "keyplate.update.notified.v1";

let modalOpen = $state(false);
let activeUpdate = $state<UpdateCheckDto | null>(null);

export function getUpdateModalOpen(): boolean {
  return modalOpen;
}

export function getActiveUpdate(): UpdateCheckDto | null {
  return activeUpdate;
}

export function openUpdateModal(info: UpdateCheckDto): void {
  activeUpdate = info;
  modalOpen = true;
}

export function closeUpdateModal(): void {
  modalOpen = false;
}

export function skipUpdateVersion(version: string): void {
  try {
    localStorage.setItem(SKIPPED_VERSION_KEY, version);
  } catch {
    // ignore
  }
  modalOpen = false;
}

export async function checkForStartupUpdate(): Promise<void> {
  try {
    const info = await checkAppUpdate(APP_VERSION);
    if (info.status !== "update_available" || !info.latestVersion) return;

    activeUpdate = info;
    const latest = info.latestVersion;

    let skipped = "";
    let lastNotified = "";
    try {
      skipped = localStorage.getItem(SKIPPED_VERSION_KEY) ?? "";
      lastNotified = localStorage.getItem(NOTIFIED_VERSION_KEY) ?? "";
    } catch {
      // ignore
    }

    if (lastNotified !== latest) {
      try {
        localStorage.setItem(NOTIFIED_VERSION_KEY, latest);
      } catch {
        // ignore
      }
      void notifyLocal(
        "update",
        t("notifications.update_available_title", { version: latest }),
        t("notifications.update_available_body", {
          current: APP_VERSION,
          version: latest,
        }),
        `update:${latest}`
      );
    }

    if (skipped !== latest) {
      modalOpen = true;
    }
  } catch {
    // offline o rate-limit GitHub: ignora silenziosamente all'avvio
  }
}