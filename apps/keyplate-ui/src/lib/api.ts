import { invoke } from "@tauri-apps/api/core";
import type { KeyplateConfig, PrinterTelemetry } from "./types";

export const isTauriRuntime = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const MOCK_CONFIG: KeyplateConfig = {
  default_printer: "c224e",
  printers: [
    {
      id: "c224e",
      name: "Konica Minolta bizhub C224e",
      ip: "192.168.1.252",
      raw_port: 9100,
      snmp_community: "public",
      ppd_path: "tests/fixtures/bizhub-c224e.ppd",
      default_cmyk_icc: "CoatedFOGRA39.icc",
    },
  ],
};

const MOCK_TELEMETRY: PrinterTelemetry = {
  host: "192.168.1.252",
  sys_name: "KMAA4475",
  sys_descr: "KONICA MINOLTA bizhub C224e",
  model: "KONICA MINOLTA bizhub C224e",
  serial_number: "A5C4021198575",
  uptime_seconds: 6420,
  device_status: "Avviso (Warning)",
  printer_status: "Pronto (Idle)",
  display_lines: [],
  total_pages: 115884,
  km_counters: {
    total_color: 75658,
    total_mono: 22201,
    print_total: 39374,
    copy_total: 6607,
    scan_total: 74413,
  },
  supplies: [
    { index: 1, name: "Toner (Cyan)", supply_type: "Toner", color: "cyan", max_capacity: 100, level: 34, percent: 34, status_label: "34%" },
    { index: 2, name: "Toner (Magenta)", supply_type: "Toner", color: "magenta", max_capacity: 100, level: 38, percent: 38, status_label: "38%" },
    { index: 3, name: "Toner (Yellow)", supply_type: "Toner", color: "yellow", max_capacity: 100, level: 39, percent: 39, status_label: "39%" },
    { index: 4, name: "Toner (Black)", supply_type: "Toner", color: "black", max_capacity: 100, level: 27, percent: 27, status_label: "27%" },
    { index: 5, name: "Drum Cartridge (Cyan)", supply_type: "Tamburo / Unità Immagine (OPC)", color: "cyan", max_capacity: 100, level: 67, percent: 67, status_label: "67%" },
    { index: 6, name: "Drum Cartridge (Black)", supply_type: "Tamburo / Unità Immagine (OPC)", color: "black", max_capacity: 100, level: 36, percent: 36, status_label: "36%" },
    { index: 7, name: "Waste Toner Box", supply_type: "Recupero Toner", color: null, max_capacity: 100, level: -3, percent: null, status_label: "OK (presente)" },
    { index: 8, name: "Fusing Unit", supply_type: "Fusore", color: null, max_capacity: 100, level: 81, percent: 81, status_label: "81%" },
    { index: 9, name: "Image Transfer Belt Unit", supply_type: "Cinghia Trasferimento", color: null, max_capacity: 100, level: 62, percent: 62, status_label: "62%" },
    { index: 10, name: "Ozone Filter", supply_type: "Filtro Ozono", color: null, max_capacity: 100, level: 90, percent: 90, status_label: "90%" },
  ],
  input_trays: [
    { index: 1, name: "Tray 1", media_name: null, max_capacity: 500, current_level: 50, width_mm: 297, height_mm: 210, paper_size_guess: "A4", status_label: "10%" },
    { index: 2, name: "Tray 2", media_name: null, max_capacity: 500, current_level: 50, width_mm: 297, height_mm: 420, paper_size_guess: "A3", status_label: "10%" },
    { index: 3, name: "Bypass Tray", media_name: null, max_capacity: 150, current_level: 0, width_mm: 297, height_mm: 210, paper_size_guess: "A4", status_label: "Vuoto / Esaurito (0%)" },
  ],
  alerts: [
    { index: 1, severity: "Avviso", description: "Low Paper Tray1" },
    { index: 2, severity: "Avviso", description: "Low Paper Tray2" },
  ],
};

export async function getConfig(): Promise<KeyplateConfig> {
  if (!isTauriRuntime()) return MOCK_CONFIG;
  return invoke<KeyplateConfig>("get_config");
}

export async function getPrinterStatus(
  ip: string,
  community: string,
  modelProfile?: string | null
): Promise<PrinterTelemetry> {
  if (!isTauriRuntime()) return MOCK_TELEMETRY;
  return invoke<PrinterTelemetry>("get_printer_status", {
    ip,
    community,
    modelProfile: modelProfile ?? null,
  });
}

export async function callRpc<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauriRuntime()) {
    return invoke<T>(cmd, args);
  }
  const res = await fetch(`/api/rpc/${encodeURIComponent(cmd)}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(args ?? {}),
  });
  if (!res.ok) {
    const txt = await res.text().catch(() => res.statusText);
    throw new Error(txt || `RPC ${cmd} fallita (${res.status})`);
  }
  return res.json() as Promise<T>;
}

export function pickBrowserFile(accept: string, multiple = false): Promise<File[]> {
  return new Promise((resolve) => {
    if (typeof document === "undefined") return resolve([]);
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.multiple = multiple;
    input.style.display = "none";
    input.onchange = () => {
      const files = input.files ? Array.from(input.files) : [];
      input.remove();
      resolve(files);
    };
    document.body.appendChild(input);
    input.click();
  });
}

export async function importPickedFile(
  source: string,
  bucket: "ppd" | "print" = "print"
): Promise<string> {
  if (!isTauriRuntime()) return source;
  if (!source.startsWith("content://") && !source.startsWith("file://")) {
    return source;
  }
  return invoke<string>("import_picked_file", { source, bucket });
}