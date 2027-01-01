import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { importPickedFile, isTauriRuntime } from "./api";
import type { IccProfileInfo } from "./printTypes";
import type { KeyplateConfig } from "./types";

export interface PrinterProfileInput {
  id: string | null;
  name: string;
  ip: string;
  protocol?: "raw9100" | "ipp";
  raw_port: number;
  ipp_port?: number;
  ipp_path?: string;
  snmp_community: string;
  ppd_path: string;
  default_cmyk_icc: string | null;
  model_profile?: string | null;
}

export interface DiscoveredPrinterDto {
  ip: string;
  port: number;
  model: string | null;
  sys_name: string | null;
  serial_number: string | null;
  snmp_reachable: boolean;
}

export interface DiscoveredSpoolerDto {
  ip: string;
  port: number;
  url: string;
  version: string | null;
  auth_mode: string;
  auth_required: boolean;
}

export interface ConnectionTestDto {
  ip: string;
  raw_port: number;
  tcp_ok: boolean;
  snmp_ok: boolean;
  ipp_ok?: boolean;
  ipp_formats?: string[];
  ipp_duplex?: boolean;
  ipp_color?: boolean;
  model: string | null;
  serial_number: string | null;
  message: string;
}

export interface PpdMetaDto {
  path: string;
  exists: boolean;
  model_name: string | null;
  options_count: number;
  error: string | null;
}

export interface AppDiagnosticsDto {
  workspace_root: string;
  config_path: string;
  history_path: string;
  pdfium_available: boolean;
  icc_profiles_count: number;
  printers_count: number;
}

export interface JobRecordDto {
  timestamp_unix: number;
  printer_id: string;
  kind: "PrintImage" | "PrintPdf" | "Scan";
  preset_id: string;
  target: string;
  summary: string;
  bytes: number;
  status: "Completed" | "DryRun" | "Failed";
}

export interface JobHistoryDto {
  records: JobRecordDto[];
}

export interface PrinterModelSpecDto {
  schema_version: number;
  id: string;
  vendor: string;
  family: string;
  models: string[];
  match_patterns: string[];
  status: "verified" | "community" | "generic";
  controller: string | null;
  protocols: {
    raw_port: number;
    languages: string[];
    pdf_direct: boolean;
    scanner: string[];
  };
  capabilities: {
    color: boolean;
    duplex: boolean;
    max_paper_size: string;
    min_gsm: number | null;
    max_gsm: number | null;
  };
  ppd: {
    recommended_file: string | null;
    notes: string | null;
  };
  quirks: {
    notes: string[];
  };
}

export async function listPrinterCatalog(): Promise<PrinterModelSpecDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PrinterModelSpecDto[]>("list_printer_catalog");
}

export async function savePrinterProfile(
  profile: PrinterProfileInput,
  setDefault: boolean
): Promise<KeyplateConfig> {
  return invoke<KeyplateConfig>("save_printer_profile", { profile, setDefault });
}

export async function deletePrinterProfile(id: string): Promise<KeyplateConfig> {
  return invoke<KeyplateConfig>("delete_printer_profile", { id });
}

export async function setDefaultPrinter(id: string): Promise<KeyplateConfig> {
  return invoke<KeyplateConfig>("set_default_printer", { id });
}

export async function testPrinterConnection(
  ip: string,
  rawPort: number,
  snmpCommunity: string,
  protocol?: "raw9100" | "ipp",
  ippPort?: number,
  ippPath?: string
): Promise<ConnectionTestDto> {
  return invoke<ConnectionTestDto>("test_printer_connection", {
    ip,
    rawPort,
    snmpCommunity,
    protocol: protocol ?? "raw9100",
    ippPort: ippPort ?? 631,
    ippPath: ippPath ?? "/ipp/print",
  });
}

export async function discoverPrintersInSubnet(
  subnet: string | null,
  community: string
): Promise<DiscoveredPrinterDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<DiscoveredPrinterDto[]>("discover_printers_in_subnet", {
    subnet,
    community,
  });
}

export async function discoverLanSpoolers(
  subnet: string | null = null,
  port = 8740
): Promise<DiscoveredSpoolerDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<DiscoveredSpoolerDto[]>("discover_lan_spoolers", {
    subnet,
    port,
  });
}

export async function inspectPpdMeta(ppdPath: string): Promise<PpdMetaDto> {
  if (!isTauriRuntime()) {
    return {
      path: ppdPath,
      exists: true,
      model_name: "Preview PPD",
      options_count: 42,
      error: null,
    };
  }
  return invoke<PpdMetaDto>("inspect_ppd_meta", { ppdPath });
}

export async function listIccProfiles(): Promise<IccProfileInfo[]> {
  if (!isTauriRuntime()) return [];
  return invoke<IccProfileInfo[]>("list_icc_profiles");
}

export async function getJobHistory(): Promise<JobHistoryDto> {
  if (!isTauriRuntime()) return { records: [] };
  return invoke<JobHistoryDto>("get_job_history");
}

