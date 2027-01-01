import { open, save } from "@tauri-apps/plugin-dialog";
import { callRpc, importPickedFile, isTauriRuntime, pickBrowserFile } from "./api";

export type SpoolJobStatus =
  | "hold"
  | "processed"
  | "queued"
  | "printing"
  | "printed"
  | "error";

export type SpoolRole = "admin" | "operator" | "submitter" | "viewer";

export interface SpoolerConfigDto {
  enabled: boolean;
  url: string;
  token: string;
  origin_name: string;
}

export interface SpoolHealthDto {
  version: string;
  uptime_secs: number;
  data_dir: string;
  hold_count: number;
  processed_count: number;
  queued_count: number;
  printing_count: number;
  printed_count: number;
  error_count: number;
  active_job_id: string | null;
  auth_mode?: string;
}

export interface SpoolJobDto {
  id: string;
  file_name: string;
  source_ext: string;
  status: SpoolJobStatus;
  printer_id: string;
  printer_name: string;
  printer_ip: string;
  raw_port: number;
  origin: string;
  owner_user?: string | null;
  project_tag?: string | null;
  paper_label: string;
  engine_label: string;
  summary: string;
  copies: number;
  source_bytes: number;
  payload_bytes: number;
  payload_ext: string | null;
  bytes_sent: number;
  has_source: boolean;
  has_payload: boolean;
  settings_json: string | null;
  created_at: number;
  updated_at: number;
  queued_at: number | null;
  printed_at: number | null;
  print_count: number;
  last_error: string | null;
}

export type SpoolUserStatus = "active" | "pending";

export interface SpoolUserDto {
  id: string;
  username: string;
  display_name: string;
  role: SpoolRole;
  status: SpoolUserStatus;
  avatar_data_url?: string | null;
  has_api_key: boolean;
  created_at: number;
}

export interface SpoolAuthContextDto {
  user_id: string | null;
  username: string;
  display_name: string;
  role: SpoolRole;
  avatar_data_url?: string | null;
  auth_via: string;
}

export interface SpoolAuthMeDto {
  auth_mode: "open" | "token" | "multiuser" | string;
  user: SpoolAuthContextDto;
}

export interface SpoolAuthSessionDto {
  token: string;
  user: SpoolUserDto;
}

export interface SpoolAccountingEntryDto {
  id: string;
  timestamp: number;
  job_id: string;
  file_name: string;
  username: string;
  origin: string;
  project_tag: string | null;
  printer_id: string;
  printer_name: string;
  paper_label: string;
  color_mode: "color" | "mono" | string;
  copies: number;
  estimated_pages: number;
  payload_bytes: number;
}

export interface SpoolBucketTotalsDto {
  jobs: number;
  copies: number;
  pages: number;
  color_pages: number;
  mono_pages: number;
}

export interface SpoolAccountingReportDto {
  total_jobs: number;
  total_copies: number;
  total_pages: number;
  color_pages: number;
  mono_pages: number;
  total_bytes: number;
  by_user: Record<string, SpoolBucketTotalsDto>;
  by_project: Record<string, SpoolBucketTotalsDto>;
  entries: SpoolAccountingEntryDto[];
}

const WEB_TOKEN_KEY = "keyplate.web.spooler.token";

function getWebToken(): string {
  try {
    return localStorage.getItem(WEB_TOKEN_KEY) ?? "";
  } catch {
    return "";
  }
}

function setWebToken(tok: string): void {
  try {
    if (tok) localStorage.setItem(WEB_TOKEN_KEY, tok);
    else localStorage.removeItem(WEB_TOKEN_KEY);
  } catch {
    // ignore
  }
}

async function webFetchJson<T>(
  path: string,
  init: RequestInit = {},
  tokenOverride?: string
): Promise<T> {
  const headers = new Headers(init.headers);
  const tok = (tokenOverride ?? getWebToken()).trim();
  if (tok) headers.set("x-keyplate-token", tok);
  const res = await fetch(path, { ...init, headers });
  if (!res.ok) {
    throw new Error((await res.text()) || `HTTP ${res.status}`);
  }
  if (res.status === 204) return undefined as T;
  return (await res.json()) as T;
}

