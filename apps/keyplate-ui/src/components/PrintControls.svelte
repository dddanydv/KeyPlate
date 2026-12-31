<script lang="ts">
  import InfoTip from "./InfoTip.svelte";
  import { t } from "../lib/i18n.svelte";
  import type { PaperFamilySpec } from "../lib/paperCatalog";
  import {
    PAPER_SIZE_SPECS,
    formatPaperOptionLabel,
    getGroupedPaperSpecs,
    getPaperStandard,
  } from "../lib/paperStandards.svelte";
  import type {
    AccessoryKey,
    IccProfileInfo,
    InstalledAccessories,
    PpdConflictDto,
    PpdSummaryDto,
    PrintFileInfo,
    PrintFormState,
    PrintPresetDto,
  } from "../lib/printTypes";
  import type { PrintSubView } from "../lib/types";
  import PaperAssistant, { type PaperAssistantSelection } from "./PaperAssistant.svelte";
  import PpdHardwareCard from "./PpdHardwareCard.svelte";

  type WorkspaceMode = "simple" | "prepress";
  type PrepressTab = "sheet" | "impose" | "color" | "hardware";

  const MODE_STORAGE_KEY = "keyplate_print_mode_v1";

  let {
    basicMode = false,
    activeSubView = $bindable<PrintSubView>("simple"),
    printerName,
    fileInfo,
    form = $bindable(),
    iccProfiles,
    ppdSummary,
    conflicts,
    presets,
    selectedPresetId,
    presetBusy,
    presetError,
    mediaAliases,
    allFamilies,
    accessories,
    accessoriesBusy,
    regCalBusy,
    calPrintBusy,
    assistantEnabled,
    assistantSel,
    assistantModified,
    onPickFile,
    onSelectPreset,
    onSavePreset,
    onUpdatePreset,
    onDeletePreset,
    onToggleAssistant,
    onChangeAssistant,
    onReapplyAssistant,
    onSaveAssistantPreset: _onSaveAssistantPreset,
    onOpenGuide,
    onToggleAccessory,
    onSaveDuplexCalibration,
    onPrintCalibrationSheet,
    onChangePdfMode,
    onReset,
  }: {
    basicMode?: boolean;
    activeSubView?: PrintSubView;
    printerName: string;
    fileInfo: PrintFileInfo | null;
    form: PrintFormState;
    iccProfiles: IccProfileInfo[];
    ppdSummary: PpdSummaryDto | null;
    conflicts: PpdConflictDto[];
    presets: PrintPresetDto[];
    selectedPresetId: string;
    presetBusy: boolean;
    presetError: string | null;
    mediaAliases: Record<string, string>;
    allFamilies: PaperFamilySpec[];
    accessories: InstalledAccessories;
    accessoriesBusy: boolean;
    regCalBusy: boolean;
    calPrintBusy: boolean;
    assistantEnabled: boolean;
    assistantSel: PaperAssistantSelection;
    assistantModified: boolean;
    onPickFile: () => void;
    onSelectPreset: (presetId: string) => void;
    onSavePreset: (label: string) => Promise<boolean>;
    onUpdatePreset: (presetId: string) => Promise<boolean>;
    onDeletePreset: (presetId: string) => Promise<void>;
    onToggleAssistant: (next: boolean) => void;
    onChangeAssistant: (next: PaperAssistantSelection) => void;
    onReapplyAssistant: () => void;
    onSaveAssistantPreset: (suggestedLabel: string) => Promise<void>;
    onOpenGuide: (tab: "guide" | "presets" | "aliases") => void;
    onToggleAccessory: (key: AccessoryKey, enabled: boolean, lockedKeywords: string[]) => void;
    onSaveDuplexCalibration: () => Promise<boolean>;
    onPrintCalibrationSheet: () => Promise<void>;
    onChangePdfMode: (mode: "direct" | "rip") => void;
    onReset: () => void;
  } = $props();

  function loadInitialMode(): WorkspaceMode {
    if (typeof window === "undefined") return "simple";
    try {
      const saved = window.localStorage.getItem(MODE_STORAGE_KEY);
      if (saved === "simple" || saved === "prepress") return saved;
    } catch {
      // ignora
    }
    return "simple";
  }

  let mode = $state<WorkspaceMode>(loadInitialMode());
  const effectiveMode = $derived<WorkspaceMode>(basicMode ? "simple" : mode);
  let prepressTab = $state<PrepressTab>("sheet");

  let savingPreset = $state(false);
  let newPresetName = $state("");
  let presetFlash = $state<string | null>(null);
  let regSavedFlash = $state(false);

  async function triggerSaveRegCal() {
    regSavedFlash = false;
    const ok = await onSaveDuplexCalibration();
    if (ok) regSavedFlash = true;
  }

  function setMode(next: WorkspaceMode) {
    mode = next;
    const synced: PrintSubView = next === "simple" ? "simple" : prepressTab;
    if (activeSubView !== synced) activeSubView = synced;
    if (typeof window !== "undefined") {
      try {
        window.localStorage.setItem(MODE_STORAGE_KEY, next);
      } catch {
        // ignora
      }
    }
  }

  function setPrepressTab(tab: PrepressTab) {
    prepressTab = tab;
    if (mode === "prepress" && activeSubView !== tab) {
      activeSubView = tab;
    }
  }

  function jumpToPrepress(tab: PrepressTab) {
    prepressTab = tab;
    setMode("prepress");
  }

  $effect(() => {
    if (basicMode) return;
    if (activeSubView === "simple") {
      if (mode !== "simple") setMode("simple");
    } else {
      if (prepressTab !== activeSubView) prepressTab = activeSubView;
      if (mode !== "prepress") setMode("prepress");
    }
  });

  const paperStd = $derived(getPaperStandard());
  const groupedPapers = $derived(getGroupedPaperSpecs(paperStd));
  const isPdfDirect = $derived(fileInfo?.kind === "pdf" && form.pdf_mode === "direct");
  const isPdfRip = $derived(fileInfo?.kind === "pdf" && form.pdf_mode === "rip");

  const trayOption = $derived.by(() => {
    return (
      (ppdSummary?.options ?? []).find(
        (o) =>
          o.keyword.toLowerCase() === "inputslot" ||
          o.keyword.toLowerCase().includes("inputslot") ||
          o.label.toLowerCase().includes("vassoio")
      ) ?? null
    );
  });

  const currentTrayValue = $derived(
    trayOption ? (form.ppd_options[trayOption.keyword] ?? "") : ""
  );

  function setTrayValue(val: string) {
    if (!trayOption) return;
    const next = { ...form.ppd_options };
    if (!val) {
      delete next[trayOption.keyword];
    } else {
      next[trayOption.keyword] = val;
    }
    form.ppd_options = next;
  }

  const cmykProfiles = $derived(
    iccProfiles.filter((p) => p.color_space === "Cmyk" && p.moxcms_supported && p.path)
  );

  const rgbProfiles = $derived(
    iccProfiles.filter((p) => p.color_space === "Rgb" && p.moxcms_supported && p.path)
  );

  const prepressModified = $derived(
    form.prepress_brightness !== 0 ||
      form.prepress_contrast !== 0 ||
      Math.abs(Number(form.prepress_gamma) - 1.0) >= 0.005 ||
      form.prepress_saturation !== 0
  );

  const totalUp = $derived(
    Math.max(1, Number(form.grid_cols) || 1) * Math.max(1, Number(form.grid_rows) || 1)
  );

  const bookletPlan = $derived.by(() => {
    const pages = fileInfo?.pdf_pages ?? 0;
    if (pages <= 0) return null;
    const slots = Math.max(1, Math.ceil(pages / 4)) * 4;
    return {
      pages,
      sheets: slots / 4,
      spreads: slots / 2,
      blanks: slots - pages,
    };
  });

  const vdpAllowed = $derived(
    !isPdfDirect && (!isPdfRip || form.impose_mode === "step_repeat")
  );

  const vdpPlan = $derived.by(() => {
    const start = Math.max(0, Math.round(Number(form.vdp.start_number) || 0));
    const end = Math.max(start, Math.round(Number(form.vdp.end_number) || start));
    const count = Math.min(10000, end - start + 1);
    const perSheet = Math.max(1, totalUp);
    const sheets = Math.ceil(count / perSheet);
    const pad = Math.max(1, Math.min(8, Math.round(Number(form.vdp.pad_digits) || 4)));
    const sampleStart = `${form.vdp.prefix}${String(start).padStart(pad, "0")}${form.vdp.suffix}`;
    const sampleEnd = `${form.vdp.prefix}${String(start + count - 1).padStart(pad, "0")}${form.vdp.suffix}`;
    return { count, sheets, perSheet, sampleStart, sampleEnd };
  });

  const hasImposeActive = $derived(
    !isPdfDirect &&
      ((isPdfRip && form.impose_mode !== "step_repeat") ||
        (vdpAllowed && form.vdp.enabled) ||
        totalUp > 1 ||
        form.crop_marks ||
        Number(form.bleed_mm) > 0 ||
        form.auto_bleed ||
        form.item_width_mm !== null ||
        form.item_height_mm !== null ||
        form.reg_target !== "off")
  );

  const hasColorActive = $derived(!isPdfDirect && prepressModified);

  const hasHardwareActive = $derived(
    conflicts.length > 0 || Object.keys(form.ppd_options).length > 0
  );

  const hiddenPrepressItems = $derived.by(
    (): { label: string; tab: PrepressTab; warn?: boolean }[] => {
      const out: { label: string; tab: PrepressTab; warn?: boolean }[] = [];
      if (hasImposeActive) {
        const parts: string[] = [];
        if (isPdfRip && form.impose_mode === "booklet") {
          parts.push(t("print_ctrl.mode_booklet"));
        } else if (isPdfRip && form.impose_mode === "nup") {
          parts.push(`N-up ${form.grid_cols}×${form.grid_rows}`);
        } else if (totalUp > 1) {
          parts.push(`${form.grid_cols}×${form.grid_rows}`);
        }
        if (form.impose_mode !== "booklet") {
          if (Number(form.bleed_mm) > 0) parts.push(`+${form.bleed_mm}mm bleed`);
          if (form.auto_bleed) parts.push("Auto-Bleed");
          if (form.crop_marks) parts.push(t("print.ticket_marks"));
        }
        if (vdpAllowed && form.vdp.enabled) {
          parts.push(t("print_ctrl.hidden_vdp", { count: vdpPlan.count }));
        }
        if (form.reg_target !== "off") {
          parts.push(form.reg_target === "all" ? t("print.ticket_reg_all") : t("print_ctrl.hidden_reg_fr"));
        }
        out.push({ label: parts.join(" · ") || t("print_ctrl.tab_impose"), tab: "impose" });
      }
      if (prepressModified && !isPdfDirect) {
        out.push({
          label: t("print_ctrl.hidden_retouch", { gamma: Number(form.prepress_gamma).toFixed(2) }),
          tab: "color",
        });
      }
      if (conflicts.length > 0) {
        out.push({
          label: conflicts.length === 1 ? t("print_ctrl.hidden_conflict_one") : t("print_ctrl.hidden_conflict_many", { count: conflicts.length }),
          tab: "hardware",
          warn: true,
        });
      }
      return out;
    }
  );

  async function submitNewPreset() {
    const trimmed = newPresetName.trim();
    if (!trimmed) return;
    presetFlash = null;
    const ok = await onSavePreset(trimmed);
    if (ok) {
      newPresetName = "";
      savingPreset = false;
      presetFlash = t("print_ctrl.preset_saved", { name: trimmed });
    }
  }

  async function triggerUpdateSelectedPreset() {
    if (!selectedPresetId) return;
    presetFlash = null;
    const cur = presets.find((p) => p.id === selectedPresetId);
    const ok = await onUpdatePreset(selectedPresetId);
    if (ok && cur) {
      presetFlash = t("print_ctrl.preset_updated", { name: cur.label });
    }
  }

  function formatKb(bytes: number): string {
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  function paperDimsMm(): [number, number] {
    if (form.paper === "custom") {
      return [
        Number(form.custom_width_mm) || 210,
        Number(form.custom_height_mm) || 297,
      ];
    }
    const spec = PAPER_SIZE_SPECS.find((p) => p.key === form.paper);
    return spec ? [spec.widthMm, spec.heightMm] : [210, 297];
  }

  function parseOptionalMm(raw: string): number | null {
    const t = raw.trim().replace(",", ".");
    if (!t) return null;
    const n = Number(t);
    return Number.isFinite(n) && n >= 5 ? n : null;
  }

  function autoFillSheet() {
    const w = form.item_width_mm;
    const h = form.item_height_mm;
    if (!w || !h) return;

    const [pageW, pageH] = paperDimsMm();
    const margin = Math.max(0, Number(form.margin_mm) || 0);
    const bleed = Math.max(0, Number(form.bleed_mm) || 0);
    const gap = Math.max(0, Number(form.grid_gap_mm) || 0);
    const availW = Math.max(10, pageW - 2 * margin);
    const availH = Math.max(10, pageH - 2 * margin);

    const pw = w + 2 * bleed;
    const ph = h + 2 * bleed;
    const colsA = Math.max(1, Math.min(40, Math.floor((availW + gap) / (pw + gap))));
    const rowsA = Math.max(1, Math.min(40, Math.floor((availH + gap) / (ph + gap))));

    const colsB = Math.max(1, Math.min(40, Math.floor((availW + gap) / (ph + gap))));
    const rowsB = Math.max(1, Math.min(40, Math.floor((availH + gap) / (pw + gap))));

    if (colsB * rowsB > colsA * rowsA) {
      form.item_width_mm = h;
      form.item_height_mm = w;
      form.grid_cols = colsB;
      form.grid_rows = rowsB;
    } else {
      form.grid_cols = colsA;
      form.grid_rows = rowsA;
    }
    form.crop_marks = true;
    if (form.margin_mm < 7) form.margin_mm = 8;
  }

  function switchImposeMode(next: "step_repeat" | "nup" | "booklet") {
    form.impose_mode = next;
    if (next === "nup" && form.grid_cols === 1 && form.grid_rows === 1) {
      form.grid_cols = 2;
      form.grid_rows = (fileInfo?.pdf_pages ?? 2) >= 4 ? 2 : 1;
      if (Number(form.grid_gap_mm) === 0) form.grid_gap_mm = 4;
    }
    if (next === "booklet" && form.margin_mm < 5) {
      form.margin_mm = 5;
    }
  }

  function resetImposition() {
    form.impose_mode = "step_repeat";
    form.grid_cols = 1;
    form.grid_rows = 1;
    form.grid_gap_mm = 0;
    form.bleed_mm = 0;
    form.item_width_mm = null;
    form.item_height_mm = null;
    form.auto_bleed = false;
    form.crop_marks = false;
    form.reg_target = "off";
    form.booklet_binding = "left";
    form.booklet_creep_mm = 0;
    form.booklet_gutter_mm = 0;
    form.booklet_fold_marks = true;
    form.booklet_crop_marks = false;
    form.vdp.enabled = false;
  }

  function resetPrepress() {
    form.prepress_brightness = 0;
    form.prepress_contrast = 0;
    form.prepress_gamma = 1.0;
    form.prepress_saturation = 0;
  }
</script>

<div class="inspector-shell">
  <!-- Barra superiore: selettore Semplice / Prepress -->
  <div class="inspector-topbar">
    {#if basicMode}
      <span class="sec-label">{t("print_ctrl.basic_panel_title")}</span>
    {:else}
      <div class="mode-switch" role="tablist" aria-label={t("print_ctrl.mode_aria")}>
        <button
          type="button"
          role="tab"
          aria-selected={mode === "simple"}
          class={["mode-tab", { active: mode === "simple" }]}
          onclick={() => setMode("simple")}
        >
          {t("print_ctrl.mode_simple")}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={mode === "prepress"}
          class={["mode-tab", { active: mode === "prepress" }]}
          onclick={() => setMode("prepress")}
        >
          {t("print_ctrl.mode_prepress")}
          {#if mode === "simple" && hiddenPrepressItems.length > 0}
            <span class="tab-dot" aria-hidden="true"></span>
          {/if}
        </button>
      </div>
    {/if}

    <button type="button" class="link-btn" onclick={onReset}>{t("print_ctrl.reset_btn")}</button>
  </div>

  <!-- Fascia sempre visibile: Documento + Preset -->
  <div class="inspector-section doc-strip">
    <div class="file-picker-row">
      <div class="file-box">
        {#if fileInfo}
          <div class="file-name" title={fileInfo.path}>{fileInfo.file_name}</div>
          <div class="file-meta mono">
            {#if fileInfo.kind === "image"}
              {fileInfo.width_px}×{fileInfo.height_px} px · {formatKb(fileInfo.size_bytes)}
            {:else}
              PDF {fileInfo.pdf_version} · {t("print.ticket_pages_short", { count: fileInfo.pdf_pages ?? "?" })} · {formatKb(fileInfo.size_bytes)}
            {/if}
          </div>
        {:else}
          <div class="file-placeholder">{t("print_ctrl.no_doc")}</div>
        {/if}
      </div>
      <button type="button" class="btn primary sm" onclick={onPickFile}>
        {fileInfo ? t("print_ctrl.change_file") : t("print_ctrl.load_file")}
      </button>
    </div>

    {#if !basicMode || presets.length > 0}
      <div class="preset-bar">
        <select
          class="preset-select"
          aria-label={t("print_ctrl.preset_aria")}
          value={selectedPresetId}
          onchange={(e) => {
            presetFlash = null;
            onSelectPreset(e.currentTarget.value);
          }}
        >
          <option value="">{t("print_ctrl.preset_placeholder", { count: presets.length })}</option>
          {#each presets as pr}
            <option value={pr.id}>{pr.label}</option>
          {/each}
        </select>

        {#if !basicMode}
          {#if selectedPresetId}
            <button
              type="button"
              class="btn secondary sm"
              disabled={presetBusy}
              title={t("print_ctrl.preset_update_title")}
              onclick={triggerUpdateSelectedPreset}
            >
              {t("print_ctrl.preset_update_btn")}
            </button>
          {/if}

          <button
            type="button"
            class="btn secondary sm"
            disabled={presetBusy}
            onclick={() => {
              presetFlash = null;
              savingPreset = !savingPreset;
              if (savingPreset && selectedPresetId) {
                const cur = presets.find((p) => p.id === selectedPresetId);
                newPresetName = cur ? `${cur.label} (${t("print_ctrl.preset_copy_suffix")})` : "";
              }
            }}
          >
            {savingPreset ? t("common.cancel") : t("print_ctrl.preset_save_new_btn")}
          </button>

          {#if selectedPresetId}
            <button
              type="button"
              class="btn danger-ghost sm"
              disabled={presetBusy}
              title={t("common.delete")}
              onclick={() => {
                presetFlash = null;
                onDeletePreset(selectedPresetId);
              }}
            >
              {t("common.delete")}
            </button>
          {/if}
        {/if}
      </div>
    {/if}

    {#if !basicMode && savingPreset}
      <div class="preset-save-row">
        <input
          type="text"
          placeholder={t("print_ctrl.preset_name_placeholder")}
          bind:value={newPresetName}
          onkeydown={(e) => {
            if (e.key === "Enter") submitNewPreset();
          }}
        />
        <button
          type="button"
          class="btn primary sm"
          disabled={presetBusy || !newPresetName.trim()}
          onclick={submitNewPreset}
        >
          {t("common.save")}
        </button>
      </div>
    {/if}

    {#if presetFlash}
      <div class="assist-flash mono">{presetFlash}</div>
    {/if}
    {#if presetError}
      <div class="alert-box err small">{presetError}</div>
    {/if}
  </div>

  <!-- ====================================================================== -->
  <!-- MODALITÀ SEMPLICE                                                       -->
  <!-- ====================================================================== -->
  {#if effectiveMode === "simple"}
    <div class="inspector-body">
      <div class="inspector-section flat-embed">
        <PaperAssistant
          enabled={assistantEnabled}
          compact={true}
          basicMode={basicMode}
          familyId={assistantSel.familyId}
          weightGsm={assistantSel.weightGsm}
          duplex={assistantSel.duplex}
          grayscale={assistantSel.grayscale}
          customSlotKeyword={assistantSel.customSlotKeyword}
          isModified={assistantModified}
          {allFamilies}
          {ppdSummary}
          {iccProfiles}
          {mediaAliases}
          busy={presetBusy}
          onToggleEnabled={onToggleAssistant}
          onChangeSelection={onChangeAssistant}
          onReapply={onReapplyAssistant}
          {onOpenGuide}
        />
      </div>

      <div class="inspector-section">
        <div class="sec-label">{t("print_ctrl.sheet_output")}</div>

        {#if !basicMode && fileInfo?.kind === "pdf"}
          <div class="pdf-inline-switch">
            <div class="field-head">
              <span>{t("print_ctrl.pdf_engine")}</span>
              <InfoTip
                title={t("print_ctrl.pdf_tip_title")}
                text={t("print_ctrl.pdf_tip_short")}
              />
            </div>
            <div class="inline-seg">
              <button
                type="button"
                class={["inline-seg-btn", { active: form.pdf_mode === "direct" }]}
                onclick={() => onChangePdfMode("direct")}
              >
                {t("print_ctrl.pdf_vector")}
              </button>
              <button
                type="button"
                class={["inline-seg-btn", { active: form.pdf_mode === "rip" }]}
                disabled={!fileInfo.pdfium_available}
                onclick={() => onChangePdfMode("rip")}
              >
                {t("print_ctrl.pdf_rip_short")}
              </button>
            </div>
          </div>
        {/if}

        <div class="form-grid">
          <label class="field">
            <span>{t("print_ctrl.paper_size")}</span>
            <select bind:value={form.paper}>
              <optgroup label={paperStd === "ansi" ? t("paper_std.group_ansi") : t("paper_std.group_iso")}>
                {#each groupedPapers.primary as spec (spec.key)}
                  <option value={spec.key}>{formatPaperOptionLabel(spec, paperStd)}</option>
                {/each}
              </optgroup>
              <optgroup label={paperStd === "ansi" ? t("paper_std.group_iso") : t("paper_std.group_ansi")}>
                {#each groupedPapers.secondary as spec (spec.key)}
                  <option value={spec.key}>{formatPaperOptionLabel(spec, paperStd)}</option>
                {/each}
              </optgroup>
              {#if !isPdfDirect && !basicMode}
                <option value="custom">{t("paper_std.custom_mm")}</option>
              {/if}
            </select>
          </label>

          {#if trayOption}
            <label class="field">
              <span>{t("print_ctrl.tray_label")}</span>
              <select
                value={currentTrayValue}
                onchange={(e) => setTrayValue(e.currentTarget.value)}
              >
                <option value="">{t("common.auto")}</option>
                {#each trayOption.choices as ch}
                  <option value={ch.keyword}>{ch.label}</option>
                {/each}
              </select>
            </label>
          {/if}

          <label class="field">
            <span>{t("print_ctrl.copies")}</span>
            <input type="number" min="1" max="999" bind:value={form.copies} />
          </label>

          {#if form.paper === "custom" && !isPdfDirect}
            <div class="custom-size-row">
              <label class="field">
                <span>{t("print_ctrl.width_mm")}</span>
                <input type="number" min="50" max="335" step="1" bind:value={form.custom_width_mm} />
              </label>
              <label class="field">
                <span>{t("print_ctrl.height_mm")}</span>
                <input type="number" min="50" max="1200" step="1" bind:value={form.custom_height_mm} />
              </label>
            </div>
          {/if}

          {#if isPdfDirect}
            <label class="field">
              <span>{t("print_ctrl.duplex_label")}</span>
              <select bind:value={form.pdf_duplex}>
                <option value="off">{t("print_ctrl.duplex_off")}</option>
                <option value="long_edge">{t("print_ctrl.duplex_long")}</option>
                <option value="short_edge">{t("print_ctrl.duplex_short")}</option>
              </select>
            </label>
          {:else}
            <label class="field">
              <span>{t("print_ctrl.fit_label")}</span>
              <select bind:value={form.fit}>
                <option value="fit">{t("print_ctrl.fit_fit")}</option>
                <option value="fill">{t("print_ctrl.fit_fill")}</option>
                <option value="actual">{t("print_ctrl.fit_actual")}</option>
              </select>
            </label>

            <label class="field">
              <span>{t("print_ctrl.orientation_label")}</span>
              <select bind:value={form.orientation}>
                <option value="auto">{t("common.auto")}</option>
                <option value="portrait">{t("print_ctrl.orient_portrait")}</option>
                <option value="landscape">{t("print_ctrl.orient_landscape")}</option>
              </select>
            </label>
          {/if}
        </div>

        {#if isPdfDirect}
          <label class="check-row">
            <input type="checkbox" bind:checked={form.pdf_grayscale} />
            <span>{t("print_ctrl.print_bw_check")}</span>
          </label>
        {:else if fileInfo?.kind === "pdf"}
          <label class="field">
            <span>{t("print_ctrl.page_range_label", { count: fileInfo.pdf_pages ?? "?" })}</span>
            <input
              type="text"
              class="mono"
              placeholder={t("print_ctrl.page_range_placeholder")}
              bind:value={form.pdf_page_range}
            />
          </label>
        {/if}
      </div>

      {#if !basicMode && hiddenPrepressItems.length > 0}
        <div class="inspector-section prepress-notice">
          <div class="notice-inline">
            <span class="notice-label">{t("print_ctrl.active_in_prepress")}</span>
            {#each hiddenPrepressItems as item, idx}
              {#if idx > 0}<span class="sep">·</span>{/if}
              <button
                type="button"
                class={["notice-link", { warn: item.warn }]}
                onclick={() => jumpToPrepress(item.tab)}
              >
                {item.label}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>

  <!-- ====================================================================== -->
  <!-- MODALITÀ PREPRESS (Inspector a 4 schede interne)                        -->
  <!-- ====================================================================== -->
  {:else}
    <div class="inspector-tabs" role="tablist" aria-label={t("print_ctrl.tabs_aria")}>
      <button
        type="button"
        role="tab"
        aria-selected={prepressTab === "sheet"}
        class={["itab", { active: prepressTab === "sheet" }]}
        onclick={() => setPrepressTab("sheet")}
      >
        {t("print_ctrl.tab_sheet")}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={prepressTab === "impose"}
        class={["itab", { active: prepressTab === "impose" }]}
        onclick={() => setPrepressTab("impose")}
      >
        {t("print_ctrl.tab_impose")}
        {#if hasImposeActive}
          <span class="tab-dot" aria-hidden="true"></span>
        {/if}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={prepressTab === "color"}
        class={["itab", { active: prepressTab === "color" }]}
        onclick={() => setPrepressTab("color")}
      >
        {t("print_ctrl.tab_color")}
        {#if hasColorActive}
          <span class="tab-dot" aria-hidden="true"></span>
        {/if}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={prepressTab === "hardware"}
        class={["itab", { active: prepressTab === "hardware" }]}
        onclick={() => setPrepressTab("hardware")}
      >
        {t("print_ctrl.tab_hardware")}
        {#if conflicts.length > 0}
          <span class="tab-dot err" aria-hidden="true"></span>
        {:else if hasHardwareActive}
          <span class="tab-dot muted-dot" aria-hidden="true"></span>
        {/if}
      </button>
    </div>

    <div class="inspector-body">
      <!-- TAB 1: FOGLIO & CARTA -->
      {#if prepressTab === "sheet"}
        <div class="inspector-section flat-embed">
          <PaperAssistant
            enabled={assistantEnabled}
            compact={false}
            familyId={assistantSel.familyId}
            weightGsm={assistantSel.weightGsm}
            duplex={assistantSel.duplex}
            grayscale={assistantSel.grayscale}
            customSlotKeyword={assistantSel.customSlotKeyword}
            isModified={assistantModified}
            {allFamilies}
            {ppdSummary}
            {iccProfiles}
            {mediaAliases}
            busy={presetBusy}
            onToggleEnabled={onToggleAssistant}
            onChangeSelection={onChangeAssistant}
            onReapply={onReapplyAssistant}
            {onOpenGuide}
          />
        </div>

        {#if fileInfo?.kind === "pdf"}
          <div class="inspector-section">
            <div class="sec-head">
              <div class="head-with-tip">
                <span class="sec-label">{t("print_ctrl.pdf_engine")}</span>
                <InfoTip
                  title={t("print_ctrl.pdf_tip_title")}
                  text={t("print_ctrl.pdf_tip_long")}
                />
              </div>
              {#if fileInfo.pdf_preflight}
                <span class="muted mono small">
                  {t("print_ctrl.pdf_recommended")} {fileInfo.pdf_preflight.recommended_mode === "rip" ? t("print_ctrl.pdf_rip_short") : "PJL"}
                </span>
              {/if}
            </div>

            <div class="inline-seg">
              <button
                type="button"
                class={["inline-seg-btn", { active: form.pdf_mode === "direct" }]}
                onclick={() => onChangePdfMode("direct")}
              >
                {t("print_ctrl.pdf_vector")}
              </button>
              <button
                type="button"
                class={["inline-seg-btn", { active: form.pdf_mode === "rip" }]}
                disabled={!fileInfo.pdfium_available}
                onclick={() => onChangePdfMode("rip")}
              >
                {t("print_ctrl.pdf_rip_long")}
              </button>
            </div>

            {#if form.pdf_mode === "rip"}
              <label class="field">
                <span>{t("print_ctrl.page_range_label", { count: fileInfo.pdf_pages ?? "?" })}</span>
                <input
                  type="text"
                  class="mono"
                  placeholder={t("print_ctrl.page_range_placeholder")}
                  bind:value={form.pdf_page_range}
                />
              </label>
            {/if}
          </div>
        {/if}

        <div class="inspector-section">
          <div class="sec-label">{t("print_ctrl.format_tray_margins")}</div>

          <div class="form-grid">
            <label class="field">
              <span>{t("print_ctrl.paper_size")}</span>
              <select bind:value={form.paper}>
                <optgroup label={paperStd === "ansi" ? t("paper_std.group_ansi") : t("paper_std.group_iso")}>
                  {#each groupedPapers.primary as spec (spec.key)}
                    <option value={spec.key}>{formatPaperOptionLabel(spec, paperStd)}</option>
                  {/each}
                </optgroup>
                <optgroup label={paperStd === "ansi" ? t("paper_std.group_iso") : t("paper_std.group_ansi")}>
                  {#each groupedPapers.secondary as spec (spec.key)}
                    <option value={spec.key}>{formatPaperOptionLabel(spec, paperStd)}</option>
                  {/each}
                </optgroup>
                {#if !isPdfDirect}
                  <option value="custom">{t("paper_std.custom_mm")}</option>
                {/if}
              </select>
            </label>

            {#if trayOption}
              <label class="field">
                <span>{t("print_ctrl.tray_label")}</span>
                <select
                  value={currentTrayValue}
                  onchange={(e) => setTrayValue(e.currentTarget.value)}
                >
                  <option value="">{t("common.auto")}</option>
                  {#each trayOption.choices as ch}
                    <option value={ch.keyword}>{ch.label}</option>
                  {/each}
                </select>
              </label>
            {/if}

            <label class="field">
              <span>{t("print_ctrl.copies_sheets")}</span>
              <input type="number" min="1" max="999" bind:value={form.copies} />
            </label>

            {#if form.paper === "custom" && !isPdfDirect}
              <div class="custom-size-row">
                <label class="field">
                  <span>{t("print_ctrl.width_mm")}</span>
                  <input type="number" min="50" max="335" step="1" bind:value={form.custom_width_mm} />
                </label>
                <label class="field">
                  <span>{t("print_ctrl.height_mm")}</span>
                  <input type="number" min="50" max="1200" step="1" bind:value={form.custom_height_mm} />
                </label>
              </div>
            {/if}

            {#if isPdfDirect}
              <label class="field">
                <span>{t("print_ctrl.duplex_label")}</span>
                <select bind:value={form.pdf_duplex}>
                  <option value="off">{t("print_ctrl.duplex_off")}</option>
                  <option value="long_edge">{t("print_ctrl.duplex_long")}</option>
                  <option value="short_edge">{t("print_ctrl.duplex_short")}</option>
                </select>
              </label>
            {:else}
              <label class="field">
                <span>{t("print_ctrl.fit_label")}</span>
                <select bind:value={form.fit}>
                  <option value="fit">{t("print_ctrl.fit_fit")}</option>
                  <option value="fill">{t("print_ctrl.fit_fill")}</option>
                  <option value="actual">{t("print_ctrl.fit_actual")}</option>
                </select>
              </label>

              <label class="field">
                <span>{t("print_ctrl.orientation_label")}</span>
                <select bind:value={form.orientation}>
                  <option value="auto">{t("common.auto")}</option>
                  <option value="portrait">{t("print_ctrl.orient_portrait")}</option>
                  <option value="landscape">{t("print_ctrl.orient_landscape")}</option>
                </select>
              </label>

              <label class="field">
                <span>{t("print_ctrl.margin_mm")}</span>
                <input type="number" min="0" max="50" step="1" bind:value={form.margin_mm} />
              </label>

              <div class="field">
                <div class="field-head">
                  <span>{t("print_ctrl.max_dpi")}</span>
                  <InfoTip
                    title={t("print_ctrl.dpi_tip_title")}
                    text={t("print_ctrl.dpi_tip_text")}
                    tip={t("print_ctrl.dpi_tip_hint")}
                  />
                </div>
                <select bind:value={form.max_dpi}>
                  <option value={150}>{t("print_ctrl.dpi_150")}</option>
                  <option value={300}>{t("print_ctrl.dpi_300")}</option>
                  <option value={600}>{t("print_ctrl.dpi_600")}</option>
                  <option value={0}>{t("print_ctrl.dpi_native")}</option>
                </select>
              </div>
            {/if}
          </div>

          {#if isPdfDirect}
            <label class="check-row">
              <input type="checkbox" bind:checked={form.pdf_grayscale} />
              <span>{t("print_ctrl.force_bw_check")}</span>
            </label>
          {/if}
        </div>

      <!-- TAB 2: IMPOSIZIONE & TAGLIO -->
      {:else if prepressTab === "impose"}
        {#if isPdfDirect}
          <div class="inspector-section mode-gate">
            <strong>{t("print_ctrl.impose_gate_title")}</strong>
            <p class="muted">{t("print_ctrl.impose_gate_body")}</p>
            {#if fileInfo?.pdfium_available}
              <button
                type="button"
                class="btn primary sm"
                onclick={() => onChangePdfMode("rip")}
              >
                {t("print_ctrl.switch_to_rip_btn")}
              </button>
            {/if}
          </div>
        {:else}
          {#if isPdfRip}
            <div class="inspector-section">
              <div class="sec-head">
                <span class="sec-label">{t("print_ctrl.impose_type_label")}</span>
                {#if hasImposeActive}
                  <button type="button" class="link-btn" onclick={resetImposition}>{t("print_ctrl.clear_btn")}</button>
                {/if}
              </div>
              <div class="inline-seg cols-3">
                <button
                  type="button"
                  class={["inline-seg-btn", { active: form.impose_mode === "step_repeat" }]}
                  onclick={() => switchImposeMode("step_repeat")}
                >
                  Step &amp; Repeat
                </button>
                <button
                  type="button"
                  class={["inline-seg-btn", { active: form.impose_mode === "nup" }]}
                  onclick={() => switchImposeMode("nup")}
                >
                  N-up
                </button>
                <button
                  type="button"
                  class={["inline-seg-btn", { active: form.impose_mode === "booklet" }]}
                  onclick={() => switchImposeMode("booklet")}
                >
                  {t("print_ctrl.mode_booklet")}
                </button>
              </div>
            </div>
          {/if}

          {#if isPdfRip && form.impose_mode === "booklet"}
            <div class="inspector-section">
              <div class="sec-head">
                <div class="head-with-tip">
                  <span class="sec-label">{t("print_ctrl.booklet_head")}</span>
                  <InfoTip
                    title={t("print_ctrl.booklet_tip_title")}
                    text={t("print_ctrl.booklet_tip_text")}
                    tip={t("print_ctrl.booklet_tip_hint")}
                  />
                </div>
              </div>

              {#if bookletPlan}
                <div class="booklet-summary mono">
                  {t("print_ctrl.booklet_summary", { pages: bookletPlan.pages, sheets: bookletPlan.sheets, sheetWord: bookletPlan.sheets === 1 ? t("print_ctrl.sheet_one") : t("print_ctrl.sheet_many"), spreads: bookletPlan.spreads, blanksPart: bookletPlan.blanks > 0 ? t("print_ctrl.booklet_blanks", { count: bookletPlan.blanks }) : "" })}
                </div>
              {/if}

              <div class="form-grid">
                <label class="field">
                  <span>{t("print_ctrl.binding_label")}</span>
                  <select bind:value={form.booklet_binding}>
                    <option value="left">{t("print_ctrl.binding_left")}</option>
                    <option value="right">{t("print_ctrl.binding_right")}</option>
                  </select>
                </label>

                <div class="field">
                  <div class="field-head">
                    <span>{t("print_ctrl.creep_label")}</span>
                    <InfoTip
                      title={t("print_ctrl.creep_tip_title")}
                      text={t("print_ctrl.creep_tip_text")}
                      tip={t("print_ctrl.creep_tip_hint")}
                    />
                  </div>
                  <input
                    type="number"
                    min="0"
                    max="5"
                    step="0.1"
                    class="mono"
                    bind:value={form.booklet_creep_mm}
                  />
                </div>

                <label class="field">
                  <span>{t("print_ctrl.gutter_label")}</span>
                  <input
                    type="number"
                    min="0"
                    max="30"
                    step="0.5"
                    class="mono"
                    bind:value={form.booklet_gutter_mm}
                  />
                </label>
              </div>

              <div class="impose-checks">
                <label class="check-row">
                  <input type="checkbox" bind:checked={form.booklet_fold_marks} />
                  <span>{t("print_ctrl.fold_marks_check")}</span>
                </label>
                <label class="check-row">
                  <input type="checkbox" bind:checked={form.booklet_crop_marks} />
                  <span>{t("print_ctrl.booklet_crop_check")}</span>
                </label>
              </div>
            </div>
          {:else}
            <div class="inspector-section">
              <div class="sec-head">
                <span class="sec-label">
                  {isPdfRip && form.impose_mode === "nup"
                    ? t("print_ctrl.nup_head")
                    : t("print_ctrl.grid_head")}
                </span>
                <div class="sec-actions">
                  {#if totalUp > 1}
                    <span class="muted mono small">
                      {isPdfRip && form.impose_mode === "nup" ? t("print.ticket_pages_per_sheet", { count: totalUp }) : t("print.ticket_per_sheet", { count: totalUp })}
                    </span>
                  {/if}
                  {#if !isPdfRip && hasImposeActive}
                    <button type="button" class="link-btn" onclick={resetImposition}>{t("print_ctrl.clear_btn")}</button>
                  {/if}
                </div>
              </div>

              <div class="grid-4-mini">
                <label class="field">
                  <span>{t("print_ctrl.cols_label")}</span>
                  <input type="number" min="1" max="40" step="1" bind:value={form.grid_cols} />
                </label>
                <label class="field">
                  <span>{t("print_ctrl.rows_label")}</span>
                  <input type="number" min="1" max="40" step="1" bind:value={form.grid_rows} />
                </label>
                <label class="field">
                  <span>{t("print_ctrl.gap_label")}</span>
                  <input type="number" min="0" max="40" step="0.5" bind:value={form.grid_gap_mm} />
                </label>
                <div class="field">
                  <div class="field-head">
                    <span>{t("print_ctrl.bleed_label")}</span>
                    <InfoTip
                      title={t("print_ctrl.bleed_tip_title")}
                      text={t("print_ctrl.bleed_tip_text")}
                      tip={t("print_ctrl.bleed_tip_hint")}
                    />
                  </div>
                  <input type="number" min="0" max="15" step="0.5" bind:value={form.bleed_mm} />
                </div>
              </div>
            </div>

            <div class="inspector-section">
              <div class="sec-label">{t("print_ctrl.fixed_size_head")}</div>
              <div class="fixed-size-row">
                <label class="field">
                  <span>{t("print_ctrl.trim_w_label")}</span>
                  <input
                    type="number"
                    min="5"
                    max="320"
                    step="0.5"
                    placeholder="Auto"
                    value={form.item_width_mm ?? ""}
                    oninput={(e) => {
                      form.item_width_mm = parseOptionalMm(e.currentTarget.value);
                    }}
                  />
                </label>
                <label class="field">
                  <span>{t("print_ctrl.trim_h_label")}</span>
                  <input
                    type="number"
                    min="5"
                    max="450"
                    step="0.5"
                    placeholder="Auto"
                    value={form.item_height_mm ?? ""}
                    oninput={(e) => {
                      form.item_height_mm = parseOptionalMm(e.currentTarget.value);
                    }}
                  />
                </label>
                <button
                  type="button"
                  class="btn secondary sm autofill-btn"
                  disabled={!form.item_width_mm || !form.item_height_mm}
                  onclick={autoFillSheet}
                >
                  {t("print_ctrl.autofill_btn")}
                </button>
              </div>
            </div>

            <div class="inspector-section">
              <div class="sec-label">{t("print_ctrl.trim_marks_head")}</div>
              <div class="impose-checks">
                <div class="check-with-tip">
                  <label class="check-row">
                    <input
                      type="checkbox"
                      bind:checked={form.auto_bleed}
                      onchange={() => {
                        if (form.auto_bleed && Number(form.bleed_mm) <= 0) form.bleed_mm = 2;
                        if (form.auto_bleed && form.crop_marks && form.margin_mm < 7) form.margin_mm = 8;
                      }}
                    />
                    <span>{t("print_ctrl.autobleed_check")}</span>
                  </label>
                  <InfoTip
                    title={t("print_ctrl.autobleed_tip_title")}
                    text={t("print_ctrl.autobleed_tip_text")}
                  />
                </div>

                <div class="check-with-tip">
                  <label class="check-row">
                    <input
                      type="checkbox"
                      bind:checked={form.crop_marks}
                      onchange={() => {
                        if (form.crop_marks && form.margin_mm < 6) form.margin_mm = 8;
                      }}
                    />
                    <span>{t("print_ctrl.cropmarks_check")}</span>
                  </label>
                  <InfoTip
                    title={t("print_ctrl.cropmarks_tip_title")}
                    text={t("print_ctrl.cropmarks_tip_text")}
                  />
                </div>
              </div>

              {#if form.crop_marks && form.margin_mm < 6}
                <p class="marks-hint">{t("print_ctrl.margin_warn_marks")}</p>
              {/if}
            </div>
          {/if}

          {#if vdpAllowed}
            <div class="inspector-section">
              <div class="sec-head">
                <label class="check-row">
                  <input type="checkbox" bind:checked={form.vdp.enabled} />
                  <span class="sec-label">{t("print_ctrl.vdp_head")}</span>
                </label>
                <InfoTip
                  title={t("print_ctrl.vdp_tip_title")}
                  text={t("print_ctrl.vdp_tip_text")}
                  tip={t("print_ctrl.vdp_tip_hint")}
                />
              </div>

              {#if form.vdp.enabled}
                <div class="booklet-summary mono">
                  {vdpPlan.sampleStart} → {vdpPlan.sampleEnd} · {vdpPlan.count} · {vdpPlan.sheets} {vdpPlan.sheets === 1 ? t("print_ctrl.sheet_one") : t("print_ctrl.sheet_many")} ({vdpPlan.perSheet}/f)
                </div>

                <div class="grid-4-mini">
                  <label class="field">
                    <span>{t("print_ctrl.vdp_prefix")}</span>
                    <input type="text" class="mono" bind:value={form.vdp.prefix} />
                  </label>
                  <label class="field">
                    <span>{t("print_ctrl.vdp_from")}</span>
                    <input type="number" min="0" max="999999" step="1" class="mono" bind:value={form.vdp.start_number} />
                  </label>
                  <label class="field">
                    <span>{t("print_ctrl.vdp_to")}</span>
                    <input type="number" min="0" max="999999" step="1" class="mono" bind:value={form.vdp.end_number} />
                  </label>
                  <label class="field">
                    <span>{t("print_ctrl.vdp_digits")}</span>
                    <input type="number" min="1" max="8" step="1" class="mono" bind:value={form.vdp.pad_digits} />
                  </label>
                </div>

                <div class="form-grid">
                  <label class="field">
                    <span>{t("print_ctrl.vdp_order_label")}</span>
                    <select bind:value={form.vdp.order}>
                      <option value="cut_and_stack">{t("print_ctrl.vdp_order_stack")}</option>
                      <option value="sequential">{t("print_ctrl.vdp_order_seq")}</option>
                    </select>
                  </label>

                  <label class="field">
                    <span>{t("print_ctrl.vdp_font_label")}</span>
                    <select bind:value={form.vdp.font}>
                      <option value="helvetica_bold">Helvetica Bold</option>
                      <option value="courier_bold">Courier Bold (mono)</option>
                      <option value="times_bold">Times Bold</option>
                    </select>
                  </label>

                  <label class="field">
                    <span>{t("print_ctrl.vdp_color_label")}</span>
                    <select bind:value={form.vdp.color}>
                      <option value="pure_black_k">{t("print_ctrl.vdp_color_k")}</option>
                      <option value="red">{t("print_ctrl.vdp_color_red")}</option>
                    </select>
                  </label>

                  <div class="grid-2-tight">
                    <label class="field">
                      <span>{t("print_ctrl.vdp_size_pt")}</span>
                      <input type="number" min="5" max="72" step="0.5" class="mono" bind:value={form.vdp.font_size_pt} />
                    </label>
                    <label class="field">
                      <span>{t("print_ctrl.vdp_rot")}</span>
                      <select bind:value={form.vdp.rotation_deg}>
                        <option value={0}>0°</option>
                        <option value={90}>90°</option>
                        <option value={180}>180°</option>
                        <option value={270}>270°</option>
                      </select>
                    </label>
                  </div>
                </div>

                <div class="field-head">
                  <span>{t("print_ctrl.vdp_pos1_head")}</span>
                  <InfoTip
                    title={t("print_ctrl.vdp_pos_tip_title")}
                    text={t("print_ctrl.vdp_pos_tip_text")}
                  />
                </div>
                <div class="form-grid">
                  <label class="field">
                    <span>X1 (mm)</span>
                    <input type="number" min="0" max="320" step="0.5" class="mono" bind:value={form.vdp.pos1_x_mm} />
                  </label>
                  <label class="field">
                    <span>Y1 (mm)</span>
                    <input type="number" min="0" max="450" step="0.5" class="mono" bind:value={form.vdp.pos1_y_mm} />
                  </label>
                </div>

                <div class="impose-checks">
                  <label class="check-row">
                    <input type="checkbox" bind:checked={form.vdp.pos2_enabled} />
                    <span>{t("print_ctrl.vdp_pos2_check")}</span>
                  </label>

                  {#if form.vdp.pos2_enabled}
                    <div class="form-grid">
                      <label class="field">
                        <span>{t("print_ctrl.vdp_x2")}</span>
                        <input type="number" min="0" max="320" step="0.5" class="mono" bind:value={form.vdp.pos2_x_mm} />
                      </label>
                      <label class="field">
                        <span>{t("print_ctrl.vdp_y2")}</span>
                        <input type="number" min="0" max="450" step="0.5" class="mono" bind:value={form.vdp.pos2_y_mm} />
                      </label>
                      <label class="field">
                        <span>{t("print_ctrl.vdp_rot2")}</span>
                        <select bind:value={form.vdp.pos2_rotation_deg}>
                          <option value={0}>0°</option>
                          <option value={90}>90°</option>
                          <option value={180}>180°</option>
                          <option value={270}>270°</option>
                        </select>
                      </label>
                    </div>
                  {/if}

                  <label class="check-row">
                    <input type="checkbox" bind:checked={form.vdp.perf_line_enabled} />
                    <span>{t("print_ctrl.vdp_perf_check")}</span>
                  </label>

                  {#if form.vdp.perf_line_enabled}
                    <div class="form-grid">
                      <label class="field">
                        <span>{t("print_ctrl.vdp_perf_orient")}</span>
                        <select bind:value={form.vdp.perf_line_horizontal}>
                          <option value={false}>{t("print_ctrl.vdp_perf_vert")}</option>
                          <option value={true}>{t("print_ctrl.vdp_perf_horiz")}</option>
                        </select>
                      </label>
                      <label class="field">
                        <span>
                          {form.vdp.perf_line_horizontal
                            ? t("print_ctrl.vdp_perf_dist_top")
                            : t("print_ctrl.vdp_perf_dist_left")}
                        </span>
                        <input type="number" min="1" max="320" step="0.5" class="mono" bind:value={form.vdp.perf_line_x_mm} />
                      </label>
                      <label class="field">
                        <span>{t("print_ctrl.vdp_perf_color")}</span>
                        <select bind:value={form.vdp.perf_line_color}>
                          <option value="pure_black_k">{t("print_ctrl.vdp_color_k")}</option>
                          <option value="gray_k">{t("print_ctrl.vdp_perf_color_gray")}</option>
                          <option value="red">{t("print_ctrl.vdp_perf_color_red")}</option>
                        </select>
                      </label>
                      <label class="field">
                        <span>{t("print_ctrl.vdp_perf_width")}</span>
                        <input type="number" min="0.15" max="3" step="0.05" class="mono" bind:value={form.vdp.perf_line_width_pt} />
                      </label>
                      <label class="field">
                        <span>{t("print_ctrl.vdp_perf_opacity")}</span>
                        <input type="number" min="10" max="100" step="5" class="mono" bind:value={form.vdp.perf_line_opacity_pct} />
                      </label>
                    </div>
                  {/if}
                </div>
              {/if}
            </div>
          {/if}

          <div class="inspector-section">
            <div class="sec-head">
              <div class="head-with-tip">
                <span class="sec-label">{t("print_ctrl.reg_head")}</span>
                <InfoTip
                  title={t("print_ctrl.reg_tip_title")}
                  text={t("print_ctrl.reg_tip_text")}
                  tip={t("print_ctrl.reg_tip_hint")}
                />
              </div>
              {#if form.reg_target !== "off"}
                <button
                  type="button"
                  class="link-btn"
                  disabled={regCalBusy}
                  onclick={triggerSaveRegCal}
                >
                  {regSavedFlash ? t("print_ctrl.reg_saved") : t("print_ctrl.reg_save_printer")}
                </button>
              {/if}
            </div>

            <label class="field">
              <span>{t("print_ctrl.reg_apply_label")}</span>
              <select
                bind:value={form.reg_target}
                onchange={() => (regSavedFlash = false)}
              >
                <option value="off">{t("print_ctrl.reg_off")}</option>
                <option value="even">{t("print_ctrl.reg_even")}</option>
                <option value="all">{t("print_ctrl.reg_all")}</option>
              </select>
            </label>

            {#if form.reg_target !== "off"}
              <div class="form-grid">
                <label class="field">
                  <span>{t("print_ctrl.reg_ox")}</span>
                  <input
                    type="number"
                    min="-10"
                    max="10"
                    step="0.1"
                    class="mono"
                    bind:value={form.back_offset_x_mm}
                    oninput={() => (regSavedFlash = false)}
                  />
                </label>
                <label class="field">
                  <span>{t("print_ctrl.reg_oy")}</span>
                  <input
                    type="number"
                    min="-10"
                    max="10"
                    step="0.1"
                    class="mono"
                    bind:value={form.back_offset_y_mm}
                    oninput={() => (regSavedFlash = false)}
                  />
                </label>
              </div>

              <div class="impose-checks">
                <label class="check-row">
                  <input
                    type="checkbox"
                    bind:checked={form.back_mirror_x}
                    onchange={() => (regSavedFlash = false)}
                  />
                  <span>{t("print_ctrl.reg_mirror_x")}</span>
                </label>
                <label class="check-row">
                  <input
                    type="checkbox"
                    bind:checked={form.back_rotate_180}
                    onchange={() => (regSavedFlash = false)}
                  />
                  <span>{t("print_ctrl.reg_rot_180")}</span>
                </label>
                <label class="check-row">
                  <input
                    type="checkbox"
                    bind:checked={form.back_skip_marks}
                    onchange={() => (regSavedFlash = false)}
                  />
                  <span>{t("print_ctrl.reg_skip_marks")}</span>
                </label>
              </div>

              <button
                type="button"
                class="btn secondary sm"
                disabled={calPrintBusy}
                title={t("print_ctrl.reg_cal_title")}
                onclick={onPrintCalibrationSheet}
              >
                {calPrintBusy ? t("print_ctrl.reg_cal_sending") : t("print_ctrl.reg_cal_btn")}
              </button>
            {/if}
          </div>
        {/if}

      <!-- TAB 3: COLORE ICC & RITOCCO -->
      {:else if prepressTab === "color"}
        {#if isPdfDirect}
          <div class="inspector-section mode-gate">
            <strong>{t("print_ctrl.color_gate_title")}</strong>
            <p class="muted">{t("print_ctrl.color_gate_body")}</p>
            {#if fileInfo?.pdfium_available}
              <button
                type="button"
                class="btn primary sm"
                onclick={() => onChangePdfMode("rip")}
              >
                {t("print_ctrl.switch_to_rip_btn")}
              </button>
            {/if}
          </div>
        {:else}
          <div class="inspector-section">
            <div class="sec-label">{t("print_ctrl.color_head")}</div>

            <div class="form-stack">
              <label class="field">
                <span>{t("print_ctrl.dest_icc_label", { count: cmykProfiles.length })}</span>
                <select
                  value={form.cmyk_icc ?? ""}
                  onchange={(e) => {
                    const v = e.currentTarget.value;
                    form.cmyk_icc = v ? v : null;
                  }}
                >
                  <option value="">{t("print_ctrl.icc_fallback_gcr")}</option>
                  {#each cmykProfiles as p}
                    <option value={p.path}>{p.description ?? p.path}</option>
                  {/each}
                </select>
              </label>

              <div class="form-grid">
                <label class="field">
                  <span>{t("print_ctrl.source_space_label")}</span>
                  <select bind:value={form.source_space}>
                    <option value="srgb">{t("print_ctrl.source_srgb")}</option>
                    <option value="p3">Display P3</option>
                    {#each rgbProfiles as p}
                      {#if p.path}
                        <option value={p.path}>{p.description ?? p.path}</option>
                      {/if}
                    {/each}
                  </select>
                </label>

                <div class="field">
                  <div class="field-head">
                    <span>{t("print_ctrl.intent_label")}</span>
                    <InfoTip
                      title={t("print_ctrl.intent_tip_title")}
                      text={t("print_ctrl.intent_tip_text")}
                    />
                  </div>
                  <select bind:value={form.intent}>
                    <option value="perceptual">{t("print_ctrl.intent_perceptual")}</option>
                    <option value="relative">{t("print_ctrl.intent_relative")}</option>
                    <option value="saturation">{t("print_ctrl.intent_saturation")}</option>
                    <option value="absolute">{t("print_ctrl.intent_absolute")}</option>
                  </select>
                </div>
              </div>

              <div class="checks-grid">
                <div class="check-with-tip">
                  <label class="check-row">
                    <input type="checkbox" bind:checked={form.preserve_pure_black} />
                    <span>{t("print_ctrl.pure_black_check")}</span>
                  </label>
                  <InfoTip
                    title={t("print_ctrl.pure_black_tip_title")}
                    text={t("print_ctrl.pure_black_tip_text")}
                  />
                </div>

                <label class="check-row">
                  <input type="checkbox" bind:checked={form.preserve_pure_gray} />
                  <span>{t("print_ctrl.pure_gray_check")}</span>
                </label>
              </div>

              <div class="tac-row">
                <div class="check-with-tip">
                  <label class="check-row">
                    <input type="checkbox" bind:checked={form.tac_limit_enabled} />
                    <span>{t("print_ctrl.tac_limit_label")}</span>
                  </label>
                  <InfoTip
                    title={t("print_ctrl.tac_tip_title")}
                    text={t("print_ctrl.tac_tip_text")}
                    tip={t("print_ctrl.tac_tip_hint")}
                  />
                </div>
                <input
                  type="range"
                  min="220"
                  max="360"
                  step="5"
                  disabled={!form.tac_limit_enabled}
                  bind:value={form.tac_limit_pct}
                />
                <span class="mono tac-val">
                  {form.tac_limit_enabled ? `${form.tac_limit_pct}%` : "Off"}
                </span>
              </div>
            </div>
          </div>

          <div class="inspector-section">
            <div class="sec-head">
              <span class="sec-label">{t("print_ctrl.retouch_head")}</span>
              {#if prepressModified}
                <button type="button" class="link-btn" onclick={resetPrepress}>{t("print_ctrl.reset_btn")}</button>
              {/if}
            </div>

            <div class="prepress-sliders">
              <div class="slider-item">
                <div class="slider-head">
                  <div class="field-head">
                    <span>{t("print_ctrl.gamma_label")}</span>
                    <InfoTip
                      title={t("print_ctrl.gamma_tip_title")}
                      text={t("print_ctrl.gamma_tip_text")}
                      tip={t("print_ctrl.gamma_tip_hint")}
                    />
                  </div>
                  <span class="mono">{Number(form.prepress_gamma).toFixed(2)}</span>
                </div>
                <input
                  type="range"
                  min="0.6"
                  max="1.6"
                  step="0.02"
                  bind:value={form.prepress_gamma}
                />
              </div>

              <div class="slider-item">
                <div class="slider-head">
                  <span>{t("print_ctrl.brightness_label")}</span>
                  <span class="mono">{form.prepress_brightness > 0 ? "+" : ""}{form.prepress_brightness}</span>
                </div>
                <input
                  type="range"
                  min="-50"
                  max="50"
                  step="1"
                  bind:value={form.prepress_brightness}
                />
              </div>

              <div class="slider-item">
                <div class="slider-head">
                  <span>{t("print_ctrl.contrast_label")}</span>
                  <span class="mono">{form.prepress_contrast > 0 ? "+" : ""}{form.prepress_contrast}</span>
                </div>
                <input
                  type="range"
                  min="-50"
                  max="50"
                  step="1"
                  bind:value={form.prepress_contrast}
                />
              </div>

              <div class="slider-item">
                <div class="slider-head">
                  <span>{t("print_ctrl.saturation_label")}</span>
                  <span class="mono">{form.prepress_saturation > 0 ? "+" : ""}{form.prepress_saturation}</span>
                </div>
                <input
                  type="range"
                  min="-50"
                  max="50"
                  step="1"
                  bind:value={form.prepress_saturation}
                />
              </div>
            </div>
          </div>
        {/if}

      <!-- TAB 4: HARDWARE PPD -->
      {:else}
        <div class="inspector-section flat-embed">
          <PpdHardwareCard
            {printerName}
            {ppdSummary}
            ppdOptions={form.ppd_options}
            {mediaAliases}
            {accessories}
            {accessoriesBusy}
            {conflicts}
            bind:forceConstraints={form.force_constraints}
            onChangePpdOptions={(next) => {
              form.ppd_options = next;
            }}
            {onToggleAccessory}
          />
        </div>
      {/if}
    </div>
  {/if}
</div>