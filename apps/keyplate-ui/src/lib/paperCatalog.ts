import { t } from "./i18n.svelte";
import type {
  IccProfileInfo,
  IntentKey,
  PaperKey,
  PdfDuplexKey,
  PpdOptionDto,
  PpdSummaryDto,
} from "./printTypes";

export type PaperFamilyId = string;
export type RiskLevel = "ok" | "caution";
export type IccKind = "coated" | "uncoated";
export type QualityProfile = "photo" | "graphic" | "document";

export interface PpdWeightClass {
  id: string;
  label: string;
  rangeGsm: string;
  minGsm: number;
  maxGsm: number;
  trayRule: string;
  duplexAllowed: boolean;
  fuserNote: string;
  keywordHints: string[];
  labelHints: string[];
}

export interface PaperFamilySpec {
  id: PaperFamilyId;
  name: string;
  shortName: string;
  examples: string;
  weightsGsm: number[];
  defaultWeightGsm: number;
  iccKind: IccKind;
  defaultIntent: IntentKey;
  qualityProfile: QualityProfile;
  tacPct: number;
  pureGrayDefault: boolean;
  glossyMode: boolean;
  forceBypass: boolean;
  allowDuplex: boolean;
  risk: RiskLevel;
  trayTip: string;
  summary: string;
  machineNotes: string[];
  isCustom?: boolean;
}

export interface StarterPresetTemplate {
  id: string;
  label: string;
  category: "Carta & Foto" | "Carte Speciali" | "Documenti PDF";
  familyId: PaperFamilyId;
  weightGsm: number;
  paper: PaperKey;
  duplex: boolean;
  grayscale: boolean;
  pdfDuplex: PdfDuplexKey;
  description: string;
}

export interface ResolvedPaperSetup {
  weightClass: PpdWeightClass;
  family: PaperFamilySpec;
  cmykIcc: string | null;
  iccLabel: string;
  intent: IntentKey;
  tacLimitPct: number;
  preservePureGray: boolean;
  ppdUpdates: Record<string, string>;
  appliedNotes: string[];
  warnings: string[];
}

export const PPD_WEIGHT_CLASSES: PpdWeightClass[] = [
  {
    id: "thin",
    get label() { return t("paper_cat.wc_thin_label"); },
    rangeGsm: "52 – 59 g/m²",
    minGsm: 52,
    maxGsm: 59,
    get trayRule() { return t("paper_cat.wc_thin_tray"); },
    duplexAllowed: false,
    get fuserNote() { return t("paper_cat.wc_thin_fuser"); },
    keywordHints: ["thin"],
    labelHints: ["carta sottile", "thin paper", "thin"],
  },
  {
    id: "plain",
    get label() { return t("paper_cat.wc_plain_label"); },
    rangeGsm: "60 – 90 g/m²",
    minGsm: 60,
    maxGsm: 90,
    get trayRule() { return t("paper_cat.wc_plain_tray"); },
    duplexAllowed: true,
    get fuserNote() { return t("paper_cat.wc_plain_fuser"); },
    keywordHints: ["plain"],
    labelHints: ["carta comune", "plain paper", "plain"],
  },
  {
    id: "thick1",
    get label() { return t("paper_cat.wc_thick1_label"); },
    rangeGsm: "91 – 120 g/m²",
    minGsm: 91,
    maxGsm: 120,
    get trayRule() { return t("paper_cat.wc_thick1_tray"); },
    duplexAllowed: true,
    get fuserNote() { return t("paper_cat.wc_thick1_fuser"); },
    keywordHints: ["thick1"],
    labelHints: ["cartoncino1", "cartoncino 1", "thick 1", "thick1"],
  },
  {
    id: "thick1plus",
    get label() { return t("paper_cat.wc_thick1plus_label"); },
    rangeGsm: "121 – 157 g/m²",
    minGsm: 121,
    maxGsm: 157,
    get trayRule() { return t("paper_cat.wc_thick1plus_tray"); },
    duplexAllowed: true,
    get fuserNote() { return t("paper_cat.wc_thick1plus_fuser"); },
    keywordHints: ["thick1plus", "thick1+"],
    labelHints: ["cartoncino1+", "cartoncino 1+", "thick 1+", "thick1+"],
  },
  {
    id: "thick2",
    get label() { return t("paper_cat.wc_thick2_label"); },
    rangeGsm: "158 – 209 g/m²",
    minGsm: 158,
    maxGsm: 209,
    get trayRule() { return t("paper_cat.wc_thick2_tray"); },
    duplexAllowed: true,
    get fuserNote() { return t("paper_cat.wc_thick2_fuser"); },
    keywordHints: ["thick2"],
    labelHints: ["cartoncino2", "cartoncino 2", "thick 2", "thick2"],
  },
  {
    id: "thick3",
    get label() { return t("paper_cat.wc_thick3_label"); },
    rangeGsm: "210 – 256 g/m²",
    minGsm: 210,
    maxGsm: 256,
    get trayRule() { return t("paper_cat.wc_thick3_tray"); },
    duplexAllowed: true,
    get fuserNote() { return t("paper_cat.wc_thick3_fuser"); },
    keywordHints: ["thick3"],
    labelHints: ["cartoncino3", "cartoncino 3", "thick 3", "thick3"],
  },
  {
    id: "thick4",
    get label() { return t("paper_cat.wc_thick4_label"); },
    rangeGsm: "257 – 300 g/m²",
    minGsm: 257,
    maxGsm: 300,
    get trayRule() { return t("paper_cat.wc_thick4_tray"); },
    duplexAllowed: false,
    get fuserNote() { return t("paper_cat.wc_thick4_fuser"); },
    keywordHints: ["thick4"],
    labelHints: ["cartoncino4", "cartoncino 4", "thick 4", "thick4"],
  },
];