export async function pickBatchPrintFiles(): Promise<string[]> {
  if (!isTauriRuntime()) {
    const files = await pickBrowserFile(".pdf,image/*", true);
    if (!files.length) return [];
    const fd = new FormData();
    fd.append("origin", "Web");
    for (const f of files) fd.append("file", f, f.name);
    const headers = new Headers();
    const tok = getWebToken().trim();
    if (tok) headers.set("x-keyplate-token", tok);
    const res = await fetch("/api/jobs/upload-multipart", { method: "POST", body: fd, headers });
    if (!res.ok) throw new Error(await res.text());
    return [];
  }
  const chosen = await open({
    multiple: true,
    title: "Add files to Hold queue",
    filters: [
      {
        name: "Documents & Images",
        extensions: ["pdf", "png", "jpg", "jpeg", "tif", "tiff", "webp", "bmp"],
      },
    ],
  });
  const rawPaths = Array.isArray(chosen)
    ? chosen
    : typeof chosen === "string"
      ? [chosen]
      : [];
  return Promise.all(rawPaths.map((p) => importPickedFile(p, "print")));
}

export async function getSpoolerConfig(): Promise<SpoolerConfigDto> {
  if (!isTauriRuntime()) {
    return {
      enabled: true,
      url: window.location.origin,
      token: getWebToken(),
      origin_name: "Web",
    };
  }
  return callRpc<SpoolerConfigDto>("get_spooler_config");
}

export async function saveSpoolerConfig(spooler: SpoolerConfigDto): Promise<SpoolerConfigDto> {
  if (!isTauriRuntime()) {
    setWebToken(spooler.token);
    return spooler;
  }
  return callRpc<SpoolerConfigDto>("save_spooler_config", { spooler });
}

export async function spoolerHealth(
  urlOverride?: string,
  tokenOverride?: string
): Promise<SpoolHealthDto> {
  return callRpc<SpoolHealthDto>("spooler_health", {
    urlOverride: urlOverride ?? null,
    tokenOverride: tokenOverride ?? null,
  });
}

export async function spoolerListJobs(): Promise<SpoolJobDto[]> {
  return callRpc<SpoolJobDto[]>("spooler_list_jobs");
}

export async function spoolerUploadFiles(
  paths: string[],
  printerId: string | null
): Promise<SpoolJobDto[]> {
  return callRpc<SpoolJobDto[]>("spooler_upload_files", { paths, printerId });
}

export async function spoolerDownloadSource(jobId: string, fileName: string): Promise<string> {
  if (!isTauriRuntime()) {
    window.open(`/api/jobs/${encodeURIComponent(jobId)}/source`, "_blank");
    return fileName;
  }
  return callRpc<string>("spooler_download_source", { jobId, fileName });
}

export async function spoolerPrintJob(jobId: string): Promise<SpoolJobDto> {
  return callRpc<SpoolJobDto>("spooler_print_job", { jobId });
}

export async function spoolerBatchPrint(jobIds: string[]): Promise<number> {
  return callRpc<number>("spooler_batch_print", { jobIds });
}

export async function spoolerHoldJob(jobId: string): Promise<SpoolJobDto> {
  return callRpc<SpoolJobDto>("spooler_hold_job", { jobId });
}

export async function spoolerDeleteJob(jobId: string): Promise<void> {
  return callRpc<void>("spooler_delete_job", { jobId });
}

export async function spoolerClearPrinted(): Promise<number> {
  const res = await callRpc<number | { removed?: number }>("spooler_clear_printed");
  return typeof res === "number" ? res : (res.removed ?? 0);
}

// ============================================================================
// Multiutente (RBAC) & Contabilità Stampe (Accounting)
// ============================================================================

export async function spoolerAuthMe(
  urlOverride?: string,
  tokenOverride?: string
): Promise<SpoolAuthMeDto> {
  if (!isTauriRuntime()) {
    return webFetchJson<SpoolAuthMeDto>("/api/auth/me", {}, tokenOverride);
  }
  return callRpc<SpoolAuthMeDto>("spooler_auth_me", {
    urlOverride: urlOverride ?? null,
    tokenOverride: tokenOverride ?? null,
  });
}

export async function spoolerAuthBootstrap(args: {
  urlOverride?: string | null;
  username: string;
  displayName: string;
  password: string;
  avatarDataUrl?: string | null;
}): Promise<SpoolAuthSessionDto> {
  if (!isTauriRuntime()) {
    const res = await webFetchJson<SpoolAuthSessionDto>("/api/auth/bootstrap", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        username: args.username,
        display_name: args.displayName,
        password: args.password,
        avatar_data_url: args.avatarDataUrl ?? null,
      }),
    });
    setWebToken(res.token);
    return res;
  }
  return callRpc<SpoolAuthSessionDto>("spooler_auth_bootstrap", {
    urlOverride: args.urlOverride ?? null,
    username: args.username,
    displayName: args.displayName,
    password: args.password,
    avatarDataUrl: args.avatarDataUrl ?? null,
  });
}