export async function clearJobHistory(): Promise<JobHistoryDto> {
  return invoke<JobHistoryDto>("clear_job_history");
}

export async function getAppDiagnostics(): Promise<AppDiagnosticsDto> {
  if (!isTauriRuntime()) {
    return {
      workspace_root: ".",
      config_path: "keyplate.toml",
      history_path: "keyplate-history.toml",
      pdfium_available: true,
      icc_profiles_count: 0,
      printers_count: 1,
    };
  }
  return invoke<AppDiagnosticsDto>("get_app_diagnostics");
}

export async function pickPpdFile(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await open({
    title: "Seleziona file PPD stampante",
    multiple: false,
    filters: [{ name: "PostScript Printer Description (PPD)", extensions: ["ppd", "PPD"] }],
  });
  if (typeof selected !== "string") return null;
  return importPickedFile(selected, "ppd");
}

export interface KeyplateAndroidBridge {
  isAvailable(): boolean;
  getPermissionsStatus(): string;
  requestNotificationPermission(): string;
  canRequestPackageInstalls(): boolean;
  openInstallUnknownAppsSettings(): void;
  openAppSettings(): void;
  takeSharedFiles(): string;
  startApkUpdate(url: string, fileName: string, totalBytes: number, expectedSha256: string): string;
}

export function getAndroidBridge(): KeyplateAndroidBridge | null {
  if (typeof window === "undefined") return null;
  const w = window as unknown as { KeyplateAndroid?: KeyplateAndroidBridge };
  return w.KeyplateAndroid && typeof w.KeyplateAndroid.isAvailable === "function"
    ? w.KeyplateAndroid
    : null;
}

export function takeAndroidSharedFiles(): string[] {
  const bridge = getAndroidBridge();
  if (!bridge) return [];
  try {
    const parsed = JSON.parse(bridge.takeSharedFiles());
    return Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === "string" && x.length > 0) : [];
  } catch {
    return [];
  }
}

export function openAndroidInstallSettings(): void {
  getAndroidBridge()?.openInstallUnknownAppsSettings();
}

export interface ReleaseAssetDto {
  name: string;
  downloadUrl: string;
  size: number;
  sha256?: string | null;
}

export interface UpdateCheckDto {
  status: "up_to_date" | "update_available" | "no_releases";
  currentVersion: string;
  latestVersion?: string;
  releaseName?: string;
  releaseNotes?: string;
  publishedAt?: string;
  releaseUrl?: string;
  asset?: ReleaseAssetDto | null;
}

export interface UpdateInstallResultDto {
  mode: string;
  path: string;
  message: string;
}

function compareSemver(a: string, b: string): number {
  const pa = a.replace(/^v/i, "").split(".").map((n) => parseInt(n, 10) || 0);
  const pb = b.replace(/^v/i, "").split(".").map((n) => parseInt(n, 10) || 0);
  for (let i = 0; i < 3; i++) {
    if ((pa[i] ?? 0) !== (pb[i] ?? 0)) return (pa[i] ?? 0) - (pb[i] ?? 0);
  }
  return 0;
}

function pickPlatformAsset(
  assets: ReleaseAssetDto[],
  host: VirtualIppHostInfoDto
): ReleaseAssetDto | null {
  const lower = (a: ReleaseAssetDto) => a.name.toLowerCase();
  const isArm = host.arch.toLowerCase().includes("aarch64") || host.arch.toLowerCase().includes("arm");

  if (host.os === "android") {
    return assets.find((a) => lower(a).endsWith(".apk")) ?? null;
  }
  if (host.os === "windows") {
    const preferredArch = isArm ? "arm64" : "x64";
    return (
      assets.find((a) => lower(a).includes(preferredArch) && lower(a).endsWith("-setup.exe")) ??
      assets.find((a) => lower(a).includes(preferredArch) && lower(a).endsWith(".msi")) ??
      assets.find((a) => lower(a).endsWith("-setup.exe")) ??
      assets.find((a) => lower(a).endsWith(".msi")) ??
      null
    );
  }
  if (host.os === "macos") {
    return assets.find((a) => lower(a).endsWith(".dmg")) ?? null;
  }
  if (host.os === "linux") {
    return (
      assets.find((a) => lower(a).endsWith(".appimage")) ??
      assets.find((a) => lower(a).endsWith(".deb")) ??
      null
    );
  }
  return null;
}