export const PAPER_FAMILIES: PaperFamilySpec[] = [
  {
    id: "plain",
    get name() { return t("paper_cat.fam_plain_name"); },
    get shortName() { return t("paper_cat.fam_plain_short"); },
    get examples() { return t("paper_cat.fam_plain_examples"); },
    weightsGsm: [80, 90, 100, 120],
    defaultWeightGsm: 80,
    iccKind: "uncoated",
    defaultIntent: "relative",
    qualityProfile: "document",
    tacPct: 275,
    pureGrayDefault: true,
    glossyMode: false,
    forceBypass: false,
    allowDuplex: true,
    risk: "ok",
    get trayTip() { return t("paper_cat.fam_plain_tray"); },
    get summary() { return t("paper_cat.fam_plain_summary"); },
    get machineNotes() { return [t("paper_cat.fam_plain_n1"), t("paper_cat.fam_plain_n2")]; },
  },
  {
    id: "coated_matte",
    get name() { return t("paper_cat.fam_coated_matte_name"); },
    get shortName() { return t("paper_cat.fam_coated_matte_short"); },
    get examples() { return t("paper_cat.fam_coated_matte_examples"); },
    weightsGsm: [100, 130, 150, 170, 200, 250, 300],
    defaultWeightGsm: 170,
    iccKind: "coated",
    defaultIntent: "perceptual",
    qualityProfile: "photo",
    tacPct: 300,
    pureGrayDefault: false,
    glossyMode: false,
    forceBypass: false,
    allowDuplex: true,
    risk: "ok",
    get trayTip() { return t("paper_cat.fam_coated_matte_tray"); },
    get summary() { return t("paper_cat.fam_coated_matte_summary"); },
    get machineNotes() {
      return [
        t("paper_cat.fam_coated_matte_n1"),
        t("paper_cat.fam_coated_matte_n2"),
        t("paper_cat.fam_coated_matte_n3"),
      ];
    },
  },
  {
    id: "coated_glossy",
    get name() { return t("paper_cat.fam_coated_glossy_name"); },
    get shortName() { return t("paper_cat.fam_coated_glossy_short"); },
    get examples() { return t("paper_cat.fam_coated_glossy_examples"); },
    weightsGsm: [120, 150, 170, 200, 250, 300],
    defaultWeightGsm: 200,
    iccKind: "coated",
    defaultIntent: "perceptual",
    qualityProfile: "photo",
    tacPct: 300,
    pureGrayDefault: false,
    glossyMode: true,
    forceBypass: true,
    allowDuplex: false,
    risk: "ok",
    get trayTip() { return t("paper_cat.fam_coated_glossy_tray"); },
    get summary() { return t("paper_cat.fam_coated_glossy_summary"); },
    get machineNotes() {
      return [
        t("paper_cat.fam_coated_glossy_n1"),
        t("paper_cat.fam_coated_glossy_n2"),
        t("paper_cat.fam_coated_glossy_n3"),
      ];
    },
  },
  {
    id: "cardstock",
    get name() { return t("paper_cat.fam_cardstock_name"); },
    get shortName() { return t("paper_cat.fam_cardstock_short"); },
    get examples() { return t("paper_cat.fam_cardstock_examples"); },
    weightsGsm: [200, 250, 280, 300],
    defaultWeightGsm: 250,
    iccKind: "uncoated",
    defaultIntent: "perceptual",
    qualityProfile: "graphic",
    tacPct: 285,
    pureGrayDefault: false,
    glossyMode: false,
    forceBypass: true,
    allowDuplex: false,
    risk: "ok",
    get trayTip() { return t("paper_cat.fam_cardstock_tray"); },
    get summary() { return t("paper_cat.fam_cardstock_summary"); },
    get machineNotes() { return [t("paper_cat.fam_cardstock_n1"), t("paper_cat.fam_cardstock_n2")]; },
  },
  {
    id: "textured",
    get name() { return t("paper_cat.fam_textured_name"); },
    get shortName() { return t("paper_cat.fam_textured_short"); },
    get examples() { return t("paper_cat.fam_textured_examples"); },
    weightsGsm: [200, 250, 280, 300],
    defaultWeightGsm: 250,
    iccKind: "uncoated",
    defaultIntent: "perceptual",
    qualityProfile: "graphic",
    tacPct: 270,
    pureGrayDefault: false,
    glossyMode: false,
    forceBypass: true,
    allowDuplex: false,
    risk: "caution",
    get trayTip() { return t("paper_cat.fam_textured_tray"); },
    get summary() { return t("paper_cat.fam_textured_summary"); },
    get machineNotes() {
      return [
        t("paper_cat.fam_textured_n1"),
        t("paper_cat.fam_textured_n2"),
        t("paper_cat.fam_textured_n3"),
      ];
    },
  },
  {
    id: "pearlescent",
    get name() { return t("paper_cat.fam_pearlescent_name"); },
    get shortName() { return t("paper_cat.fam_pearlescent_short"); },
    get examples() { return t("paper_cat.fam_pearlescent_examples"); },
    weightsGsm: [120, 240, 250, 285, 300],
    defaultWeightGsm: 250,
    iccKind: "coated",
    defaultIntent: "perceptual",
    qualityProfile: "photo",
    tacPct: 280,
    pureGrayDefault: false,
    glossyMode: false,
    forceBypass: true,
    allowDuplex: false,
    risk: "caution",
    get trayTip() { return t("paper_cat.fam_pearlescent_tray"); },
    get summary() { return t("paper_cat.fam_pearlescent_summary"); },
    get machineNotes() {
      return [
        t("paper_cat.fam_pearlescent_n1"),
        t("paper_cat.fam_pearlescent_n2"),
        t("paper_cat.fam_pearlescent_n3"),
      ];
    },
  },
  {
    id: "adhesive_matte",
    get name() { return t("paper_cat.fam_adhesive_matte_name"); },
    get shortName() { return t("paper_cat.fam_adhesive_matte_short"); },
    get examples() { return t("paper_cat.fam_adhesive_matte_examples"); },
    weightsGsm: [150, 170, 200],
    defaultWeightGsm: 170,
    iccKind: "uncoated",
    defaultIntent: "relative",
    qualityProfile: "graphic",
    tacPct: 270,
    pureGrayDefault: true,
    glossyMode: false,
    forceBypass: true,
    allowDuplex: false,
    risk: "caution",
    get trayTip() { return t("paper_cat.fam_adhesive_matte_tray"); },
    get summary() { return t("paper_cat.fam_adhesive_matte_summary"); },
    get machineNotes() {
      return [
        t("paper_cat.fam_adhesive_matte_n1"),
        t("paper_cat.fam_adhesive_matte_n2"),
        t("paper_cat.fam_adhesive_matte_n3"),
      ];
    },
  },
  {
    id: "adhesive_glossy",
    get name() { return t("paper_cat.fam_adhesive_glossy_name"); },
    get shortName() { return t("paper_cat.fam_adhesive_glossy_short"); },
    get examples() { return t("paper_cat.fam_adhesive_glossy_examples"); },
    weightsGsm: [170, 200, 250],
    defaultWeightGsm: 200,
    iccKind: "coated",
    defaultIntent: "perceptual",
    qualityProfile: "graphic",
    tacPct: 280,
    pureGrayDefault: false,
    glossyMode: false,
    forceBypass: true,
    allowDuplex: false,
    risk: "caution",
    get trayTip() { return t("paper_cat.fam_adhesive_glossy_tray"); },
    get summary() { return t("paper_cat.fam_adhesive_glossy_summary"); },
    get machineNotes() {
      return [
        t("paper_cat.fam_adhesive_glossy_n1"),
        t("paper_cat.fam_adhesive_glossy_n2"),
        t("paper_cat.fam_adhesive_glossy_n3"),
      ];
    },
  },
];

