import { t } from "./i18n.svelte";
import type { AccessoryKey, InstalledAccessories, PpdOptionDto } from "./printTypes";

export interface PpdHelpEntry {
  title: string;
  what: string;
  details: string;
  tip: string;
}

export interface UnifiedPpdGroup {
  id: "color_match" | "pure_black" | "screen" | "smoothing";
  label: string;
  help: PpdHelpEntry;
  matchLabels: string[];
  matchKeywords: string[];
}

export interface AccessorySpec {
  key: AccessoryKey;
  label: string;
  description: string;
  optionPatterns: string[];
}

function helpFromKey(prefix: string): PpdHelpEntry {
  return {
    get title() { return t(`ppd_guide.${prefix}_title`); },
    get what() { return t(`ppd_guide.${prefix}_what`); },
    get details() { return t(`ppd_guide.${prefix}_details`); },
    get tip() { return t(`ppd_guide.${prefix}_tip`); },
  };
}

export const ACCESSORY_CATALOG: AccessorySpec[] = [
  {
    key: "finisher",
    get label() { return t("ppd_guide.acc_finisher_label"); },
    get description() { return t("ppd_guide.acc_finisher_desc"); },
    optionPatterns: ["finisher", "staple", "pinza", "offset", "sfals", "shift", "mailbox", "outputbin"],
  },
  {
    key: "punch_unit",
    get label() { return t("ppd_guide.acc_punch_label"); },
    get description() { return t("ppd_guide.acc_punch_desc"); },
    optionPatterns: ["punch", "buca", "foratura", "foro"],
  },
  {
    key: "saddle_kit",
    get label() { return t("ppd_guide.acc_saddle_label"); },
    get description() { return t("ppd_guide.acc_saddle_desc"); },
    optionPatterns: ["saddle", "sella", "fold", "piega", "booklet", "opuscolo", "binding", "rilegat"],
  },
  {
    key: "cover_inserter",
    get label() { return t("ppd_guide.acc_cover_label"); },
    get description() { return t("ppd_guide.acc_cover_desc"); },
    optionPatterns: ["cover", "copertina", "inserter", "inseritore", "pi-505", "pi-507"],
  },
  {
    key: "lct_tray",
    get label() { return t("ppd_guide.acc_lct_label"); },
    get description() { return t("ppd_guide.acc_lct_desc"); },
    optionPatterns: ["lct", "lu-204", "lu-301", "pc-410"],
  },
  {
    key: "hard_disk",
    get label() { return t("ppd_guide.acc_hdd_label"); },
    get description() { return t("ppd_guide.acc_hdd_desc"); },
    optionPatterns: ["hdd", "harddisk", "disco rigido", "secure", "userbox", "hold", "proof", "auth", "account", "track"],
  },
];

export const PPD_UNIFIED_GROUPS: UnifiedPpdGroup[] = [
  {
    id: "color_match",
    get label() { return t("ppd_guide.grp_color_match_label"); },
    matchLabels: ["corrispondenza colore", "color matching"],
    matchKeywords: ["colormatch", "colmatch"],
    help: helpFromKey("grp_color_match"),
  },
  {
    id: "pure_black",
    get label() { return t("ppd_guide.grp_pure_black_label"); },
    matchLabels: ["nero puro", "pure black"],
    matchKeywords: ["pureblack", "blackgray"],
    help: helpFromKey("grp_pure_black"),
  },
  {
    id: "screen",
    get label() { return t("ppd_guide.grp_screen_label"); },
    matchLabels: ["retino", "screen", "halftone"],
    matchKeywords: ["screen"],
    help: helpFromKey("grp_screen"),
  },
  {
    id: "smoothing",
    get label() { return t("ppd_guide.grp_smoothing_label"); },
    matchLabels: ["smoothing"],
    matchKeywords: ["smoothing"],
    help: helpFromKey("grp_smoothing"),
  },
];

const CORE_KEYWORDS = ["inputslot", "mediatype", "kmduplex", "duplex", "selectcolor", "colormodel"];

const QUALITY_PATTERNS = [
  "glossy",
  "lucida",
  "impostazioni colore",
  "color settings",
  "colorsetting",
  "trapping",
  "sovrastampa",
  "overprint",
  "risparmio toner",
  "toner save",
  "tonersave",
  "evidenziare bordi",
  "edge",
  "risoluz",
  "resolution",
  "quality",
  "qualità",
];

function norm(s: string): string {
  return s.toLowerCase().replace(/\s+/g, " ").trim();
}

export function isInstallableMetaOption(opt: PpdOptionDto): boolean {
  const k = norm(opt.keyword);
  const g = norm(opt.group);
  return (
    k === "pagesize" ||
    k === "pageregion" ||
    k.startsWith("ko") ||
    g.includes("install") ||
    g.includes("opzioni install")
  );
}

