import type { SpoolRole } from "./spoolerApi";

export type ExperienceLevel = "basic" | "expert";

const LEVEL_KEY = "keyplate.experience.level";
const MANUAL_KEY = "keyplate.experience.manual";
const ONBOARDING_KEY = "keyplate.onboarding.done";

function readInitialLevel(): ExperienceLevel {
  try {
    const raw = localStorage.getItem(LEVEL_KEY);
    if (raw === "basic" || raw === "expert") return raw;
    if (localStorage.getItem(ONBOARDING_KEY) === "1") return "expert";
  } catch {
    // ignore
  }
  return "basic";
}

function readManualFlag(): boolean {
  try {
    return localStorage.getItem(MANUAL_KEY) === "1";
  } catch {
    return false;
  }
}

let level = $state<ExperienceLevel>(readInitialLevel());
let manualOverride = $state<boolean>(readManualFlag());

export function getExperienceLevel(): ExperienceLevel {
  return level;
}

export function isBasic(): boolean {
  return level === "basic";
}

export function isExpert(): boolean {
  return level === "expert";
}

export function setExperienceLevel(next: ExperienceLevel, userChosen = true): void {
  level = next;
  try {
    localStorage.setItem(LEVEL_KEY, next);
    if (userChosen) {
      manualOverride = true;
      localStorage.setItem(MANUAL_KEY, "1");
    }
  } catch {
    // ignore
  }
}

export function syncExperienceWithRole(role: SpoolRole | undefined): void {
  if (!role || manualOverride) return;
  const recommended: ExperienceLevel =
    role === "viewer" || role === "submitter" ? "basic" : "expert";
  level = recommended;
  try {
    localStorage.setItem(LEVEL_KEY, recommended);
  } catch {
    // ignore
  }
}