export const STARTER_PRESET_TEMPLATES: StarterPresetTemplate[] = [
  {
    id: "tpl-usomano-80-fr-bn",
    get label() { return t("paper_cat.tpl_usomano_80_label"); },
    category: "Carta & Foto",
    familyId: "plain",
    weightGsm: 80,
    paper: "a4",
    duplex: true,
    grayscale: true,
    pdfDuplex: "long_edge",
    get description() { return t("paper_cat.tpl_usomano_80_desc"); },
  },
  {
    id: "tpl-usomano-100-colore",
    get label() { return t("paper_cat.tpl_usomano_100_label"); },
    category: "Carta & Foto",
    familyId: "plain",
    weightGsm: 100,
    paper: "a4",
    duplex: false,
    grayscale: false,
    pdfDuplex: "off",
    get description() { return t("paper_cat.tpl_usomano_100_desc"); },
  },
  {
    id: "tpl-patinata-opaca-150-fr",
    get label() { return t("paper_cat.tpl_patinata_150_label"); },
    category: "Carta & Foto",
    familyId: "coated_matte",
    weightGsm: 150,
    paper: "a4",
    duplex: true,
    grayscale: false,
    pdfDuplex: "long_edge",
    get description() { return t("paper_cat.tpl_patinata_150_desc"); },
  },
  {
    id: "tpl-patinata-opaca-250",
    get label() { return t("paper_cat.tpl_patinata_250_label"); },
    category: "Carta & Foto",
    familyId: "coated_matte",
    weightGsm: 250,
    paper: "a4",
    duplex: false,
    grayscale: false,
    pdfDuplex: "off",
    get description() { return t("paper_cat.tpl_patinata_250_desc"); },
  },
  {
    id: "tpl-patinata-lucida-200",
    get label() { return t("paper_cat.tpl_lucida_200_label"); },
    category: "Carta & Foto",
    familyId: "coated_glossy",
    weightGsm: 200,
    paper: "a4",
    duplex: false,
    grayscale: false,
    pdfDuplex: "off",
    get description() { return t("paper_cat.tpl_lucida_200_desc"); },
  },
  {
    id: "tpl-patinata-lucida-300",
    get label() { return t("paper_cat.tpl_lucida_300_label"); },
    category: "Carta & Foto",
    familyId: "coated_glossy",
    weightGsm: 300,
    paper: "sra3",
    duplex: false,
    grayscale: false,
    pdfDuplex: "off",
    get description() { return t("paper_cat.tpl_lucida_300_desc"); },
  },
  {
    id: "tpl-cartoncino-300-bypass",
    get label() { return t("paper_cat.tpl_cartoncino_300_label"); },
    category: "Carte Speciali",
    familyId: "cardstock",
    weightGsm: 300,
    paper: "a4",
    duplex: false,
    grayscale: false,
    pdfDuplex: "off",
    get description() { return t("paper_cat.tpl_cartoncino_300_desc"); },
  },
  {
    id: "tpl-martellata-250",
    get label() { return t("paper_cat.tpl_martellata_250_label"); },
    category: "Carte Speciali",
    familyId: "textured",
    weightGsm: 280,
    paper: "a4",
    duplex: false,
    grayscale: false,
    pdfDuplex: "off",
    get description() { return t("paper_cat.tpl_martellata_250_desc"); },
  },
  {
    id: "tpl-perlata-250",
    get label() { return t("paper_cat.tpl_perlata_250_label"); },
    category: "Carte Speciali",
    familyId: "pearlescent",
    weightGsm: 250,
    paper: "a4",
    duplex: false,
    grayscale: false,
    pdfDuplex: "off",
    get description() { return t("paper_cat.tpl_perlata_250_desc"); },
  },
  {
    id: "tpl-adesiva-opaca",
    get label() { return t("paper_cat.tpl_adesiva_opaca_label"); },
    category: "Carte Speciali",
    familyId: "adhesive_matte",
    weightGsm: 170,
    paper: "a4",
    duplex: false,
    grayscale: false,
    pdfDuplex: "off",
    get description() { return t("paper_cat.tpl_adesiva_opaca_desc"); },
  },
  {
    id: "tpl-adesiva-lucida",
    get label() { return t("paper_cat.tpl_adesiva_lucida_label"); },
    category: "Carte Speciali",
    familyId: "adhesive_glossy",
    weightGsm: 200,
    paper: "a4",
    duplex: false,
    grayscale: false,
    pdfDuplex: "off",
    get description() { return t("paper_cat.tpl_adesiva_lucida_desc"); },
  },
  {
    id: "tpl-pdf-dispense-fr",
    get label() { return t("paper_cat.tpl_pdf_dispense_label"); },
    category: "Documenti PDF",
    familyId: "plain",
    weightGsm: 80,
    paper: "a4",
    duplex: true,
    grayscale: true,
    pdfDuplex: "long_edge",
    get description() { return t("paper_cat.tpl_pdf_dispense_desc"); },
  },
];

