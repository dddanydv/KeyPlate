import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { importPickedFile, isTauriRuntime } from "./api";
import type { PaperFamilySpec } from "./paperCatalog";
import {
  DEFAULT_ACCESSORIES,
  type CustomPaperDto,
  type DuplexCalibrationDto,
  type ExecutePrintRequest,
  type ExecutePrintResponse,
  type IccProfileInfo,
  type InstalledAccessories,
  type PpdConflictDto,
  type PpdSummaryDto,
  type PrintFileInfo,
  type PrintPresetDto,
  type SoftProofRequest,
  type SoftProofResponse,
} from "./printTypes";

export async function pickPrintFile(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const chosen = await open({
    multiple: false,
    title: "Seleziona immagine o PDF da stampare",
    filters: [
      {
        name: "Documenti e Immagini",
        extensions: ["png", "jpg", "jpeg", "tif", "tiff", "webp", "bmp", "pdf"],
      },
      { name: "Immagini", extensions: ["png", "jpg", "jpeg", "tif", "tiff", "webp", "bmp"] },
      { name: "PDF", extensions: ["pdf"] },
    ],
  });
  if (typeof chosen !== "string") return null;
  return importPickedFile(chosen, "print");
}

export async function pickExportJobPath(isPdf: boolean, baseName: string): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const ext = isPdf ? "pjl" : "ps";
  const cleanBase = baseName.replace(/\.[^.]+$/, "");
  const chosen = await save({
    title: "Esporta job di stampa",
    defaultPath: `${cleanBase}_keyplate.${ext}`,
    filters: [
      {
        name: isPdf ? "Job PJL PDF Direct" : "PostScript Level 3",
        extensions: [ext],
      },
    ],
  });
  return chosen ?? null;
}

export async function listIccProfiles(): Promise<IccProfileInfo[]> {
  if (!isTauriRuntime()) return [];
  return invoke<IccProfileInfo[]>("list_icc_profiles");
}

export async function inspectPrintFile(path: string): Promise<PrintFileInfo> {
  return invoke<PrintFileInfo>("inspect_print_file", { path });
}

export async function getPpdOptions(ppdPath: string): Promise<PpdSummaryDto> {
  if (!isTauriRuntime()) {
    return { model_name: "Preview Browser", options: [] };
  }
  return invoke<PpdSummaryDto>("get_ppd_options", { ppdPath });
}

export async function validatePpdOptions(
  ppdPath: string,
  selected: Record<string, string>
): Promise<PpdConflictDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PpdConflictDto[]>("validate_ppd_options", { ppdPath, selected });
}

export async function renderSoftproof(req: SoftProofRequest): Promise<SoftProofResponse> {
  return invoke<SoftProofResponse>("render_softproof", { req });
}

export async function executePrintJob(req: ExecutePrintRequest): Promise<ExecutePrintResponse> {
  return invoke<ExecutePrintResponse>("execute_print_job", { req });
}

export async function listPrintPresets(): Promise<PrintPresetDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PrintPresetDto[]>("list_print_presets");
}

export async function savePrintPreset(preset: PrintPresetDto): Promise<PrintPresetDto[]> {
  return invoke<PrintPresetDto[]>("save_print_preset", { preset });
}

export async function deletePrintPreset(id: string): Promise<PrintPresetDto[]> {
  return invoke<PrintPresetDto[]>("delete_print_preset", { id });
}

export async function getMediaAliases(): Promise<Record<string, string>> {
  if (!isTauriRuntime()) return {};
  return invoke<Record<string, string>>("get_media_aliases");
}

export async function saveMediaAliases(
  aliases: Record<string, string>
): Promise<Record<string, string>> {
  return invoke<Record<string, string>>("save_media_aliases", { aliases });
}