export async function spoolerAuthRegister(args: {
  urlOverride?: string | null;
  username: string;
  displayName: string;
  password: string;
  avatarDataUrl?: string | null;
}): Promise<SpoolUserDto> {
  if (!isTauriRuntime()) {
    return webFetchJson<SpoolUserDto>("/api/auth/register", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        username: args.username,
        display_name: args.displayName,
        password: args.password,
        avatar_data_url: args.avatarDataUrl ?? null,
      }),
    });
  }
  return callRpc<SpoolUserDto>("spooler_auth_register", {
    urlOverride: args.urlOverride ?? null,
    username: args.username,
    displayName: args.displayName,
    password: args.password,
    avatarDataUrl: args.avatarDataUrl ?? null,
  });
}

export async function spoolerUpdateAvatar(
  avatarDataUrl: string | null
): Promise<SpoolUserDto> {
  if (!isTauriRuntime()) {
    return webFetchJson<SpoolUserDto>("/api/auth/avatar", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ avatar_data_url: avatarDataUrl }),
    });
  }
  return callRpc<SpoolUserDto>("spooler_update_avatar", { avatarDataUrl });
}

export async function spoolerUpdateProfile(args: {
  username?: string | null;
  displayName?: string | null;
}): Promise<SpoolUserDto> {
  if (!isTauriRuntime()) {
    return webFetchJson<SpoolUserDto>("/api/auth/profile", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        username: args.username ?? null,
        display_name: args.displayName ?? null,
      }),
    });
  }
  return callRpc<SpoolUserDto>("spooler_update_profile", {
    username: args.username ?? null,
    displayName: args.displayName ?? null,
  });
}

export async function spoolerChangePassword(args: {
  currentPassword: string;
  newPassword: string;
}): Promise<void> {
  if (!isTauriRuntime()) {
    await webFetchJson<void>("/api/auth/password", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        current_password: args.currentPassword,
        new_password: args.newPassword,
      }),
    });
    return;
  }
  return callRpc<void>("spooler_change_password", {
    currentPassword: args.currentPassword,
    newPassword: args.newPassword,
  });
}

export async function spoolerResetUserPassword(
  userId: string,
  newPassword?: string | null
): Promise<string> {
  if (!isTauriRuntime()) {
    const res = await webFetchJson<{ temporary_password: string }>(
      `/api/users/${encodeURIComponent(userId)}/reset-password`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ new_password: newPassword ?? null }),
      }
    );
    return res.temporary_password;
  }
  return callRpc<string>("spooler_reset_user_password", {
    userId,
    newPassword: newPassword ?? null,
  });
}

export async function spoolerAuthLogin(args: {
  urlOverride?: string | null;
  username: string;
  password: string;
}): Promise<SpoolAuthSessionDto> {
  if (!isTauriRuntime()) {
    const res = await webFetchJson<SpoolAuthSessionDto>("/api/auth/login", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        username: args.username,
        password: args.password,
      }),
    });
    setWebToken(res.token);
    return res;
  }
  return callRpc<SpoolAuthSessionDto>("spooler_auth_login", {
    urlOverride: args.urlOverride ?? null,
    username: args.username,
    password: args.password,
  });
}

export async function spoolerAuthLogout(): Promise<void> {
  if (!isTauriRuntime()) {
    await webFetchJson<void>("/api/auth/logout", { method: "POST" }).catch(() => {});
    setWebToken("");
    return;
  }
  return callRpc<void>("spooler_auth_logout");
}

export async function spoolerListUsers(): Promise<SpoolUserDto[]> {
  if (!isTauriRuntime()) {
    return webFetchJson<SpoolUserDto[]>("/api/users");
  }
  return callRpc<SpoolUserDto[]>("spooler_list_users");
}

export async function spoolerCreateUser(args: {
  username: string;
  displayName: string;
  password: string;
  role: SpoolRole;
  avatarDataUrl?: string | null;
}): Promise<SpoolUserDto> {
  if (!isTauriRuntime()) {
    return webFetchJson<SpoolUserDto>("/api/users", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        username: args.username,
        display_name: args.displayName,
        password: args.password,
        role: args.role,
        avatar_data_url: args.avatarDataUrl ?? null,
      }),
    });
  }
  return callRpc<SpoolUserDto>("spooler_create_user", {
    username: args.username,
    displayName: args.displayName,
    password: args.password,
    role: args.role,
    avatarDataUrl: args.avatarDataUrl ?? null,
  });
}