export function getPaperFamily(
  id: PaperFamilyId,
  allFamilies: PaperFamilySpec[] = PAPER_FAMILIES
): PaperFamilySpec {
  return allFamilies.find((f) => f.id === id) ?? allFamilies[0] ?? PAPER_FAMILIES[0];
}

export function getWeightClassForGsm(gsm: number): PpdWeightClass {
  const clamped = Math.max(52, Math.min(300, Math.round(gsm)));
  return (
    PPD_WEIGHT_CLASSES.find((c) => clamped >= c.minGsm && clamped <= c.maxGsm) ??
    PPD_WEIGHT_CLASSES[1]
  );
}

export function isCustomMediaSlot(keyword: string, label: string): boolean {
  const k = keyword.toLowerCase();
  const l = label.toLowerCase();
  if (l.includes("lato2") || k.includes("2nd") || k.includes("back")) return false;
  return (
    l.includes("personaliz") ||
    l.includes("utente") ||
    k.includes("user") ||
    k.includes("custom")
  );
}

export function formatMediaChoiceLabel(
  keyword: string,
  originalLabel: string,
  aliases: Record<string, string>
): string {
  const customAlias = aliases[keyword]?.trim();
  if (customAlias) {
    return `${customAlias} [${originalLabel}]`;
  }
  const norm = normalizeText(originalLabel);
  if (norm.includes("lato2") || norm.includes("2nd")) return originalLabel;
  for (const cls of PPD_WEIGHT_CLASSES) {
    if (cls.labelHints.some((h) => norm === normalizeText(h))) {
      return `${originalLabel} (${cls.rangeGsm})`;
    }
  }
  return originalLabel;
}