export async function checkAppUpdate(currentVersion: string): Promise<UpdateCheckDto> {
  const resp = await fetch("https://api.github.com/repos/dddanydv/KeyPlate/releases/latest", {
    headers: { Accept: "application/vnd.github+json" },
  });
  if (resp.status === 404) {
    return { status: "no_releases", currentVersion };
  }
  if (!resp.ok) {
    throw new Error(`GitHub API HTTP ${resp.status}`);
  }
  const data = (await resp.json()) as {
    tag_name?: string;
    name?: string;
    body?: string;
    published_at?: string;
    html_url?: string;
    assets?: Array<{
      name?: string;
      browser_download_url?: string;
      size?: number;
      digest?: string | null;
    }>;
  };
  const latest = (data.tag_name ?? "").trim();
  if (!latest) return { status: "no_releases", currentVersion };

  const mappedAssets: ReleaseAssetDto[] = (data.assets ?? [])
    .filter((a) => a.name && a.browser_download_url)
    .map((a) => {
      const rawDigest = typeof a.digest === "string" ? a.digest.trim() : "";
      const sha = rawDigest.startsWith("sha256:") ? rawDigest.slice(7).toLowerCase() : null;
      return {
        name: a.name as string,
        downloadUrl: a.browser_download_url as string,
        size: a.size ?? 0,
        sha256: sha && sha.length === 64 ? sha : null,
      };
    });

  const host = await getVirtualIppHostInfo().catch(() => detectBrowserHostInfo());
  const matchedAsset = pickPlatformAsset(mappedAssets, host);

  if (compareSemver(latest, currentVersion) > 0) {
    return {
      status: "update_available",
      currentVersion,
      latestVersion: latest,
      releaseName: data.name || latest,
      releaseNotes: data.body || "",
      publishedAt: data.published_at,
      releaseUrl: data.html_url || "https://github.com/dddanydv/KeyPlate/releases",
      asset: matchedAsset,
    };
  }
  return {
    status: "up_to_date",
    currentVersion,
    latestVersion: latest,
    releaseUrl: data.html_url,
    asset: matchedAsset,
  };
}

export async function downloadAndInstallUpdate(
  asset: ReleaseAssetDto
): Promise<UpdateInstallResultDto> {
  const androidBridge = getAndroidBridge();
  if (androidBridge && asset.name.toLowerCase().endsWith(".apk")) {
    const raw = androidBridge.startApkUpdate(
      asset.downloadUrl,
      asset.name,
      asset.size || 0,
      asset.sha256 ?? ""
    );
    let parsed: { started?: boolean; path?: string; error?: string } = {};
    try {
      parsed = JSON.parse(raw);
    } catch {
      // ignore
    }
    if (!parsed.started) {
      throw new Error(parsed.error || "Impossibile avviare il download APK su Android.");
    }
    return {
      mode: "android_native",
      path: parsed.path || asset.name,
      message: "Download dell'APK avviato su Android...",
    };
  }

  if (!isTauriRuntime()) {
    window.open(asset.downloadUrl, "_blank", "noopener");
    return {
      mode: "browser",
      path: asset.name,
      message: "Download avviato nel browser.",
    };
  }
  return invoke<UpdateInstallResultDto>("download_and_install_update", {
    url: asset.downloadUrl,
    fileName: asset.name,
    totalBytes: asset.size || null,
  });
}

export interface VirtualIppHostInfoDto {
  os: "windows" | "macos" | "linux" | "android" | "ios" | string;
  os_label: string;
  arch: string;
  can_auto_install: boolean;
}

export interface VirtualIppInstallResultDto {
  ok: boolean;
  os: string;
  queue_name: string;
  ipp_url: string;
  message: string;
  manual_command: string;
}

function detectBrowserHostInfo(): VirtualIppHostInfoDto {
  const ua = typeof navigator !== "undefined" ? navigator.userAgent.toLowerCase() : "";
  if (ua.includes("android")) {
    return { os: "android", os_label: "Android", arch: "aarch64", can_auto_install: false };
  }
  if (ua.includes("iphone") || ua.includes("ipad")) {
    return { os: "ios", os_label: "iOS / iPadOS", arch: "arm64", can_auto_install: false };
  }
  if (ua.includes("mac os") || ua.includes("macintosh")) {
    return { os: "macos", os_label: "macOS", arch: "aarch64", can_auto_install: false };
  }
  if (ua.includes("linux")) {
    return { os: "linux", os_label: "Linux", arch: "x86_64", can_auto_install: false };
  }
  return { os: "windows", os_label: "Windows", arch: "x86_64", can_auto_install: false };
}

export async function getVirtualIppHostInfo(): Promise<VirtualIppHostInfoDto> {
  if (!isTauriRuntime()) return detectBrowserHostInfo();
  return invoke<VirtualIppHostInfoDto>("get_virtual_ipp_host_info");
}

export async function installVirtualIppPrinter(
  queueName: string,
  ippUrl: string
): Promise<VirtualIppInstallResultDto> {
  if (!isTauriRuntime()) {
    const host = detectBrowserHostInfo();
    return {
      ok: false,
      os: host.os,
      queue_name: queueName,
      ipp_url: ippUrl,
      message: "Run the command below on your computer, or open the Keyplate desktop app for 1-click installation.",
      manual_command: ippUrl,
    };
  }
  return invoke<VirtualIppInstallResultDto>("install_virtual_ipp_printer", {
    queueName,
    ippUrl,
  });
}