<script lang="ts">
  import { onMount } from "svelte";
  import { reportError } from "../lib/errorCenter.svelte";
  import { t } from "../lib/i18n.svelte";
  import { getDefaultPaperForStandard, PAPER_SIZE_SPECS } from "../lib/paperStandards.svelte";
  import { isBasic } from "../lib/experienceProfile.svelte";
  import { notifyLocal } from "../lib/notifications.svelte";
  import { getDefaultTacWarnPct } from "../lib/prepressPrefs.svelte";
  import type { PrinterProfile, PrintSubView } from "../lib/types";
  import {
    DEFAULT_ACCESSORIES,
    type AccessoryKey,
    type ExecutePrintResponse,
    type IccProfileInfo,
    type InstalledAccessories,
    type PdfModeKey,
    type PpdConflictDto,
    type PpdSummaryDto,
    type PreviewViewMode,
    type PrintExecMode,
    type PrintFileInfo,
    type PrintFormState,
    type PrintPresetDto,
    type SoftProofResponse,
  } from "../lib/printTypes";
  import {
    PAPER_FAMILIES,
    STARTER_PRESET_TEMPLATES,
    buildPaperSetup,
    getPaperFamily,
    type PaperFamilyId,
    type PaperFamilySpec,
    type StarterPresetTemplate,
  } from "../lib/paperCatalog";
  import {
    deleteCustomPaper,
    deletePrintPreset,
    executePrintJob,
    getCustomPapers,
    getDuplexCalibration,
    getInstalledAccessories,
    getMediaAliases,
    getPpdOptions,
    inspectPrintFile,
    listIccProfiles,
    listPrintPresets,
    pickExportJobPath,
    pickPrintFile,
    printDuplexCalibrationSheet,
    renderSoftproof,
    saveCustomPaper,
    saveDuplexCalibration,
    saveInstalledAccessories,
    saveMediaAliases,
    savePrintPreset,
    validatePpdOptions,
  } from "../lib/printApi";
  import { getSpoolerConfig } from "../lib/spoolerApi";
  import type { PaperAssistantSelection } from "./PaperAssistant.svelte";
  import PaperGuideModal from "./PaperGuideModal.svelte";
  import PrintControls from "./PrintControls.svelte";
  import SoftProofStudio from "./SoftProofStudio.svelte";

  let {
    printer,
    incomingFile = null,
    activeSubView = $bindable<PrintSubView>("simple"),
  }: {
    printer: PrinterProfile | null;
    incomingFile?: {
      path: string;
      seq: number;
      spoolJobId?: string | null;
      spoolJobName?: string | null;
    } | null;
    activeSubView?: PrintSubView;
  } = $props();

  let lastIncomingSeq = 0;
  let spoolerEnabled = $state(false);
  let activeSpoolJobId = $state<string | null>(null);
  let activeSpoolJobName = $state<string | null>(null);
  const basicMode = $derived(isBasic());

  function makeDefaultForm(defaultIcc: string | null): PrintFormState {
    return {
      paper: getDefaultPaperForStandard(),
      custom_width_mm: 210,
      custom_height_mm: 297,
      fit: "fit",
      orientation: "auto",
      margin_mm: 5,
      copies: 1,
      max_dpi: 300,
      source_space: "srgb",
      cmyk_icc: defaultIcc,
      intent: "perceptual",
      preserve_pure_black: true,
      preserve_pure_gray: false,
      tac_limit_enabled: true,
      tac_limit_pct: 300,
      tac_warn_pct: getDefaultTacWarnPct(),
      ppd_options: {},
      force_constraints: false,
      pdf_duplex: "off",
      pdf_grayscale: false,
      pdf_mode: "direct",
      pdf_page_range: "",
      grid_cols: 1,
      grid_rows: 1,
      grid_gap_mm: 0,
      bleed_mm: 0,
      item_width_mm: null,
      item_height_mm: null,
      crop_marks: false,
      prepress_brightness: 0,
      prepress_contrast: 0,
      prepress_gamma: 1.0,
      prepress_saturation: 0,
      auto_bleed: false,
      reg_target: "off",
      back_offset_x_mm: 0,
      back_offset_y_mm: 0,
      back_mirror_x: false,
      back_rotate_180: false,
      back_skip_marks: false,
      impose_mode: "step_repeat",
      booklet_binding: "left",
      booklet_creep_mm: 0,
      booklet_gutter_mm: 0,
      booklet_fold_marks: true,
      booklet_crop_marks: false,
      vdp: {
        enabled: false,
        prefix: "N° ",
        suffix: "",
        start_number: 1,
        end_number: 100,
        pad_digits: 4,
        order: "cut_and_stack",
        font: "helvetica_bold",
        font_size_pt: 12,
        color: "pure_black_k",
        rotation_deg: 0,
        pos1_x_mm: 14,
        pos1_y_mm: 10,
        pos2_enabled: false,
        pos2_x_mm: 48,
        pos2_y_mm: 10,
        pos2_rotation_deg: 0,
        perf_line_enabled: false,
        perf_line_horizontal: false,
        perf_line_x_mm: 30,
        perf_line_color: "pure_black_k",
        perf_line_width_pt: 0.45,
        perf_line_opacity_pct: 100,
      },
    };
  }

  let iccProfiles = $state<IccProfileInfo[]>([]);
  let ppdSummary = $state<PpdSummaryDto | null>(null);
  let conflicts = $state<PpdConflictDto[]>([]);

  let presets = $state<PrintPresetDto[]>([]);
  let selectedPresetId = $state("");
  let presetBusy = $state(false);
  let presetError = $state<string | null>(null);

  let mediaAliases = $state<Record<string, string>>({});
  let customPapers = $state<PaperFamilySpec[]>([]);
  let accessories = $state<InstalledAccessories>({ ...DEFAULT_ACCESSORIES });
  let accessoriesBusy = $state(false);
  let regCalBusy = $state(false);

  let guideOpen = $state(false);
  let guideTab = $state<"guide" | "presets" | "aliases">("guide");

  let assistantEnabled = $state(true);
  let assistantSel = $state<PaperAssistantSelection>({
    familyId: "coated_matte",
    weightGsm: 170,
    duplex: false,
    grayscale: false,
    customSlotKeyword: "",
  });

  let bootReady = $state(false);
  let initialAssistantSynced = false;

  let fileInfo = $state<PrintFileInfo | null>(null);
  let form = $state<PrintFormState>(makeDefaultForm(null));
  let viewMode = $state<PreviewViewMode>("softproof");
  let pdfPage = $state(1);

  let proof = $state<SoftProofResponse | null>(null);
  let proofLoading = $state(false);
  let proofError = $state<string | null>(null);

  let execBusy = $state(false);
  let execResult = $state<ExecutePrintResponse | null>(null);
  let execError = $state<string | null>(null);
  let moreMenuOpen = $state(false);
  let moreAlignLeft = $state(false);
  let moreBtnEl = $state<HTMLButtonElement | null>(null);

  function toggleMoreMenu() {
    if (!moreMenuOpen && moreBtnEl && typeof window !== "undefined") {
      const r = moreBtnEl.getBoundingClientRect();
      moreAlignLeft = r.left < window.innerWidth * 0.5;
    }
    moreMenuOpen = !moreMenuOpen;
  }

  let proofReqCounter = 0;

  const allFamilies = $derived<PaperFamilySpec[]>([...PAPER_FAMILIES, ...customPapers]);

  const effectiveGrayscale = $derived.by(() => {
    if (form.pdf_grayscale) return true;
    for (const [k, v] of Object.entries(form.ppd_options)) {
      const kl = k.toLowerCase();
      const vl = v.toLowerCase();
      if (
        (kl.includes("selectcolor") || kl.includes("colormodel")) &&
        (vl.includes("gray") || vl.includes("mono") || vl.includes("black"))
      ) {
        return true;
      }
    }
    return false;
  });

  const effectiveTonerSave = $derived.by(() => {
    for (const [k, v] of Object.entries(form.ppd_options)) {
      if (k.toLowerCase().includes("tonersave")) {
        const vl = v.toLowerCase();
        if (vl === "true" || vl === "on" || vl === "1") return true;
      }
    }
    return false;
  });

  function resolvePpdChoiceLabel(optionKeyMatch: string): string | null {
    for (const [k, val] of Object.entries(form.ppd_options)) {
      if (!val || val === "None" || val === "False") continue;
      if (k.toLowerCase().includes(optionKeyMatch.toLowerCase())) {
        if (mediaAliases[val]) return mediaAliases[val];
        const opt = ppdSummary?.options.find((o) => o.keyword === k);
        const ch = opt?.choices.find((c) => c.keyword === val);
        return ch?.label ?? val;
      }
    }
    return null;
  }

  interface TicketPill {
    text: string;
    tone?: "neutral" | "accent" | "warn" | "err";
  }

  const jobTicket = $derived.by((): TicketPill[] => {
    const pills: TicketPill[] = [];
    const isPdfDirect = fileInfo?.kind === "pdf" && form.pdf_mode === "direct";

    // 1. Formato + Vassoio + Tipo carta
    const paperSpec = PAPER_SIZE_SPECS.find((p) => p.key === form.paper);
    const paperLabel =
      form.paper === "custom"
        ? `${form.custom_width_mm}×${form.custom_height_mm} mm`
        : (paperSpec?.label ?? form.paper.toUpperCase());
    const tray = resolvePpdChoiceLabel("inputslot");
    const media = resolvePpdChoiceLabel("mediatype");
    const supportParts = [paperLabel];
    if (tray && tray.toLowerCase() !== "auto") supportParts.push(tray);
    if (!basicMode && media) supportParts.push(media);
    pills.push({ text: supportParts.join(" · "), tone: "neutral" });

    if (basicMode) {
      if (effectiveGrayscale) {
        pills.push({ text: t("print.ticket_mono"), tone: "warn" });
      }
      const ppdDup = resolvePpdChoiceLabel("duplex");
      const isDuplex =
        (isPdfDirect && form.pdf_duplex !== "off") ||
        (!!ppdDup &&
          !ppdDup.toLowerCase().includes("1 lato") &&
          !ppdDup.toLowerCase().includes("single") &&
          !ppdDup.toLowerCase().includes("off"));
      const copies = Math.max(1, Number(form.copies) || 1);
      const copiesText =
        copies === 1
          ? t("print.ticket_copy_one", { count: copies })
          : t("print.ticket_copy_many", { count: copies });
      pills.push({
        text: `${isDuplex ? t("print.ticket_duplex") : t("print.ticket_simplex")} · ${copiesText}`,
        tone: "neutral",
      });
      return pills;
    }

    // 2. Motore & Colore
    if (isPdfDirect) {
      const pagesPart = fileInfo?.pdf_pages
        ? ` (${t("print.ticket_pages_short", { count: fileInfo.pdf_pages })})`
        : "";
      pills.push({ text: `${t("print.ticket_pdf_direct")}${pagesPart}`, tone: "neutral" });
    } else {
      const iccName = form.cmyk_icc
        ? (iccProfiles.find((p) => p.path === form.cmyk_icc)?.description ??
            form.cmyk_icc.split(/[\\/]/).pop() ??
            "ICC")
        : "GCR";
      const shortIcc = iccName.replace(/\s*\(.*?\)\s*/g, "").slice(0, 22);
      const tacPart = form.tac_limit_enabled ? ` · TAC ${form.tac_limit_pct}%` : "";
      const prefix = fileInfo?.kind === "pdf" ? "RIP ICC" : "CMYK";
      pills.push({ text: `${prefix} · ${shortIcc}${tacPart}`, tone: "neutral" });
    }

    // 3. Imposizione & Taglio (Booklet, N-up o Step & Repeat)
    if (!isPdfDirect) {
      if (fileInfo?.kind === "pdf" && form.impose_mode === "booklet") {
        const parts = [t("print.ticket_booklet")];
        if (Number(form.booklet_creep_mm) > 0) {
          parts.push(`Creep ${Number(form.booklet_creep_mm).toFixed(1)}mm`);
        }
        if (form.booklet_fold_marks) parts.push(t("print.ticket_fold"));
        if (form.booklet_crop_marks) parts.push(t("print.ticket_marks"));
        pills.push({ text: parts.join(" · "), tone: "accent" });
      } else {
        const totalUp =
          Math.max(1, Number(form.grid_cols) || 1) * Math.max(1, Number(form.grid_rows) || 1);
        const bleed = Number(form.bleed_mm) || 0;
        const isNup = fileInfo?.kind === "pdf" && form.impose_mode === "nup";
        if (isNup || totalUp > 1 || form.crop_marks || bleed > 0) {
          const parts: string[] = [];
          if (isNup) {
            parts.push(`N-up ${form.grid_cols}×${form.grid_rows} (${t("print.ticket_pages_per_sheet", { count: totalUp })})`);
          } else if (totalUp > 1) {
            parts.push(`${form.grid_cols}×${form.grid_rows} (${t("print.ticket_per_sheet", { count: totalUp })})`);
          }
          if (proof?.geometry?.trim_w_mm) {
            parts.push(
              `${proof.geometry.trim_w_mm.toFixed(0)}×${proof.geometry.trim_h_mm.toFixed(0)} mm`
            );
          }
          if (bleed > 0) {
            parts.push(`+${bleed}mm${form.auto_bleed ? " Auto-Bleed" : " bleed"}`);
          }
          if (form.crop_marks) parts.push(t("print.ticket_marks"));
          pills.push({ text: parts.join(" · "), tone: "accent" });
        }
        if (!isNup && form.vdp.enabled) {
          const count = Math.max(
            1,
            (Math.round(Number(form.vdp.end_number)) || 1) -
              (Math.round(Number(form.vdp.start_number)) || 1) +
              1
          );
          const sheets = Math.ceil(count / Math.max(1, totalUp));
          const ord = form.vdp.order === "cut_and_stack" ? "Cut & Stack" : "Seq.";
          pills.push({
            text: t("print.ticket_vdp", { count, sheets, order: ord }),
            tone: "accent",
          });
        }
      }
    }

    if (!isPdfDirect && form.reg_target !== "off") {
      const modeLbl =
        form.reg_target === "all" ? t("print.ticket_reg_all") : t("print.ticket_reg_even");
      const ox = Number(form.back_offset_x_mm) || 0;
      const oy = Number(form.back_offset_y_mm) || 0;
      const offPart =
        ox !== 0 || oy !== 0
          ? ` X${ox >= 0 ? "+" : ""}${ox.toFixed(1)} Y${oy >= 0 ? "+" : ""}${oy.toFixed(1)}`
          : "";
      pills.push({
        text: `${t("print.ticket_reg_prefix", { mode: modeLbl })}${offPart}`,
        tone: "accent",
      });
    }

    // 4. Spie critiche
    if (proof && !proof.geometry.fits_on_sheet) {
      pills.push({ text: t("print.ticket_overflow"), tone: "err" });
    }
    if (effectiveGrayscale) {
      pills.push({ text: t("print.ticket_mono"), tone: "warn" });
    }
    if (effectiveTonerSave) {
      pills.push({ text: t("print.ticket_toner_save"), tone: "warn" });
    }
    if (
      !isPdfDirect &&
      (form.prepress_brightness !== 0 ||
        form.prepress_contrast !== 0 ||
        Math.abs(Number(form.prepress_gamma) - 1.0) >= 0.005 ||
        form.prepress_saturation !== 0)
    ) {
      pills.push({
        text: t("print.ticket_retouch", { gamma: Number(form.prepress_gamma).toFixed(2) }),
        tone: "warn",
      });
    }

    // 5. Fronte/Retro e Copie
    const ppdDup = resolvePpdChoiceLabel("duplex");
    const isDuplex =
      (isPdfDirect && form.pdf_duplex !== "off") ||
      (!!ppdDup &&
        !ppdDup.toLowerCase().includes("1 lato") &&
        !ppdDup.toLowerCase().includes("single") &&
        !ppdDup.toLowerCase().includes("off"));
    const copies = Math.max(1, Number(form.copies) || 1);
    const copiesText =
      copies === 1
        ? t("print.ticket_copy_one", { count: copies })
        : t("print.ticket_copy_many", { count: copies });
    pills.push({
      text: `${isDuplex ? t("print.ticket_duplex") : t("print.ticket_simplex")} · ${copiesText}`,
      tone: "neutral",
    });

    return pills;
  });

  let prevGrayscale = false;
  $effect(() => {
    if (effectiveGrayscale && !prevGrayscale && viewMode === "original") {
      viewMode = "softproof";
    }
    prevGrayscale = effectiveGrayscale;
  });

  $effect(() => {
    if (basicMode && (viewMode === "tac_alert" || viewMode.startsWith("plate_"))) {
      viewMode = fileInfo?.kind === "pdf" && form.pdf_mode === "direct" ? "original" : "softproof";
    }
  });

  const expectedAssistantSetup = $derived(
    buildPaperSetup({
      familyId: assistantSel.familyId,
      weightGsm: assistantSel.weightGsm,
      duplex: assistantSel.duplex,
      grayscale: assistantSel.grayscale,
      customSlotKeyword: assistantSel.customSlotKeyword || undefined,
      ppdSummary,
      iccProfiles,
      mediaAliases,
      families: allFamilies,
    })
  );

  // Rileva automaticamente se l'utente ha ritoccato a mano un parametro rispetto all'Assistente Carta
  const assistantModified = $derived.by(() => {
    if (!assistantEnabled) return false;
    const exp = expectedAssistantSetup;
    if ((form.cmyk_icc ?? null) !== (exp.cmykIcc ?? null)) return true;
    if (form.intent !== exp.intent) return true;
    if (form.preserve_pure_gray !== exp.preservePureGray) return true;
    if (!form.tac_limit_enabled || Number(form.tac_limit_pct) !== exp.tacLimitPct) return true;

    for (const [k, v] of Object.entries(exp.ppdUpdates)) {
      if ((form.ppd_options[k] ?? "") !== v) return true;
    }

    const effDup = assistantSel.duplex && exp.family.allowDuplex && exp.weightClass.duplexAllowed;
    const expPdfDup = effDup ? "long_edge" : "off";
    if (form.pdf_duplex !== expPdfDup) return true;
    if (form.pdf_grayscale !== assistantSel.grayscale) return true;

    return false;
  });

  function findProfilePath(keyword: string): string | null {
    const low = keyword.toLowerCase();
    const match = iccProfiles.find(
      (p) =>
        p.color_space === "Cmyk" &&
        p.moxcms_supported &&
        p.path &&
        ((p.description ?? "").toLowerCase().includes(low) ||
          p.path.toLowerCase().includes(low))
    );
    return match?.path ?? null;
  }

  function applySelectionToForm(sel: PaperAssistantSelection) {
    const setup = buildPaperSetup({
      familyId: sel.familyId,
      weightGsm: sel.weightGsm,
      duplex: sel.duplex,
      grayscale: sel.grayscale,
      customSlotKeyword: sel.customSlotKeyword || undefined,
      ppdSummary,
      iccProfiles,
      mediaAliases,
      families: allFamilies,
    });
    const effDup = sel.duplex && setup.family.allowDuplex && setup.weightClass.duplexAllowed;
    form.cmyk_icc = setup.cmykIcc;
    form.intent = setup.intent;
    form.preserve_pure_black = true;
    form.preserve_pure_gray = setup.preservePureGray;
    form.tac_limit_enabled = true;
    form.tac_limit_pct = setup.tacLimitPct;
    form.ppd_options = { ...form.ppd_options, ...setup.ppdUpdates };
    form.pdf_duplex = effDup ? "long_edge" : "off";
    form.pdf_grayscale = sel.grayscale;
  }

  onMount(async () => {
    const [loadedIcc, loadedPresets, loadedAliases, loadedPapers, loadedAcc, loadedSpool] =
      await Promise.all([
        listIccProfiles(),
        listPrintPresets(),
        getMediaAliases(),
        getCustomPapers(),
        getInstalledAccessories(),
        getSpoolerConfig().catch(() => null),
      ]);
    spoolerEnabled = !!loadedSpool?.enabled;
    iccProfiles = loadedIcc;
    presets = loadedPresets;
    mediaAliases = loadedAliases;
    customPapers = loadedPapers;
    accessories = loadedAcc;

    const defaultIcc =
      (printer?.default_cmyk_icc &&
        iccProfiles.find((p) => p.path === printer.default_cmyk_icc)?.path) ??
      findProfilePath("fogra39") ??
      iccProfiles.find((p) => p.color_space === "Cmyk" && p.moxcms_supported)?.path ??
      null;
    form.cmyk_icc = defaultIcc;
    bootReady = true;
  });

  $effect(() => {
    const ppdPath = printer?.ppd_path;
    if (!ppdPath) {
      ppdSummary = null;
      return;
    }
    getPpdOptions(ppdPath)
      .then((res) => {
        ppdSummary = res;
      })
      .catch(() => {
        ppdSummary = null;
      });
  });

  $effect(() => {
    const pid = printer?.id ?? null;
    getDuplexCalibration(pid)
      .then((cal) => {
        form.back_offset_x_mm = cal.back_offset_x_mm;
        form.back_offset_y_mm = cal.back_offset_y_mm;
        form.back_mirror_x = cal.back_mirror_x;
        form.back_rotate_180 = cal.back_rotate_180;
        form.back_skip_marks = cal.back_skip_marks;
      })
      .catch(() => {});
  });

  // Prima sincronizzazione automatica appena ICC e PPD sono entrambi pronti
  $effect(() => {
    if (bootReady && ppdSummary && assistantEnabled && !initialAssistantSynced && !selectedPresetId) {
      initialAssistantSynced = true;
      applySelectionToForm(assistantSel);
    }
  });

  // Validazione live dei vincoli *UIConstraints del PPD
  $effect(() => {
    const ppdPath = printer?.ppd_path;
    if (!ppdPath) {
      conflicts = [];
      return;
    }
    const selected: Record<string, string> = { ...form.ppd_options };
    if (form.paper !== "custom") {
      const pageMap: Record<string, string> = {
        a4: "A4",
        a3: "A3",
        sra3: "SRA3",
        a5: "A5",
        letter: "Letter",
        legal: "Legal",
        tabloid: "Tabloid",
        super_b: "SuperB",
        statement: "Statement",
      };
      selected.PageSize = pageMap[form.paper] ?? form.paper.toUpperCase();
    }
    validatePpdOptions(ppdPath, selected)
      .then((res) => {
        conflicts = res;
      })
      .catch(() => {
        conflicts = [];
      });
  });

  $effect(() => {
    const tot = proof?.pdf_total_pages;
    if (tot && pdfPage > tot) {
      pdfPage = tot;
    }
  });

  function buildVdpPayload(allowed: boolean) {
    const v = form.vdp;
    const start = Math.max(0, Math.round(Number(v.start_number) || 0));
    const end = Math.max(start, Math.round(Number(v.end_number) || start));
    return {
      enabled: allowed && v.enabled,
      prefix: v.prefix ?? "",
      suffix: v.suffix ?? "",
      start_number: start,
      end_number: end,
      pad_digits: Math.max(1, Math.min(8, Math.round(Number(v.pad_digits) || 4))),
      order: v.order,
      font: v.font,
      font_size_pt: Math.max(5, Math.min(72, Number(v.font_size_pt) || 12)),
      color: v.color,
      rotation_deg: Math.round(Number(v.rotation_deg) || 0),
      pos1_x_mm: Math.max(0, Number(v.pos1_x_mm) || 0),
      pos1_y_mm: Math.max(0, Number(v.pos1_y_mm) || 0),
      pos2_enabled: v.pos2_enabled,
      pos2_x_mm: Math.max(0, Number(v.pos2_x_mm) || 0),
      pos2_y_mm: Math.max(0, Number(v.pos2_y_mm) || 0),
      pos2_rotation_deg: Math.round(Number(v.pos2_rotation_deg) || 0),
      perf_line_enabled: v.perf_line_enabled,
      perf_line_horizontal: !!v.perf_line_horizontal,
      perf_line_x_mm: Math.max(1, Number(v.perf_line_x_mm) || 30),
      perf_line_color: v.perf_line_color ?? "pure_black_k",
      perf_line_width_pt: Math.max(0.15, Math.min(3, Number(v.perf_line_width_pt) || 0.45)),
      perf_line_opacity_pct: Math.max(
        10,
        Math.min(100, Math.round(Number(v.perf_line_opacity_pct) || 100))
      ),
    };
  }

  // Ricalcolo automatico debounced del Soft-Proof live (immagini e pagine PDF via PDFium)
  $effect(() => {
    const canPreview =
      !!fileInfo &&
      (fileInfo.kind === "image" ||
        (fileInfo.kind === "pdf" && fileInfo.pdfium_available && !fileInfo.pdf_encrypted));

    if (!canPreview || !fileInfo) {
      proof = null;
      proofError = null;
      return;
    }

    const req = {
      path: fileInfo.path,
      paper: form.paper,
      custom_width_mm: Number(form.custom_width_mm) || 210,
      custom_height_mm: Number(form.custom_height_mm) || 297,
      fit: form.fit,
      orientation: form.orientation,
      margin_mm: Number(form.margin_mm) || 0,
      source_space: form.source_space,
      cmyk_icc: form.cmyk_icc,
      intent: form.intent,
      preserve_pure_black: form.preserve_pure_black,
      preserve_pure_gray: form.preserve_pure_gray,
      tac_limit_pct: form.tac_limit_enabled ? Number(form.tac_limit_pct) : null,
      tac_warn_pct: Number(form.tac_warn_pct) || 300,
      view_mode: viewMode,
      pdf_page:
        fileInfo.kind === "pdf" || form.vdp.enabled ? pdfPage : null,
      force_grayscale: effectiveGrayscale,
      simulate_toner_save: effectiveTonerSave,
      grid_cols:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct"
          ? 1
          : Math.max(1, Math.min(40, Math.round(Number(form.grid_cols) || 1))),
      grid_rows:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct"
          ? 1
          : Math.max(1, Math.min(40, Math.round(Number(form.grid_rows) || 1))),
      grid_gap_mm:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct"
          ? 0
          : Math.max(0, Number(form.grid_gap_mm) || 0),
      bleed_mm:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct"
          ? 0
          : Math.max(0, Number(form.bleed_mm) || 0),
      item_width_mm:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct" ? null : form.item_width_mm,
      item_height_mm:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct" ? null : form.item_height_mm,
      crop_marks:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct" ? false : form.crop_marks,
      prepress_brightness:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct"
          ? 0
          : Math.round(Number(form.prepress_brightness) || 0),
      prepress_contrast:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct"
          ? 0
          : Math.round(Number(form.prepress_contrast) || 0),
      prepress_gamma:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct"
          ? 1.0
          : Number(form.prepress_gamma) || 1.0,
      prepress_saturation:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct"
          ? 0
          : Math.round(Number(form.prepress_saturation) || 0),
      auto_bleed:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct" ? false : form.auto_bleed,
      reg_target:
        fileInfo.kind === "pdf" && form.pdf_mode === "direct" ? "off" : form.reg_target,
      back_offset_x_mm: Number(form.back_offset_x_mm) || 0,
      back_offset_y_mm: Number(form.back_offset_y_mm) || 0,
      back_mirror_x: form.back_mirror_x,
      back_rotate_180: form.back_rotate_180,
      back_skip_marks: form.back_skip_marks,
      pdf_page_range: form.pdf_page_range,
      impose_mode:
        fileInfo.kind === "pdf" && form.pdf_mode === "rip" ? form.impose_mode : "step_repeat",
      booklet_binding: form.booklet_binding,
      booklet_creep_mm: Number(form.booklet_creep_mm) || 0,
      booklet_gutter_mm: Number(form.booklet_gutter_mm) || 0,
      booklet_fold_marks: form.booklet_fold_marks,
      booklet_crop_marks: form.booklet_crop_marks,
      vdp: buildVdpPayload(
        !(fileInfo.kind === "pdf" && form.pdf_mode === "direct") &&
          (fileInfo.kind !== "pdf" || form.impose_mode === "step_repeat")
      ),
    };

    const reqId = ++proofReqCounter;
    proofLoading = true;
    proofError = null;

    const timer = setTimeout(async () => {
      try {
        const res = await renderSoftproof(req);
        if (reqId === proofReqCounter) {
          proof = res;
        }
      } catch (e) {
        if (reqId === proofReqCounter) {
          proofError = reportError("SoftProof", e, false).summary;
        }
      } finally {
        if (reqId === proofReqCounter) {
          proofLoading = false;
        }
      }
    }, 150);

    return () => clearTimeout(timer);
  });

  async function loadFilePath(chosen: string) {
    execResult = null;
    execError = null;
    try {
      const inspected = await inspectPrintFile(chosen);
      fileInfo = inspected;
      pdfPage = 1;
      form.pdf_page_range = "";
      if (inspected.kind === "pdf") {
        const autoRip =
          inspected.pdfium_available && inspected.pdf_preflight?.recommended_mode === "rip";
        form.pdf_mode = autoRip ? "rip" : "direct";
        viewMode = autoRip ? "softproof" : "original";
      } else {
        form.impose_mode = "step_repeat";
        viewMode = "softproof";
      }
    } catch (e) {
      execError = reportError("Print", e).summary;
    }
  }

  async function handlePickFile() {
    const chosen = await pickPrintFile();
    if (!chosen) return;
    activeSpoolJobId = null;
    activeSpoolJobName = null;
    await loadFilePath(chosen);
  }

  $effect(() => {
    if (incomingFile && incomingFile.seq !== lastIncomingSeq) {
      lastIncomingSeq = incomingFile.seq;
      activeSpoolJobId = incomingFile.spoolJobId ?? null;
      activeSpoolJobName = incomingFile.spoolJobName ?? null;
      loadFilePath(incomingFile.path);
    }
  });

  function handleChangePdfMode(mode: PdfModeKey) {
    form.pdf_mode = mode;
    viewMode = mode === "rip" ? "softproof" : "original";
  }

  function handleSelectPreset(presetId: string) {
    selectedPresetId = presetId;
    presetError = null;
    if (!presetId) return;
    const p = presets.find((item) => item.id === presetId);
    if (!p) return;

    // Quando carichi un preset salvato passiamo in controllo manuale così tutte le sue impostazioni restano esatte
    assistantEnabled = false;
    form.paper = p.paper;
    form.custom_width_mm = p.custom_width_mm;
    form.custom_height_mm = p.custom_height_mm;
    form.fit = p.fit;
    form.orientation = p.orientation;
    form.margin_mm = p.margin_mm;
    form.max_dpi = p.max_dpi;
    form.cmyk_icc = p.cmyk_icc;
    form.intent = p.intent;
    form.preserve_pure_gray = p.pure_gray;
    form.tac_limit_enabled = p.tac_limit_pct > 0 && p.tac_limit_pct < 400;
    form.tac_limit_pct = p.tac_limit_pct > 0 && p.tac_limit_pct < 400 ? p.tac_limit_pct : 300;
    form.ppd_options = { ...p.ppd_options };
    form.pdf_duplex = p.pdf_duplex;
    form.pdf_grayscale = p.pdf_grayscale;
  }

  function buildPresetPayload(id: string, label: string): PrintPresetDto {
    return {
      id,
      label,
      paper: form.paper,
      custom_width_mm: Number(form.custom_width_mm) || 210,
      custom_height_mm: Number(form.custom_height_mm) || 297,
      fit: form.fit,
      orientation: form.orientation,
      margin_mm: Number(form.margin_mm) || 0,
      max_dpi: Number(form.max_dpi) || 300,
      cmyk_icc: form.cmyk_icc,
      intent: form.intent,
      pure_gray: form.preserve_pure_gray,
      tac_limit_pct: form.tac_limit_enabled ? Number(form.tac_limit_pct) : 400,
      ppd_options: { ...form.ppd_options },
      pdf_duplex: form.pdf_duplex,
      pdf_grayscale: form.pdf_grayscale,
    };
  }

  async function handleSavePreset(label: string): Promise<boolean> {
    presetBusy = true;
    presetError = null;
    try {
      const updated = await savePrintPreset(buildPresetPayload("", label));
      presets = updated;
      const saved = updated.find((p) => p.label === label);
      if (saved) selectedPresetId = saved.id;
      return true;
    } catch (e) {
      presetError = reportError("Preset", e).summary;
      return false;
    } finally {
      presetBusy = false;
    }
  }

  async function handleUpdatePreset(presetId: string): Promise<boolean> {
    const cur = presets.find((p) => p.id === presetId);
    if (!cur) return false;
    presetBusy = true;
    presetError = null;
    try {
      presets = await savePrintPreset(buildPresetPayload(cur.id, cur.label));
      return true;
    } catch (e) {
      presetError = reportError("Preset", e).summary;
      return false;
    } finally {
      presetBusy = false;
    }
  }

  async function handleDeletePreset(presetId: string) {
    presetBusy = true;
    presetError = null;
    try {
      presets = await deletePrintPreset(presetId);
      if (selectedPresetId === presetId) {
        selectedPresetId = "";
      }
    } catch (e) {
      presetError = reportError("Preset", e).summary;
    } finally {
      presetBusy = false;
    }
  }

  function handleToggleAssistant(next: boolean) {
    assistantEnabled = next;
    if (next) {
      selectedPresetId = "";
      applySelectionToForm(assistantSel);
    }
  }

  function handleChangeAssistant(next: PaperAssistantSelection) {
    assistantSel = next;
    if (assistantEnabled) {
      selectedPresetId = "";
      applySelectionToForm(next);
    }
  }

  function handleReapplyAssistant() {
    applySelectionToForm(assistantSel);
  }

  async function handleSaveAssistantPreset(suggestedLabel: string) {
    await handleSavePreset(suggestedLabel);
  }

  function handleOpenGuide(tab: "guide" | "presets" | "aliases") {
    guideTab = tab;
    guideOpen = true;
  }

  function handlePickFamilyFromGuide(familyId: PaperFamilyId, weightGsm: number) {
    const fam = getPaperFamily(familyId, allFamilies);
    assistantEnabled = true;
    selectedPresetId = "";
    const next: PaperAssistantSelection = {
      familyId,
      weightGsm,
      duplex: fam.allowDuplex ? assistantSel.duplex : false,
      grayscale: false,
      customSlotKeyword: "",
    };
    assistantSel = next;
    applySelectionToForm(next);
  }

  function buildPresetFromTemplate(tpl: StarterPresetTemplate): PrintPresetDto {
    const setup = buildPaperSetup({
      familyId: tpl.familyId,
      weightGsm: tpl.weightGsm,
      duplex: tpl.duplex,
      grayscale: tpl.grayscale,
      ppdSummary,
      iccProfiles,
      mediaAliases,
      families: allFamilies,
    });
    return {
      id: tpl.id,
      label: tpl.label,
      paper: tpl.paper,
      custom_width_mm: 210,
      custom_height_mm: 297,
      fit: "fit",
      orientation: "auto",
      margin_mm: 5,
      max_dpi: 300,
      cmyk_icc: setup.cmykIcc,
      intent: setup.intent,
      pure_gray: setup.preservePureGray,
      tac_limit_pct: setup.tacLimitPct,
      ppd_options: setup.ppdUpdates,
      pdf_duplex: tpl.pdfDuplex,
      pdf_grayscale: tpl.grayscale,
    };
  }

  async function handleImportTemplate(tpl: StarterPresetTemplate) {
    presetBusy = true;
    presetError = null;
    try {
      presets = await savePrintPreset(buildPresetFromTemplate(tpl));
    } catch (e) {
      presetError = reportError("Preset", e).summary;
    } finally {
      presetBusy = false;
    }
  }

  async function handleImportAllTemplates(): Promise<number> {
    presetBusy = true;
    presetError = null;
    let added = 0;
    try {
      const existingIds = new Set(presets.map((p) => p.id));
      const existingLabels = new Set(presets.map((p) => p.label));
      for (const tpl of STARTER_PRESET_TEMPLATES) {
        if (existingIds.has(tpl.id) || existingLabels.has(tpl.label)) continue;
        presets = await savePrintPreset(buildPresetFromTemplate(tpl));
        added += 1;
      }
      return added;
    } catch (e) {
      presetError = reportError("Preset", e).summary;
      return added;
    } finally {
      presetBusy = false;
    }
  }

  async function handleSaveAliases(next: Record<string, string>): Promise<boolean> {
    presetBusy = true;
    presetError = null;
    try {
      mediaAliases = await saveMediaAliases(next);
      return true;
    } catch (e) {
      presetError = reportError("Preset", e).summary;
      return false;
    } finally {
      presetBusy = false;
    }
  }

  async function handleSaveCustomPaper(paper: PaperFamilySpec): Promise<boolean> {
    presetBusy = true;
    presetError = null;
    try {
      customPapers = await saveCustomPaper(paper);
      return true;
    } catch (e) {
      presetError = reportError("Preset", e).summary;
      return false;
    } finally {
      presetBusy = false;
    }
  }

  async function handleDeleteCustomPaper(id: string): Promise<boolean> {
    presetBusy = true;
    presetError = null;
    try {
      customPapers = await deleteCustomPaper(id);
      if (assistantSel.familyId === id) {
        assistantSel = { ...assistantSel, familyId: "coated_matte", weightGsm: 170 };
        if (assistantEnabled) applySelectionToForm(assistantSel);
      }
      return true;
    } catch (e) {
      presetError = reportError("Preset", e).summary;
      return false;
    } finally {
      presetBusy = false;
    }
  }

  async function handleToggleAccessory(
    key: AccessoryKey,
    enabled: boolean,
    lockedKeywords: string[]
  ) {
    accessoriesBusy = true;
    const nextAcc: InstalledAccessories = { ...accessories, [key]: enabled };
    try {
      accessories = await saveInstalledAccessories(nextAcc);
      if (!enabled && lockedKeywords.length > 0) {
        const cleaned = { ...form.ppd_options };
        for (const kw of lockedKeywords) {
          delete cleaned[kw];
        }
        form.ppd_options = cleaned;
      }
    } catch (e) {
      presetError = reportError("Preset", e).summary;
    } finally {
      accessoriesBusy = false;
    }
  }

  async function handleSaveDuplexCalibration(): Promise<boolean> {
    regCalBusy = true;
    try {
      await saveDuplexCalibration(printer?.id ?? null, {
        back_offset_x_mm: Number(form.back_offset_x_mm) || 0,
        back_offset_y_mm: Number(form.back_offset_y_mm) || 0,
        back_mirror_x: form.back_mirror_x,
        back_rotate_180: form.back_rotate_180,
        back_skip_marks: form.back_skip_marks,
      });
      return true;
    } catch (e) {
      presetError = reportError("Preset", e).summary;
      return false;
    } finally {
      regCalBusy = false;
    }
  }