function dtoToPaperSpec(d: CustomPaperDto): PaperFamilySpec {
  return {
    id: d.id,
    name: d.name,
    shortName: d.short_name,
    examples: d.examples,
    weightsGsm: d.weights_gsm,
    defaultWeightGsm: d.default_weight_gsm,
    iccKind: d.icc_kind === "coated" ? "coated" : "uncoated",
    defaultIntent: d.default_intent,
    qualityProfile: d.quality_profile,
    tacPct: d.tac_pct,
    pureGrayDefault: d.pure_gray_default,
    glossyMode: d.glossy_mode,
    forceBypass: d.force_bypass,
    allowDuplex: d.allow_duplex,
    risk: d.risk === "caution" ? "caution" : "ok",
    trayTip: d.tray_tip,
    summary: d.summary,
    machineNotes: d.machine_notes,
    isCustom: true,
  };
}

function paperSpecToDto(p: PaperFamilySpec): CustomPaperDto {
  return {
    id: p.id,
    name: p.name,
    short_name: p.shortName,
    examples: p.examples,
    weights_gsm: p.weightsGsm,
    default_weight_gsm: p.defaultWeightGsm,
    icc_kind: p.iccKind,
    default_intent: p.defaultIntent,
    quality_profile: p.qualityProfile,
    tac_pct: p.tacPct,
    pure_gray_default: p.pureGrayDefault,
    glossy_mode: p.glossyMode,
    force_bypass: p.forceBypass,
    allow_duplex: p.allowDuplex,
    risk: p.risk,
    tray_tip: p.trayTip,
    summary: p.summary,
    machine_notes: p.machineNotes,
  };
}

export async function getCustomPapers(): Promise<PaperFamilySpec[]> {
  if (!isTauriRuntime()) return [];
  const rows = await invoke<CustomPaperDto[]>("get_custom_papers");
  return rows.map(dtoToPaperSpec);
}

export async function saveCustomPaper(paper: PaperFamilySpec): Promise<PaperFamilySpec[]> {
  const rows = await invoke<CustomPaperDto[]>("save_custom_paper", {
    paper: paperSpecToDto(paper),
  });
  return rows.map(dtoToPaperSpec);
}

export async function deleteCustomPaper(id: string): Promise<PaperFamilySpec[]> {
  const rows = await invoke<CustomPaperDto[]>("delete_custom_paper", { id });
  return rows.map(dtoToPaperSpec);
}

export async function getInstalledAccessories(): Promise<InstalledAccessories> {
  if (!isTauriRuntime()) return { ...DEFAULT_ACCESSORIES };
  return invoke<InstalledAccessories>("get_installed_accessories");
}

export async function saveInstalledAccessories(
  accessories: InstalledAccessories
): Promise<InstalledAccessories> {
  return invoke<InstalledAccessories>("save_installed_accessories", { accessories });
}

export async function getDuplexCalibration(
  printerId: string | null
): Promise<DuplexCalibrationDto> {
  if (!isTauriRuntime()) {
    return {
      back_offset_x_mm: 0,
      back_offset_y_mm: 0,
      back_mirror_x: false,
      back_rotate_180: false,
      back_skip_marks: false,
    };
  }
  return invoke<DuplexCalibrationDto>("get_duplex_calibration", { printerId });
}

export async function saveDuplexCalibration(
  printerId: string | null,
  calibration: DuplexCalibrationDto
): Promise<DuplexCalibrationDto> {
  return invoke<DuplexCalibrationDto>("save_duplex_calibration", {
    printerId,
    calibration,
  });
}
export async function takePendingOpenFile(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>("take_pending_open_file");
}

export async function takePendingSharedFiles(): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  return invoke<string[]>("take_pending_shared_files");
}

export interface CalibrationSheetRequest {
  printer_id: string | null;
  paper: string;
  custom_width_mm: number;
  custom_height_mm: number;
  back_offset_x_mm: number;
  back_offset_y_mm: number;
  back_rotate_180: boolean;
  ppd_options: Record<string, string>;
  force_constraints: boolean;
}

export async function printDuplexCalibrationSheet(
  req: CalibrationSheetRequest
): Promise<string> {
  return invoke<string>("print_duplex_calibration_sheet", { req });
}