export function isCoreHardwareOption(opt: PpdOptionDto): boolean {
  const k = norm(opt.keyword);
  const l = norm(opt.label);
  return (
    CORE_KEYWORDS.some((c) => k === c || k.includes(c)) ||
    l.includes("vassoio carta") ||
    l.includes("paper tray") ||
    l.includes("tipo di carta") ||
    l.includes("media type") ||
    l.includes("tipo di stampa") ||
    l.includes("print type") ||
    l.includes("seleziona colore") ||
    l.includes("select color")
  );
}

export function matchUnifiedGroup(opt: PpdOptionDto): UnifiedPpdGroup | null {
  const k = norm(opt.keyword);
  const l = norm(opt.label);
  for (const g of PPD_UNIFIED_GROUPS) {
    if (
      g.matchLabels.some((m) => l.includes(m)) ||
      g.matchKeywords.some((m) => k.includes(m))
    ) {
      return g;
    }
  }
  return null;
}

export function isQualityOption(opt: PpdOptionDto): boolean {
  if (isInstallableMetaOption(opt) || isCoreHardwareOption(opt)) return false;
  if (matchUnifiedGroup(opt)) return false;
  const hay = `${norm(opt.keyword)} ${norm(opt.label)}`;
  return QUALITY_PATTERNS.some((p) => hay.includes(p));
}

export function requiredAccessoryForOption(opt: PpdOptionDto): AccessoryKey | null {
  if (isCoreHardwareOption(opt) || isQualityOption(opt) || matchUnifiedGroup(opt)) {
    return null;
  }
  const hay = `${norm(opt.keyword)} ${norm(opt.label)} ${norm(opt.group)}`;
  for (const acc of ACCESSORY_CATALOG) {
    if (acc.optionPatterns.some((p) => hay.includes(p))) {
      return acc.key;
    }
  }
  return null;
}

export type PpdBucket =
  | "hidden"
  | "core"
  | "quality"
  | "unified"
  | "addon_unlocked"
  | "addon_locked"
  | "rare";

export function classifyPpdOption(
  opt: PpdOptionDto,
  accessories: InstalledAccessories
): PpdBucket {
  if (isInstallableMetaOption(opt)) return "hidden";
  if (isCoreHardwareOption(opt)) return "core";
  if (matchUnifiedGroup(opt)) return "unified";
  if (isQualityOption(opt)) return "quality";
  const reqAcc = requiredAccessoryForOption(opt);
  if (reqAcc) {
    return accessories[reqAcc] ? "addon_unlocked" : "addon_locked";
  }
  return "rare";
}

export function getPpdHelp(opt: PpdOptionDto): PpdHelpEntry {
  const hay = `${norm(opt.keyword)} ${norm(opt.label)}`;
  const unified = matchUnifiedGroup(opt);
  if (unified) return unified.help;

  const rules: [string[], string][] = [
    [["inputslot", "vassoio carta", "paper tray"], "h_inputslot"],
    [["mediatype", "tipo di carta", "media type"], "h_mediatype"],
    [["duplex", "tipo di stampa", "print type"], "h_duplex"],
    [["selectcolor", "seleziona colore", "select color", "colormodel"], "h_selectcolor"],
    [["glossy", "carta lucida"], "h_glossy"],
    [["impostazioni colore", "color settings", "colorsetting"], "h_colorsetting"],
    [["trapping"], "h_trapping"],
    [["sovrastampa", "overprint"], "h_overprint"],
    [["risparmio toner", "toner save", "tonersave"], "h_tonersave"],
    [["evidenziare bordi", "edge"], "h_edge"],
    [["collat", "fascicol"], "h_collate"],
    [["binding", "rilegat"], "h_binding"],
    [["interfoglio", "ohp", "interleav"], "h_ohp"],
    [["blank", "vuot"], "h_blank"],
    [["rotat", "ruota", "180"], "h_rotate"],
    [["order", "ordine"], "h_order"],
    [["resol", "risoluz"], "h_resolution"],
    [["carbon", "carbone"], "h_carbon"],
    [["banner", "striscion"], "h_banner"],
    [["shift", "spost"], "h_shift"],
    [["combin", "n-up", "layout"], "h_combine"],
    [["staple", "pinza"], "h_staple"],
    [["punch", "buca", "fora"], "h_punch"],
    [["fold", "piega", "saddle", "sella"], "h_fold"],
    [["offset", "sfals"], "h_offset"],
  ];

  for (const [needles, key] of rules) {
    if (needles.some((n) => hay.includes(n))) {
      return helpFromKey(key);
    }
  }

  const choiceList = opt.choices
    .slice(0, 6)
    .map((c) => c.label || c.keyword)
    .join(", ");
  const choicesText = choiceList
    ? `${choiceList}${opt.choices.length > 6 ? "…" : ""}`
    : "";
  const defaultVal = opt.default_choice ?? "Default";

  return {
    title: opt.label || opt.keyword,
    what: t("ppd_guide.h_fallback_what", { keyword: opt.keyword }),
    details: choicesText
      ? t("ppd_guide.h_fallback_details_choices", { choices: choicesText, default: defaultVal })
      : t("ppd_guide.h_fallback_details_default", { default: defaultVal }),
    tip: t("ppd_guide.h_fallback_tip"),
  };
}