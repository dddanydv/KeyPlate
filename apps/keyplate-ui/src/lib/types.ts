export type NavTab = "dashboard" | "print" | "scan" | "maintenance" | "settings";
export type SettingsCategory = "printers" | "network" | "color" | "system" | "about";
export type MaintFilter = "all" | "drums" | "developers" | "mechanical";
export type PrintSubView = "simple" | "sheet" | "impose" | "color" | "hardware";

export interface SupplyInfo {
  index: number;
  name: string;
  supply_type: string;
  color: string | null;
  max_capacity: number;
  level: number;
  percent: number | null;
  status_label: string;
}

export interface InputTrayInfo {
  index: number;
  name: string;
  media_name: string | null;
  max_capacity: number;
  current_level: number;
  width_mm: number | null;
  height_mm: number | null;
  paper_size_guess: string | null;
  status_label: string;
}

export interface PrinterAlert {
  index: number;
  severity: string;
  description: string;
}

export interface KmCounters {
  total_color: number | null;
  total_mono: number | null;
  copy_total: number | null;
  print_total: number | null;
  scan_total: number | null;
}

export interface PrinterTelemetry {
  host: string;
  sys_name: string | null;
  sys_descr: string | null;
  model: string | null;
  serial_number: string | null;
  uptime_seconds: number | null;
  device_status: string | null;
  printer_status: string | null;
  display_lines: string[];
  total_pages: number | null;
  km_counters: KmCounters | null;
  supplies: SupplyInfo[];
  input_trays: InputTrayInfo[];
  alerts: PrinterAlert[];
}

export type PrinterProtocolKey = "raw9100" | "ipp";

export interface PrinterProfile {
  id: string;
  name: string;
  ip: string;
  protocol?: PrinterProtocolKey;
  raw_port: number;
  ipp_port?: number;
  ipp_path?: string;
  snmp_community: string;
  ppd_path: string;
  default_cmyk_icc: string | null;
  model_profile?: string | null;
}

export interface KeyplateConfig {
  default_printer: string;
  printers: PrinterProfile[];
}