export async function spoolerApproveUser(
  userId: string,
  role?: SpoolRole | null
): Promise<SpoolUserDto> {
  if (!isTauriRuntime()) {
    return webFetchJson<SpoolUserDto>(`/api/users/${encodeURIComponent(userId)}/approve`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ role: role ?? null }),
    });
  }
  return callRpc<SpoolUserDto>("spooler_approve_user", { userId, role: role ?? null });
}

export async function spoolerUpdateUserRole(
  userId: string,
  role: SpoolRole
): Promise<SpoolUserDto> {
  if (!isTauriRuntime()) {
    return webFetchJson<SpoolUserDto>(`/api/users/${encodeURIComponent(userId)}/role`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ role }),
    });
  }
  return callRpc<SpoolUserDto>("spooler_update_user_role", { userId, role });
}

export async function spoolerDeleteUser(userId: string): Promise<void> {
  if (!isTauriRuntime()) {
    await webFetchJson<void>(`/api/users/${encodeURIComponent(userId)}`, { method: "DELETE" });
    return;
  }
  return callRpc<void>("spooler_delete_user", { userId });
}

export async function spoolerRotateApiKey(userId: string): Promise<string> {
  if (!isTauriRuntime()) {
    const res = await webFetchJson<{ api_key: string }>(
      `/api/users/${encodeURIComponent(userId)}/api-key`,
      { method: "POST" }
    );
    return res.api_key;
  }
  return callRpc<string>("spooler_rotate_api_key", { userId });
}

export async function spoolerGetAccounting(args?: {
  user?: string | null;
  project?: string | null;
}): Promise<SpoolAccountingReportDto> {
  if (!isTauriRuntime()) {
    const qs = new URLSearchParams();
    if (args?.user) qs.set("user", args.user);
    if (args?.project) qs.set("project", args.project);
    const suffix = qs.toString() ? `?${qs.toString()}` : "";
    return webFetchJson<SpoolAccountingReportDto>(`/api/accounting${suffix}`);
  }
  return callRpc<SpoolAccountingReportDto>("spooler_get_accounting", {
    user: args?.user ?? null,
    project: args?.project ?? null,
  });
}

export async function spoolerExportAccountingCsv(): Promise<string | null> {
  if (!isTauriRuntime()) {
    const headers = new Headers();
    const tok = getWebToken().trim();
    if (tok) headers.set("x-keyplate-token", tok);
    const res = await fetch("/api/accounting/export.csv", { headers });
    if (!res.ok) throw new Error(await res.text());
    const blob = await res.blob();
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "keyplate-accounting.csv";
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
    return "keyplate-accounting.csv";
  }

  const chosen = await save({
    defaultPath: "keyplate-accounting.csv",
    filters: [{ name: "CSV", extensions: ["csv"] }],
  });
  if (!chosen) return null;
  return callRpc<string>("spooler_export_accounting_csv", { savePath: chosen });
}

export interface SpoolerUpdateStatusDto {
  current_version: string;
  latest_version: string | null;
  update_available: boolean;
  release_url: string | null;
  release_notes: string | null;
  asset_name: string | null;
  asset_url: string | null;
  asset_size: number;
  target_platform: string;
  exe_path: string;
  can_self_update: boolean;
  cannot_update_reason: string | null;
  is_admin: boolean;
}

export interface SpoolerUpdateApplyDto {
  ok: boolean;
  previous_version: string;
  updated_to: string;
  asset_name: string;
  sha256_verified?: boolean;
  ui_updated?: boolean;
  restarting: boolean;
  message: string;
}

export async function spoolerCheckUpdate(): Promise<SpoolerUpdateStatusDto> {
  if (!isTauriRuntime()) {
    return webFetchJson<SpoolerUpdateStatusDto>("/api/system/update");
  }
  return callRpc<SpoolerUpdateStatusDto>("spooler_check_update");
}

export async function spoolerApplyUpdate(): Promise<SpoolerUpdateApplyDto> {
  if (!isTauriRuntime()) {
    return webFetchJson<SpoolerUpdateApplyDto>("/api/system/update/apply", {
      method: "POST",
    });
  }
  return callRpc<SpoolerUpdateApplyDto>("spooler_apply_update");
}
