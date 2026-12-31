export type PreviewViewMode =
  | "softproof"
  | "original"
  | "tac_alert"
  | "plate_c"
  | "plate_m"
  | "plate_y"
  | "plate_k";

export type PaperKey = "a4" | "a3" | "sra3" | "a5" | "letter" | "legal" | "tabloid" | "super_b" | "statement" | "custom";
export type FitKey = "fit" | "fill" | "actual";
export type OrientationKey = "auto" | "portrait" | "landscape";
export type IntentKey = "perceptual" | "relative" | "saturation" | "absolute";
export type PdfDuplexKey = "off" | "long_edge" | "short_edge";
export type PdfModeKey = "direct" | "rip";
export type PrintExecMode = "dry_run" | "export" | "print" | "spool_hold" | "spool_print";
export type RegistrationTargetKey = "off" | "even" | "all";
export type ImposeModeKey = "step_repeat" | "nup" | "booklet";
export type BookletBindingKey = "left" | "right";
export type VdpOrderKey = "cut_and_stack" | "sequential";
export type VdpFontKey = "helvetica_bold" | "courier_bold" | "times_bold";
export type VdpColorKey = "pure_black_k" | "red";
export type VdpPerfColorKey = "pure_black_k" | "gray_k" | "red";

export interface VdpConfigDto {
  enabled: boolean;
  prefix: string;
  suffix: string;
  start_number: number;
  end_number: number;
  pad_digits: number;
  order: VdpOrderKey;
  font: VdpFontKey;
  font_size_pt: number;
  color: VdpColorKey;
  rotation_deg: number;
  pos1_x_mm: number;
  pos1_y_mm: number;
  pos2_enabled: boolean;
  pos2_x_mm: number;
  pos2_y_mm: number;
  pos2_rotation_deg: number;
  perf_line_enabled: boolean;
  perf_line_horizontal: boolean;
  perf_line_x_mm: number;
  perf_line_color: VdpPerfColorKey;
  perf_line_width_pt: number;
  perf_line_opacity_pct: number;
}

export interface VdpTextOverlayMm {
  target?: "pos1" | "pos2";
  x_mm: number;
  y_mm: number;
  text: string;
  font_size_mm: number;
  font_family: string;
  color_hex: string;
  rotation_deg: number;
}

export interface VdpPerfLineMm {
  x1_mm: number;
  y1_mm: number;
  x2_mm: number;
  y2_mm: number;
  horizontal: boolean;
  color_hex?: string;
  stroke_width_pt?: number;
  opacity?: number;
}

export interface DuplexCalibrationDto {
  back_offset_x_mm: number;
  back_offset_y_mm: number;
  back_mirror_x: boolean;
  back_rotate_180: boolean;
  back_skip_marks: boolean;
}
export interface PdfPreflightCheck {
  code: string;
  severity: "ok" | "info" | "warn";
  value: string | null;
}

export interface PdfPreflightInfo {
  color_spaces: string[];
  output_intent: string | null;
  pdfx_version: string | null;
  has_spot_colors: boolean;
  recommended_mode: PdfModeKey;
  summary: string;
  recommendation: string;
  has_trim_box?: boolean;
  has_bleed_box?: boolean;
  bleed_mm?: number | null;
  has_transparency?: boolean;
  font_count?: number;
  unembedded_fonts?: number;
  checks?: PdfPreflightCheck[];
}

export interface PrintFileInfo {
  path: string;
  file_name: string;
  kind: "image" | "pdf";
  size_bytes: number;
  width_px: number | null;
  height_px: number | null;
  pdf_version: string | null;
  pdf_pages: number | null;
  pdf_page_mm: [number, number] | null;
  pdf_encrypted: boolean;
  pdf_preflight: PdfPreflightInfo | null;
  pdfium_available: boolean;
}

export interface IccProfileInfo {
  path: string | null;
  description: string | null;
  copyright: string | null;
  version: string;
  color_space: string | { Other: string };
  pcs: string | { Other: string };
  device_class: string | { Other: string };
  default_intent: string;
  size_bytes: number;
  moxcms_supported: boolean;
}

export interface PpdChoiceDto {
  keyword: string;
  label: string;
}

export interface PpdOptionDto {
  keyword: string;
  label: string;
  group: string;
  default_choice: string | null;
  choices: PpdChoiceDto[];
}

export interface PpdSummaryDto {
  model_name: string;
  options: PpdOptionDto[];
}

export interface PpdConflictDto {
  option1: string;
  value1: string;
  option2: string;
  value2: string;
}