export function buildPaperSetup(args: {
  familyId: PaperFamilyId;
  weightGsm: number;
  duplex: boolean;
  grayscale: boolean;
  customSlotKeyword?: string;
  ppdSummary: PpdSummaryDto | null;
  iccProfiles: IccProfileInfo[];
  mediaAliases?: Record<string, string>;
  families?: PaperFamilySpec[];
}): ResolvedPaperSetup {
  const family = getPaperFamily(args.familyId, args.families ?? PAPER_FAMILIES);
  const weightClass = getWeightClassForGsm(args.weightGsm);
  const effectiveDuplex = args.duplex && family.allowDuplex && weightClass.duplexAllowed;
  const mustBypass = family.forceBypass || args.weightGsm >= 257;

  const cmykIcc = pickBestIcc(args.iccProfiles, family.iccKind);
  const iccInfo = args.iccProfiles.find((p) => p.path === cmykIcc);
  const iccLabel =
    iccInfo?.description ?? (family.iccKind === "coated" ? "Coated FOGRA39" : "Uncoated FOGRA29");

  const ppdUpdates: Record<string, string> = {};
  const appliedNotes: string[] = [];
  const warnings: string[] = [];

  if (args.duplex && !effectiveDuplex) {
    warnings.push(
      t("paper_cat.warn_duplex_disabled", { name: family.shortName, gsm: args.weightGsm })
    );
  }
  if (mustBypass) {
    warnings.push(t("paper_cat.warn_bypass_required"));
  }

  const opts = args.ppdSummary?.options ?? [];

  const mediaOpt = findOption(opts, ["mediatype"], ["tipo di carta", "media type"]);
  if (mediaOpt) {
    if (args.customSlotKeyword) {
      const slot = mediaOpt.choices.find((c) => c.keyword === args.customSlotKeyword);
      if (slot) {
        ppdUpdates[mediaOpt.keyword] = slot.keyword;
        const alias = args.mediaAliases?.[slot.keyword]?.trim();
        appliedNotes.push(
          t("paper_cat.note_ppd_media", {
            label: alias ? `${alias} (${slot.label})` : slot.label,
          })
        );
      }
    } else {
      const choice = findWeightChoice(mediaOpt, weightClass);
      if (choice) {
        ppdUpdates[mediaOpt.keyword] = choice.keyword;
        appliedNotes.push(
          t("paper_cat.note_ppd_media", { label: `${choice.label} (${weightClass.rangeGsm})` })
        );
      }
    }
  }

  const trayOpt = findOption(opts, ["inputslot"], ["vassoio carta", "paper tray"]);
  if (trayOpt) {
    const trayChoice = mustBypass
      ? findChoiceByHints(trayOpt, ["manual", "bypass"], ["bypass", "manuale", "manual"])
      : findChoiceByHints(trayOpt, ["auto"], ["auto"]);
    if (trayChoice) {
      ppdUpdates[trayOpt.keyword] = trayChoice.keyword;
      appliedNotes.push(t("paper_cat.note_tray", { label: trayChoice.label }));
    }
  }

  const glossyOpt = findOption(opts, ["glossy", "kmglossy"], ["carta lucida", "glossy"]);
  if (glossyOpt) {
    const glossyChoice = family.glossyMode
      ? findChoiceByHints(glossyOpt, ["true", "on"], ["attivo", "sì", "si", "on", "true"])
      : findChoiceByHints(glossyOpt, ["false", "off"], ["disattivo", "no", "off", "false"]);
    if (glossyChoice) {
      ppdUpdates[glossyOpt.keyword] = glossyChoice.keyword;
      if (family.glossyMode) appliedNotes.push(t("paper_cat.note_glossy_on"));
    }
  }

  const duplexOpt = findOption(opts, ["kmduplex", "duplex"], ["tipo di stampa", "fronte", "duplex"]);
  if (duplexOpt) {
    const dupChoice = effectiveDuplex
      ? findChoiceByHints(duplexOpt, ["2sided", "duplexnotumble", "double"], ["2 lati", "fronte/retro", "2sided"])
      : findChoiceByHints(duplexOpt, ["1sided", "none", "off", "single"], ["1 lato", "solo fronte", "1sided"]);
    if (dupChoice) {
      ppdUpdates[duplexOpt.keyword] = dupChoice.keyword;
      appliedNotes.push(
        t("paper_cat.note_sides", {
          mode: effectiveDuplex
            ? t("paper_cat.note_sides_duplex")
            : t("paper_cat.note_sides_simplex"),
        })
      );
    }
  }

  const colorOpt = findOption(opts, ["selectcolor", "colormodel"], ["seleziona colore", "select color"]);
  if (colorOpt) {
    const colChoice = args.grayscale
      ? findChoiceByHints(colorOpt, ["gray", "mono", "black"], ["grigi", "bianco e nero", "scala", "gray"])
      : findChoiceByHints(colorOpt, ["color", "auto"], ["colore", "color", "auto"]);
    if (colChoice) {
      ppdUpdates[colorOpt.keyword] = colChoice.keyword;
      if (args.grayscale) appliedNotes.push(t("paper_cat.note_color_bw"));
    }
  }

  const colorSetOpt = findOption(opts, ["colorsetting"], ["impostazioni colore", "color settings"]);
  if (colorSetOpt) {
    const chosen =
      family.qualityProfile === "photo"
        ? findChoiceByHints(colorSetOpt, ["photo"], ["foto", "photo"])
        : family.qualityProfile === "graphic"
          ? findChoiceByHints(colorSetOpt, ["dtp", "graphic", "document"], ["dtp", "grafico", "documento", "document"])
          : findChoiceByHints(colorSetOpt, ["document"], ["documento", "document"]);
    if (chosen) {
      ppdUpdates[colorSetOpt.keyword] = chosen.keyword;
      appliedNotes.push(t("paper_cat.note_machine_profile", { label: chosen.label }));
    }
  }

  for (const opt of findAllOptions(opts, ["colormatch"], ["corrispondenza colore", "color matching"])) {
    const chosen = findChoiceByHints(opt, ["auto"], ["auto"]);
    if (chosen) ppdUpdates[opt.keyword] = chosen.keyword;
  }

  for (const opt of findAllOptions(opts, ["screen"], ["retino", "screen"])) {
    const chosen =
      family.qualityProfile === "photo"
        ? findChoiceByHints(opt, ["grad", "photo", "auto"], ["gradaz", "foto", "auto"])
        : findChoiceByHints(opt, ["highres", "resolution", "auto"], ["alta ris", "risoluz", "auto"]);
    if (chosen) ppdUpdates[opt.keyword] = chosen.keyword;
  }

  for (const opt of findAllOptions(opts, ["pureblack"], ["nero puro", "pure black"])) {
    const forcePure = args.grayscale || family.pureGrayDefault;
    const chosen = forcePure
      ? findChoiceByHints(opt, ["on", "true", "pure"], ["attivo", "sì", "on", "puro"])
      : findChoiceByHints(opt, ["auto"], ["auto"]);
    if (chosen) ppdUpdates[opt.keyword] = chosen.keyword;
  }

  for (const opt of findAllOptions(opts, ["smoothing"], ["smoothing"])) {
    const chosen = findChoiceByHints(opt, ["auto", "on", "true"], ["auto", "attivo", "on"]);
    if (chosen) ppdUpdates[opt.keyword] = chosen.keyword;
  }

  const trapOpt = findOption(opts, ["trapping"], ["trapping"]);
  if (trapOpt) {
    const chosen =
      family.qualityProfile === "graphic"
        ? findChoiceByHints(trapOpt, ["true", "on"], ["attivo", "sì", "on", "true"])
        : findChoiceByHints(trapOpt, ["false", "off"], ["disattivo", "no", "off", "false"]);
    if (chosen) ppdUpdates[trapOpt.keyword] = chosen.keyword;
  }

  const overprintOpt = findOption(opts, ["overprint"], ["sovrastampa nero", "black overprint"]);
  if (overprintOpt) {
    const chosen =
      family.qualityProfile === "photo"
        ? findChoiceByHints(overprintOpt, ["off", "false"], ["off", "disattivo"])
        : findChoiceByHints(overprintOpt, ["text", "on", "true"], ["testo", "text", "attivo"]);
    if (chosen) ppdUpdates[overprintOpt.keyword] = chosen.keyword;
  }

  const tonerSaveOpt = findOption(opts, ["tonersave"], ["risparmio toner", "toner save"]);
  if (tonerSaveOpt) {
    const chosen = findChoiceByHints(tonerSaveOpt, ["false", "off"], ["disattivo", "no", "off", "false"]);
    if (chosen) ppdUpdates[tonerSaveOpt.keyword] = chosen.keyword;
  }

  appliedNotes.push(`ICC: ${iccLabel} · TAC ${family.tacPct}%`);

  return {
    weightClass,
    family,
    cmykIcc,
    iccLabel,
    intent: family.defaultIntent,
    tacLimitPct: family.tacPct,
    preservePureGray: args.grayscale || family.pureGrayDefault,
    ppdUpdates,
    appliedNotes,
    warnings,
  };
}

