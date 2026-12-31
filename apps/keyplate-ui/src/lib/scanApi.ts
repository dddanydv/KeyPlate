import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { isTauriRuntime } from "./api";

export type ScanSourceKey = "platen" | "adf" | "adf_duplex";
export type ScanColorKey = "color" | "grayscale" | "bw";
export type ScanPaperKey = "a4" | "a3" | "a5" | "letter" | "auto";
export type ScanExportFormat = "pdf" | "jpeg" | "png";

export interface ScannerProbeDto {
  printer_name: string;
  ip: string;
  online: boolean;
  discovered_via_wsd: boolean;
  endpoint_url: string;
  message: string;
}

export interface ScanPageDto {
  id: number;
  index: number;
  dpi: number;
  width_px: number;
  height_px: number;
  size_bytes: number;
  preview_data_url: string;
}

export interface ScanSessionSnapshot {
  pages: ScanPageDto[];
  total_bytes: number;
}

export interface AcquireScanRequest {
  printer_id: string | null;
  source: ScanSourceKey;
  dpi: number;
  color: ScanColorKey;
  paper: ScanPaperKey;
  brightness: number;
  contrast: number;
  replace_session: boolean;
}

export interface ExportScanRequest {
  printer_id: string | null;
  format: ScanExportFormat;
  export_path: string;
}

export interface ExportScanResponse {
  format: string;
  pages_count: number;
  saved_files: string[];
  total_bytes: number;
  message: string;
}

export async function probeWsdScanner(
  printerId: string | null
): Promise<ScannerProbeDto> {
  if (!isTauriRuntime()) {
    return {
      printer_name: "Konica Minolta bizhub C224e",
      ip: "192.168.1.252",
      online: true,
      discovered_via_wsd: false,
      endpoint_url: "http://192.168.1.252:8080/ScannerService",
      message: "Modalità anteprima browser (WSD non attivo fuori da Tauri)",
    };
  }
  return invoke<ScannerProbeDto>("probe_wsd_scanner", { printerId });
}

export async function getScanSession(): Promise<ScanSessionSnapshot> {
  if (!isTauriRuntime()) {
    return { pages: [], total_bytes: 0 };
  }
  return invoke<ScanSessionSnapshot>("get_scan_session");
}

export async function acquireScanPages(
  req: AcquireScanRequest
): Promise<ScanSessionSnapshot> {
  if (!isTauriRuntime()) {
    throw new Error("La scansione WSD richiede l'app desktop Tauri.");
  }
  return invoke<ScanSessionSnapshot>("acquire_scan_pages", { req });
}

export async function rotateScanPage(
  pageId: number,
  clockwise: boolean
): Promise<ScanSessionSnapshot> {
  return invoke<ScanSessionSnapshot>("rotate_scan_page", { pageId, clockwise });
}

export async function reorderScanPage(
  pageId: number,
  delta: number
): Promise<ScanSessionSnapshot> {
  return invoke<ScanSessionSnapshot>("reorder_scan_page", { pageId, delta });
}

export async function deleteScanPage(pageId: number): Promise<ScanSessionSnapshot> {
  return invoke<ScanSessionSnapshot>("delete_scan_page", { pageId });
}

export async function clearScanSession(): Promise<ScanSessionSnapshot> {
  return invoke<ScanSessionSnapshot>("clear_scan_session");
}

export async function exportScanSession(
  req: ExportScanRequest
): Promise<ExportScanResponse> {
  return invoke<ExportScanResponse>("export_scan_session", { req });
}

export async function pickScanExportPath(
  format: ScanExportFormat
): Promise<string | null> {
  if (!isTauriRuntime()) return null;

  const stamp = new Date().toISOString().slice(0, 10);
  const ext = format === "pdf" ? "pdf" : format === "png" ? "png" : "jpg";
  const filterName =
    format === "pdf"
      ? "Documento PDF"
      : format === "png"
        ? "Immagine PNG"
        : "Immagine JPEG";

  const selected = await save({
    title: "Esporta scansione",
    defaultPath: `scansione_${stamp}.${ext}`,
    filters: [{ name: filterName, extensions: [ext] }],
  });

  return typeof selected === "string" ? selected : null;
}