export interface CmykStats {
  width: number;
  height: number;
  used_icc: boolean;
  avg_c_pct: number;
  avg_m_pct: number;
  avg_y_pct: number;
  avg_k_pct: number;
  max_tac_pct: number;
  pixels_over_300_tac_pct: number;
}

export interface CellGeometry {
  col: number;
  row: number;
  clip_x_pct: number;
  clip_y_pct: number;
  clip_w_pct: number;
  clip_h_pct: number;
  draw_x_pct: number;
  draw_y_pct: number;
  draw_w_pct: number;
  draw_h_pct: number;
  trim_x_pct: number;
  trim_y_pct: number;
  trim_w_pct: number;
  trim_h_pct: number;
}

export interface SheetGeometry {
  page_w_mm: number;
  page_h_mm: number;
  clip_x_pct: number;
  clip_y_pct: number;
  clip_w_pct: number;
  clip_h_pct: number;
  draw_x_pct: number;
  draw_y_pct: number;
  draw_w_pct: number;
  draw_h_pct: number;
  cols: number;
  rows: number;
  gap_x_pct: number;
  gap_y_pct: number;
  trim_w_mm: number;
  trim_h_mm: number;
  bleed_mm: number;
  fits_on_sheet: boolean;
  crop_marks: boolean;
  fold_marks?: boolean;
  full_sheet_rendered?: boolean;
  is_back_side?: boolean;
  sheet_label?: string | null;
  cells: CellGeometry[];
  vdp_texts?: VdpTextOverlayMm[];
  vdp_perf_lines?: VdpPerfLineMm[];
}

export type ImageColorMode = "rgb" | "cmyk" | "gray";
export type PreflightSeverity = "ok" | "info" | "warn";

export interface ImagePreflightReport {
  width: number;
  height: number;
  color_mode: ImageColorMode;
  embedded_profile: IccProfileInfo | null;
  embedded_icc_used: boolean;
  same_as_destination: boolean;
  severity: PreflightSeverity;
  summary: string;
  recommendation: string;
}

export interface SoftProofResponse {
  data_url: string;
  source_width: number;
  source_height: number;
  preview_width: number;
  preview_height: number;
  rotated_90: boolean;
  effective_dpi: number;
  stats: CmykStats;
  pixels_over_warn_tac_pct?: number;
  geometry: SheetGeometry;
  preflight: ImagePreflightReport;
  pdf_page: number | null;
  pdf_total_pages: number | null;
}

export interface PrintPresetDto {
  id: string;
  label: string;
  paper: PaperKey;
  custom_width_mm: number;
  custom_height_mm: number;
  fit: FitKey;
  orientation: OrientationKey;
  margin_mm: number;
  max_dpi: number;
  cmyk_icc: string | null;
  intent: IntentKey;
  pure_gray: boolean;
  tac_limit_pct: number;
  ppd_options: Record<string, string>;
  pdf_duplex: PdfDuplexKey;
  pdf_grayscale: boolean;
}

export interface SoftProofRequest {
  path: string;
  paper: PaperKey;
  custom_width_mm: number;
  custom_height_mm: number;
  fit: FitKey;
  orientation: OrientationKey;
  margin_mm: number;
  source_space: string;
  cmyk_icc: string | null;
  intent: IntentKey;
  preserve_pure_black: boolean;
  preserve_pure_gray: boolean;
  tac_limit_pct: number | null;
  tac_warn_pct: number;
  view_mode: PreviewViewMode;
  pdf_page?: number | null;
  force_grayscale?: boolean;
  simulate_toner_save?: boolean;
  grid_cols?: number;
  grid_rows?: number;
  grid_gap_mm?: number;
  bleed_mm?: number;
  item_width_mm?: number | null;
  item_height_mm?: number | null;
  crop_marks?: boolean;
  prepress_brightness?: number;
  prepress_contrast?: number;
  prepress_gamma?: number;
  prepress_saturation?: number;
  auto_bleed?: boolean;
  reg_target?: RegistrationTargetKey;
  back_offset_x_mm?: number;
  back_offset_y_mm?: number;
  back_mirror_x?: boolean;
  back_rotate_180?: boolean;
  back_skip_marks?: boolean;
  pdf_page_range?: string;
  impose_mode?: ImposeModeKey;
  booklet_binding?: BookletBindingKey;
  booklet_creep_mm?: number;
  booklet_gutter_mm?: number;
  booklet_fold_marks?: boolean;
  booklet_crop_marks?: boolean;
  vdp?: VdpConfigDto;
}