function normalizeText(s: string): string {
  return s.toLowerCase().replace(/\s+/g, " ").trim();
}

function pickBestIcc(profiles: IccProfileInfo[], kind: IccKind): string | null {
  const cmyk = profiles.filter((p) => p.color_space === "Cmyk" && p.moxcms_supported && p.path);
  const needles =
    kind === "coated"
      ? ["fogra39", "coated", "isocoated", "pso_coated"]
      : ["fogra29", "uncoated", "psouncoated"];

  for (const needle of needles) {
    const found = cmyk.find(
      (p) =>
        (p.description ?? "").toLowerCase().includes(needle) ||
        (p.path ?? "").toLowerCase().includes(needle)
    );
    if (found?.path) return found.path;
  }
  return cmyk[0]?.path ?? null;
}

function findOption(
  options: PpdOptionDto[],
  keywordHints: string[],
  labelHints: string[]
): PpdOptionDto | undefined {
  return options.find((o) => {
    const k = o.keyword.toLowerCase();
    const l = normalizeText(o.label);
    return (
      keywordHints.some((h) => k === h || k.includes(h)) ||
      labelHints.some((h) => l.includes(h))
    );
  });
}

function findAllOptions(
  options: PpdOptionDto[],
  keywordHints: string[],
  labelHints: string[]
): PpdOptionDto[] {
  return options.filter((o) => {
    const k = o.keyword.toLowerCase();
    const l = normalizeText(o.label);
    return (
      keywordHints.some((h) => k.includes(h)) ||
      labelHints.some((h) => l.includes(h))
    );
  });
}