async function handlePrintCalibrationSheet() {
    execBusy = true;
    execError = null;
    execResult = null;
    try {
      const msg = await printDuplexCalibrationSheet({
        printer_id: printer?.id ?? null,
        paper: form.paper,
        custom_width_mm: Number(form.custom_width_mm) || 210,
        custom_height_mm: Number(form.custom_height_mm) || 297,
        back_offset_x_mm: Number(form.back_offset_x_mm) || 0,
        back_offset_y_mm: Number(form.back_offset_y_mm) || 0,
        back_rotate_180: form.back_rotate_180,
        ppd_options: form.ppd_options,
        force_constraints: form.force_constraints,
      });
      execResult = {
        mode: "print",
        kind: "calibration",
        printer_name: printer?.name ?? "Stampante",
        job_bytes: 4096,
        compressed_cmyk_bytes: null,
        printed_dims: null,
        rotated_90: false,
        color_stats: null,
        exported_to: null,
        message: msg,
      };
    } catch (e) {
      execError = reportError("Print", e).summary;
    } finally {
      execBusy = false;
    }
  }

  function handlePickVdpCoord(target: "pos1" | "pos2" | "perf", xMm: number, yMm: number) {
    const rx = Number(Math.max(0, xMm).toFixed(1));
    const ry = Number(Math.max(0, yMm).toFixed(1));
    if (target === "pos1") {
      form.vdp.pos1_x_mm = rx;
      form.vdp.pos1_y_mm = ry;
    } else if (target === "pos2") {
      form.vdp.pos2_enabled = true;
      form.vdp.pos2_x_mm = rx;
      form.vdp.pos2_y_mm = ry;
    } else {
      form.vdp.perf_line_enabled = true;
      const dist = form.vdp.perf_line_horizontal ? ry : rx;
      form.vdp.perf_line_x_mm = Math.max(1, dist);
    }
  }

  function handlePrintKeydown(e: KeyboardEvent) {
    if (guideOpen) return;
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key.toLowerCase() === "o") {
      e.preventDefault();
      handlePickFile();
      return;
    }
    if (mod && e.key === "Enter" && canRun) {
      e.preventDefault();
      runJob(spoolerEnabled ? "spool_print" : "print");
      return;
    }
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    const total = proof?.pdf_total_pages ?? fileInfo?.pdf_pages ?? 1;
    if (total > 1) {
      if (e.key === "ArrowLeft" && pdfPage > 1) {
        e.preventDefault();
        pdfPage = pdfPage - 1;
      } else if (e.key === "ArrowRight" && pdfPage < total) {
        e.preventDefault();
        pdfPage = pdfPage + 1;
      }
    }
  }
  function handleReset() {
    selectedPresetId = "";
    presetError = null;
    form = makeDefaultForm(findProfilePath("fogra39"));
    viewMode = "softproof";
    execResult = null;
    execError = null;
    if (assistantEnabled) {
      applySelectionToForm(assistantSel);
    }
  }

  const canRun = $derived(
    !!fileInfo &&
      !execBusy &&
      !(fileInfo.kind === "pdf" && fileInfo.pdf_encrypted) &&
      (conflicts.length === 0 || form.force_constraints)
  );

  async function runJob(mode: PrintExecMode) {
    if (!fileInfo) return;
    execResult = null;
    execError = null;

    let exportPath: string | null = null;
    if (mode === "export") {
      const isDirectPjl = fileInfo.kind === "pdf" && form.pdf_mode === "direct";
      exportPath = await pickExportJobPath(isDirectPjl, fileInfo.file_name);
      if (!exportPath) return;
    }

    execBusy = true;
    try {
      execResult = await executePrintJob({
        path: fileInfo.path,
        printer_id: printer?.id ?? null,
        mode,
        export_path: exportPath,
        paper: form.paper,
        custom_width_mm: Number(form.custom_width_mm) || 210,
        custom_height_mm: Number(form.custom_height_mm) || 297,
        fit: form.fit,
        orientation: form.orientation,
        margin_mm: Number(form.margin_mm) || 0,
        copies: Math.max(1, Number(form.copies) || 1),
        max_dpi: Number(form.max_dpi) || 0,
        source_space: form.source_space,
        cmyk_icc: form.cmyk_icc,
        intent: form.intent,
        preserve_pure_black: form.preserve_pure_black,
        preserve_pure_gray: form.preserve_pure_gray,
        tac_limit_pct: form.tac_limit_enabled ? Number(form.tac_limit_pct) : null,
        ppd_options: form.ppd_options,
        force_constraints: form.force_constraints,
        pdf_duplex: form.pdf_duplex,
        pdf_grayscale: form.pdf_grayscale,
        pdf_mode: form.pdf_mode,
        pdf_page_range: form.pdf_page_range,
        grid_cols: Math.max(1, Math.min(40, Math.round(Number(form.grid_cols) || 1))),
        grid_rows: Math.max(1, Math.min(40, Math.round(Number(form.grid_rows) || 1))),
        grid_gap_mm: Math.max(0, Number(form.grid_gap_mm) || 0),
        bleed_mm: Math.max(0, Number(form.bleed_mm) || 0),
        item_width_mm: form.item_width_mm,
        item_height_mm: form.item_height_mm,
        crop_marks: form.crop_marks,
        prepress_brightness: Math.round(Number(form.prepress_brightness) || 0),
        prepress_contrast: Math.round(Number(form.prepress_contrast) || 0),
        prepress_gamma: Number(form.prepress_gamma) || 1.0,
        prepress_saturation: Math.round(Number(form.prepress_saturation) || 0),
        auto_bleed: form.auto_bleed,
        reg_target: form.reg_target,
        back_offset_x_mm: Number(form.back_offset_x_mm) || 0,
        back_offset_y_mm: Number(form.back_offset_y_mm) || 0,
        back_mirror_x: form.back_mirror_x,
        back_rotate_180: form.back_rotate_180,
        back_skip_marks: form.back_skip_marks,
        impose_mode:
          fileInfo.kind === "pdf" && form.pdf_mode === "rip" ? form.impose_mode : "step_repeat",
        booklet_binding: form.booklet_binding,
        booklet_creep_mm: Number(form.booklet_creep_mm) || 0,
        booklet_gutter_mm: Number(form.booklet_gutter_mm) || 0,
        booklet_fold_marks: form.booklet_fold_marks,
        booklet_crop_marks: form.booklet_crop_marks,
        vdp: buildVdpPayload(
            fileInfo.kind !== "pdf" ||
              (form.pdf_mode === "rip" && form.impose_mode === "step_repeat")
          ),
          spool_job_id: activeSpoolJobId,
          spool_paper_label: jobTicket[0]?.text ?? form.paper.toUpperCase(),
          spool_engine_label: jobTicket[1]?.text ?? "",
        });
        if (mode === "print" && execResult) {
          void notifyLocal(
            "job_completed",
            t("notifications.job_sent_title"),
            t("notifications.job_sent_body", {
              file: fileInfo.file_name,
              printer: execResult.printer_name,
            }),
            `direct:${fileInfo.file_name}:${Date.now()}`
          );
        }
      } catch (e) {
      execError = reportError("Print", e).summary;
      void notifyLocal(
        "job_error",
        t("notifications.job_error_title"),
        t("notifications.job_error_body", {
          file: fileInfo.file_name,
          error: execError,
        }),
        `direct-err:${fileInfo.file_name}`
      );
    } finally {
      execBusy = false;
    }
  }