export interface ExecutePrintRequest {
  path: string;
  printer_id: string | null;
  mode: PrintExecMode;
  export_path: string | null;
  paper: PaperKey;
  custom_width_mm: number;
  custom_height_mm: number;
  fit: FitKey;
  orientation: OrientationKey;
  margin_mm: number;
  copies: number;
  max_dpi: number;
  source_space: string;
  cmyk_icc: string | null;
  intent: IntentKey;
  preserve_pure_black: boolean;
  preserve_pure_gray: boolean;
  tac_limit_pct: number | null;
  ppd_options: Record<string, string>;
  force_constraints: boolean;
  pdf_duplex: PdfDuplexKey;
  pdf_grayscale: boolean;
  pdf_mode?: PdfModeKey;
  pdf_page_range?: string;
  grid_cols?: number;
  grid_rows?: number;
  grid_gap_mm?: number;
  bleed_mm?: number;
  item_width_mm?: number | null;
  item_height_mm?: number | null;
  crop_marks?: boolean;
  prepress_brightness?: number;
  prepress_contrast?: number;
  prepress_gamma?: number;
  prepress_saturation?: number;
  auto_bleed?: boolean;
  reg_target?: RegistrationTargetKey;
  back_offset_x_mm?: number;
  back_offset_y_mm?: number;
  back_mirror_x?: boolean;
  back_rotate_180?: boolean;
  back_skip_marks?: boolean;
  impose_mode?: ImposeModeKey;
  booklet_binding?: BookletBindingKey;
  booklet_creep_mm?: number;
  booklet_gutter_mm?: number;
  booklet_fold_marks?: boolean;
  booklet_crop_marks?: boolean;
  vdp?: VdpConfigDto;
  spool_job_id?: string | null;
  spool_paper_label?: string;
  spool_engine_label?: string;
}

export interface ExecutePrintResponse {
  mode: string;
  kind: string;
  printer_name: string;
  job_bytes: number;
  compressed_cmyk_bytes: number | null;
  printed_dims: [number, number] | null;
  rotated_90: boolean;
  color_stats: CmykStats | null;
  exported_to: string | null;
  message: string;
}

export interface PrintFormState {
  paper: PaperKey;
  custom_width_mm: number;
  custom_height_mm: number;
  fit: FitKey;
  orientation: OrientationKey;
  margin_mm: number;
  copies: number;
  max_dpi: number;
  source_space: string;
  cmyk_icc: string | null;
  intent: IntentKey;
  preserve_pure_black: boolean;
  preserve_pure_gray: boolean;
  tac_limit_enabled: boolean;
  tac_limit_pct: number;
  tac_warn_pct: number;
  ppd_options: Record<string, string>;
  force_constraints: boolean;
  pdf_duplex: PdfDuplexKey;
  pdf_grayscale: boolean;
  pdf_mode: PdfModeKey;
  pdf_page_range: string;
  grid_cols: number;
  grid_rows: number;
  grid_gap_mm: number;
  bleed_mm: number;
  item_width_mm: number | null;
  item_height_mm: number | null;
  crop_marks: boolean;
  prepress_brightness: number;
  prepress_contrast: number;
  prepress_gamma: number;
  prepress_saturation: number;
  auto_bleed: boolean;
  reg_target: RegistrationTargetKey;
  back_offset_x_mm: number;
  back_offset_y_mm: number;
  back_mirror_x: boolean;
  back_rotate_180: boolean;
  back_skip_marks: boolean;
  impose_mode: ImposeModeKey;
  booklet_binding: BookletBindingKey;
  booklet_creep_mm: number;
  booklet_gutter_mm: number;
  booklet_fold_marks: boolean;
  booklet_crop_marks: boolean;
  vdp: VdpConfigDto;
}

export type AccessoryKey =
  | "finisher"
  | "punch_unit"
  | "saddle_kit"
  | "cover_inserter"
  | "lct_tray"
  | "hard_disk";

export interface InstalledAccessories {
  finisher: boolean;
  punch_unit: boolean;
  saddle_kit: boolean;
  cover_inserter: boolean;
  lct_tray: boolean;
  hard_disk: boolean;
}

export const DEFAULT_ACCESSORIES: InstalledAccessories = {
  finisher: false,
  punch_unit: false,
  saddle_kit: false,
  cover_inserter: false,
  lct_tray: false,
  hard_disk: false,
};

export interface CustomPaperDto {
  id: string;
  name: string;
  short_name: string;
  examples: string;
  weights_gsm: number[];
  default_weight_gsm: number;
  icc_kind: "coated" | "uncoated";
  default_intent: IntentKey;
  quality_profile: "photo" | "graphic" | "document";
  tac_pct: number;
  pure_gray_default: boolean;
  glossy_mode: boolean;
  force_bypass: boolean;
  allow_duplex: boolean;
  risk: "ok" | "caution";
  tray_tip: string;
  summary: string;
  machine_notes: string[];
}