function findWeightChoice(opt: PpdOptionDto, cls: PpdWeightClass) {
  const filtered = opt.choices.filter((c) => {
    const k = c.keyword.toLowerCase();
    const l = normalizeText(c.label);
    return !l.includes("lato2") && !k.includes("2nd") && !k.includes("back");
  });

  for (const h of cls.keywordHints) {
    const exact = filtered.find((c) => c.keyword.toLowerCase() === h);
    if (exact) return exact;
  }
  for (const h of cls.labelHints) {
    const exact = filtered.find((c) => normalizeText(c.label) === normalizeText(h));
    if (exact) return exact;
  }
  for (const h of cls.keywordHints) {
    const partial = filtered.find((c) => {
      const k = c.keyword.toLowerCase();
      if (h === "thick1" && (k.includes("plus") || k.includes("+"))) return false;
      return k.includes(h);
    });
    if (partial) return partial;
  }
  return undefined;
}

function findChoiceByHints(
  opt: PpdOptionDto,
  keywordHints: string[],
  labelHints: string[]
) {
  for (const h of keywordHints) {
    const found = opt.choices.find((c) => c.keyword.toLowerCase().includes(h));
    if (found) return found;
  }
  for (const h of labelHints) {
    const found = opt.choices.find((c) => normalizeText(c.label).includes(h));
    if (found) return found;
  }
  return undefined;
}