</script>

<svelte:window onkeydown={handlePrintKeydown} />

<section class="page wide">
  <div class="print-layout">
    <PrintControls
      {basicMode}
      bind:activeSubView
      printerName={printer?.name ?? "Konica Minolta bizhub C224e"}
      {fileInfo}
      bind:form
      {iccProfiles}
      {ppdSummary}
      {conflicts}
      {presets}
      {selectedPresetId}
      {presetBusy}
      {presetError}
      {mediaAliases}
      {allFamilies}
      {accessories}
      {accessoriesBusy}
      {regCalBusy}
      calPrintBusy={execBusy}
      {assistantEnabled}
      {assistantSel}
      {assistantModified}
      onPickFile={handlePickFile}
      onSelectPreset={handleSelectPreset}
      onSavePreset={handleSavePreset}
      onUpdatePreset={handleUpdatePreset}
      onDeletePreset={handleDeletePreset}
      onToggleAssistant={handleToggleAssistant}
      onChangeAssistant={handleChangeAssistant}
      onReapplyAssistant={handleReapplyAssistant}
      onSaveAssistantPreset={handleSaveAssistantPreset}
      onOpenGuide={handleOpenGuide}
      onToggleAccessory={handleToggleAccessory}
      onSaveDuplexCalibration={handleSaveDuplexCalibration}
      onPrintCalibrationSheet={handlePrintCalibrationSheet}
      onChangePdfMode={handleChangePdfMode}
      onReset={handleReset}
    />

    <SoftProofStudio
      {basicMode}
      {fileInfo}
      {proof}
      loading={proofLoading}
      error={proofError}
      {viewMode}
      tacWarnPct={form.tac_warn_pct}
      {pdfPage}
      pdfMode={form.pdf_mode}
      vdpActive={form.vdp.enabled &&
        !(fileInfo?.kind === "pdf" && form.pdf_mode === "direct") &&
        (fileInfo?.kind !== "pdf" || form.impose_mode === "step_repeat")}
      vdpHasPos2={form.vdp.pos2_enabled}
      vdpHasPerf={form.vdp.perf_line_enabled}
      onChangeViewMode={(m) => (viewMode = m)}
      onChangePdfPage={(p) => (pdfPage = p)}
      onPickFile={handlePickFile}
      onPickVdpCoord={handlePickVdpCoord}
      onChangeTacWarnPct={(pct) => (form.tac_warn_pct = pct)}
    />
  </div>

  {#if execError}
    <div class="alert-box err">{execError}</div>
  {/if}

  {#if execResult}
    <div class="result-banner">
      <div>
        <strong>{execResult.message}</strong>
        <div class="mono small muted">
          {execResult.printer_name} · {t("print.job_meta_bytes", { kb: (execResult.job_bytes / 1024).toFixed(0) })}
          {#if execResult.compressed_cmyk_bytes != null}
            · {t("print.job_meta_cmyk", { kb: (execResult.compressed_cmyk_bytes / 1024).toFixed(0) })}
          {/if}
          {#if execResult.printed_dims}
            · {execResult.printed_dims[0]}×{execResult.printed_dims[1]} px
          {/if}
        </div>
      </div>
      <span class="pill ok">
        {execResult.mode === "print"
          ? t("print.badge_sent")
          : execResult.mode === "spool_print"
            ? t("print.badge_queued")
            : execResult.mode === "spool_hold"
              ? t("print.badge_hold")
              : t("print.badge_ready")}
      </span>
    </div>
  {/if}

  <footer class="action-bar-clean">
    <div class="action-summary">
      <div class="action-head-line">
        <strong>{printer?.name ?? t("print.printer_fallback")}</strong>
        {#if activeSpoolJobName}
          <span class="muted small">· {t("print.queue_prefix")} {activeSpoolJobName}</span>
        {:else if fileInfo}
          <span class="muted small">· {fileInfo.file_name}</span>
        {/if}
      </div>
      <div class="ticket-line mono" aria-label={t("print.job_summary_aria")}>
        {#each jobTicket as item, idx}
          {#if idx > 0}<span class="sep">·</span>{/if}
          <span class={["ticket-seg", item.tone ?? "neutral"]}>{item.text}</span>
        {/each}
      </div>
    </div>

    <div class="action-cta">
      {#if !basicMode}
      <div class="more-wrap">
        <button
          bind:this={moreBtnEl}
          type="button"
          class="btn secondary more-btn"
          disabled={!canRun}
          aria-label={t("print.more_actions_aria")}
          aria-expanded={moreMenuOpen}
          title={t("print.more_actions_aria")}
          onclick={toggleMoreMenu}
        >
          ⋯
        </button>

        {#if moreMenuOpen}
          <div
            class="more-backdrop"
            role="presentation"
            onclick={() => (moreMenuOpen = false)}
          ></div>
          <div class={["more-menu", { "align-left": moreAlignLeft }]} role="menu">
            {#if spoolerEnabled}
              <button
                type="button"
                role="menuitem"
                onclick={() => {
                  moreMenuOpen = false;
                  runJob("print");
                }}
              >
                {t("print.direct_print_bypass")}
              </button>
            {/if}
            <button
              type="button"
              role="menuitem"
              onclick={() => {
                moreMenuOpen = false;
                runJob("export");
              }}
            >
              {t("print.export_file", { ext: fileInfo?.kind === "pdf" && form.pdf_mode === "direct" ? ".pjl" : ".ps" })}
            </button>
            <button
              type="button"
              role="menuitem"
              onclick={() => {
                moreMenuOpen = false;
                runJob("dry_run");
              }}
            >
              {t("print.dry_run_sim")}
            </button>
          </div>
        {/if}
      </div>

      {/if}

      {#if spoolerEnabled}
        {#if !basicMode}
          <button
            type="button"
            class="btn secondary"
            disabled={!canRun}
            onclick={() => runJob("spool_hold")}
          >
            {execBusy ? t("print.processing_btn") : t("print.process_hold_btn")}
          </button>
        {/if}
        <button
          type="button"
          class="btn primary"
          disabled={!canRun}
          onclick={() => runJob("spool_print")}
        >
          {execBusy ? t("print.sending_btn") : t("print.send_queue_btn")}
        </button>
      {:else}
        <button type="button" class="btn primary" disabled={!canRun} onclick={() => runJob("print")}>
          {execBusy ? t("print.sending_btn") : t("print.start_print_btn")}
        </button>
      {/if}
    </div>
  </footer>

  <PaperGuideModal
    open={guideOpen}
    initialTab={guideTab}
    printerIp={printer?.ip ?? "192.168.1.252"}
    {ppdSummary}
    {allFamilies}
    existingPresets={presets}
    {mediaAliases}
    busy={presetBusy}
    onClose={() => (guideOpen = false)}
    onPickFamily={handlePickFamilyFromGuide}
    onImportTemplate={handleImportTemplate}
    onImportAllTemplates={handleImportAllTemplates}
    onSaveAliases={handleSaveAliases}
    onSaveCustomPaper={handleSaveCustomPaper}
    onDeleteCustomPaper={handleDeleteCustomPaper}
  />
</section>

<style>
  .more-wrap {
    position: relative;
  }

  .more-menu {
    position: absolute;
    bottom: calc(100% + 8px);
    top: auto;
    right: 0;
    left: auto;
    min-width: 224px;
    max-width: calc(100vw - 28px);
    z-index: 120;
  }

  .more-menu.align-left {
    left: 0;
    right: auto;
  }
</style>
