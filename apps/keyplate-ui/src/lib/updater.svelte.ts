import { APP_VERSION } from "./appVersion";
import { t } from "./i18n.svelte";
import { notifyLocal } from "./notifications.svelte";
import { checkAppUpdate, type UpdateCheckDto } from "./settingsApi";
import {
  getSpoolerConfig,
  spoolerCheckUpdate,
  type SpoolerUpdateStatusDto,
} from "./spoolerApi";

const SKIPPED_VERSION_KEY = "keyplate.update.skipped.v1";
const NOTIFIED_VERSION_KEY = "keyplate.update.notified.v1";

let modalOpen = $state(false);
let activeUpdate = $state<UpdateCheckDto | null>(null);
let activeSpoolerUpdate = $state<SpoolerUpdateStatusDto | null>(null);

export function getUpdateModalOpen(): boolean {
  return modalOpen;
}

export function getActiveUpdate(): UpdateCheckDto | null {
  return activeUpdate;
}

export function getActiveSpoolerUpdate(): SpoolerUpdateStatusDto | null {
  return activeSpoolerUpdate;
}

export function openUpdateModal(
  info: UpdateCheckDto | null,
  spoolerInfo: SpoolerUpdateStatusDto | null = null
): void {
  activeUpdate = info;
  activeSpoolerUpdate = spoolerInfo;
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

export async function probeSpoolerUpdateSafe(): Promise<SpoolerUpdateStatusDto | null> {
  try {
    const cfg = await getSpoolerConfig();
    if (!cfg.enabled) return null;
    return await spoolerCheckUpdate();
  } catch {
    return null;
  }
}

export async function checkForStartupUpdate(): Promise<void> {
  const [appInfo, spInfo] = await Promise.all([
    checkAppUpdate(APP_VERSION).catch(() => null),
    probeSpoolerUpdateSafe(),
  ]);

  const appHasUpdate = Boolean(appInfo && appInfo.status === "update_available" && appInfo.latestVersion);
  const spHasUpdate = Boolean(spInfo && spInfo.update_available && spInfo.latest_version);

  if (!appHasUpdate && !spHasUpdate) return;

  activeUpdate = appHasUpdate ? appInfo : null;
  activeSpoolerUpdate = spHasUpdate ? spInfo : null;

  const latestKey = (appHasUpdate ? appInfo?.latestVersion : spInfo?.latest_version) ?? "";
  if (!latestKey) return;

  let skipped = "";
  let lastNotified = "";
  try {
    skipped = localStorage.getItem(SKIPPED_VERSION_KEY) ?? "";
    lastNotified = localStorage.getItem(NOTIFIED_VERSION_KEY) ?? "";
  } catch {
    // ignore
  }

  if (lastNotified !== latestKey) {
    try {
      localStorage.setItem(NOTIFIED_VERSION_KEY, latestKey);
    } catch {
      // ignore
    }
    if (appHasUpdate && appInfo?.latestVersion) {
      void notifyLocal(
        "update",
        t("notifications.update_available_title", { version: appInfo.latestVersion }),
        t("notifications.update_available_body", {
          current: APP_VERSION,
          version: appInfo.latestVersion,
        }),
        `update:${appInfo.latestVersion}`
      );
    } else if (spHasUpdate && spInfo?.latest_version) {
      void notifyLocal(
        "update",
        t("notifications.spooler_update_title", { version: spInfo.latest_version }),
        t("notifications.spooler_update_body", {
          current: spInfo.current_version,
          version: spInfo.latest_version,
        }),
        `spooler-update:${spInfo.latest_version}`
      );
    }
  }

  if (skipped !== latestKey) {
    modalOpen = true;
  }
}