<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import {
    PPD_WEIGHT_CLASSES,
    STARTER_PRESET_TEMPLATES,
    isCustomMediaSlot,
    type IccKind,
    type PaperFamilyId,
    type PaperFamilySpec,
    type QualityProfile,
    type RiskLevel,
    type StarterPresetTemplate,
  } from "../lib/paperCatalog";
  import type { IntentKey, PpdSummaryDto, PrintPresetDto } from "../lib/printTypes";

  type GuideTab = "guide" | "presets" | "aliases";

  let {
    open,
    initialTab = "guide",
    printerIp,
    ppdSummary,
    allFamilies,
    existingPresets,
    mediaAliases,
    busy,
    onClose,
    onPickFamily,
    onImportTemplate,
    onImportAllTemplates,
    onSaveAliases,
    onSaveCustomPaper,
    onDeleteCustomPaper,
  }: {
    open: boolean;
    initialTab?: GuideTab;
    printerIp: string;
    ppdSummary: PpdSummaryDto | null;
    allFamilies: PaperFamilySpec[];
    existingPresets: PrintPresetDto[];
    mediaAliases: Record<string, string>;
    busy: boolean;
    onClose: () => void;
    onPickFamily: (familyId: PaperFamilyId, weightGsm: number) => void;
    onImportTemplate: (tpl: StarterPresetTemplate) => Promise<void>;
    onImportAllTemplates: () => Promise<number>;
    onSaveAliases: (next: Record<string, string>) => Promise<boolean>;
    onSaveCustomPaper: (paper: PaperFamilySpec) => Promise<boolean>;
    onDeleteCustomPaper: (id: string) => Promise<boolean>;
  } = $props();

  let tab = $state<GuideTab>("guide");
  let draftAliases = $state<Record<string, string>>({});
  let statusMsg = $state<string | null>(null);

  let editorOpen = $state(false);
  let editId = $state("");
  let editName = $state("");
  let editShortName = $state("");
  let editExamples = $state("");
  let editWeightsText = $state("170, 200, 250");
  let editDefaultWeight = $state(200);
  let editIccKind = $state<IccKind>("coated");
  let editIntent = $state<IntentKey>("perceptual");
  let editQualityProfile = $state<QualityProfile>("photo");
  let editTacPct = $state(290);
  let editPureGray = $state(false);
  let editGlossy = $state(false);
  let editForceBypass = $state(true);
  let editAllowDuplex = $state(false);
  let editRisk = $state<RiskLevel>("ok");
  let editTrayTip = $state("");
  let editSummary = $state("");

  $effect(() => {
    if (open) {
      tab = initialTab;
      draftAliases = { ...mediaAliases };
      statusMsg = null;
      editorOpen = false;
    }
  });

  const customSlots = $derived.by(() => {
    const mediaOpt = (ppdSummary?.options ?? []).find(
      (o) =>
        o.keyword.toLowerCase().includes("mediatype") ||
        o.label.toLowerCase().includes("tipo di carta") ||
        o.label.toLowerCase().includes("media type")
    );
    if (!mediaOpt) return [];
    return mediaOpt.choices.filter((c) => isCustomMediaSlot(c.keyword, c.label));
  });

  const existingLabels = $derived(new Set(existingPresets.map((p) => p.label)));

  const remainingTemplatesCount = $derived(
    STARTER_PRESET_TEMPLATES.filter((tpl) => !existingLabels.has(tpl.label)).length
  );

  function categoryLabel(cat: StarterPresetTemplate["category"]): string {
    if (cat === "Carte Speciali") return t("paper_guide.cat_special");
    if (cat === "Documenti PDF") return t("paper_guide.cat_pdf");
    return t("paper_guide.cat_paper_photo");
  }

  function openNewPaperEditor() {
    editId = "";
    editName = "";
    editShortName = "";
    editExamples = "";
    editWeightsText = "170, 200, 250";
    editDefaultWeight = 200;
    editIccKind = "coated";
    editIntent = "perceptual";
    editQualityProfile = "photo";
    editTacPct = 290;
    editPureGray = false;
    editGlossy = false;
    editForceBypass = true;
    editAllowDuplex = false;
    editRisk = "ok";
    editTrayTip = t("paper_guide.default_tray_tip");
    editSummary = "";
    editorOpen = true;
    statusMsg = null;
  }

  function openEditFromFamily(fam: PaperFamilySpec, asCopy: boolean) {
    editId = asCopy ? "" : fam.id;
    editName = asCopy ? `${fam.name} (${t("paper_guide.copy_suffix")})` : fam.name;
    editShortName = asCopy ? `${fam.shortName} ${t("paper_guide.short_custom_suffix")}` : fam.shortName;
    editExamples = fam.examples;
    editWeightsText = fam.weightsGsm.join(", ");
    editDefaultWeight = fam.defaultWeightGsm;
    editIccKind = fam.iccKind;
    editIntent = fam.defaultIntent;
    editQualityProfile = fam.qualityProfile;
    editTacPct = fam.tacPct;
    editPureGray = fam.pureGrayDefault;
    editGlossy = fam.glossyMode;
    editForceBypass = fam.forceBypass;
    editAllowDuplex = fam.allowDuplex;
    editRisk = fam.risk;
    editTrayTip = fam.trayTip;
    editSummary = fam.summary;
    editorOpen = true;
    statusMsg = null;
  }

  async function submitCustomPaper() {
    const cleanName = editName.trim();
    if (!cleanName) return;

    const parsed = editWeightsText
      .split(/[,;\s]+/)
      .map((s) => Math.round(Number(s)))
      .filter((n) => Number.isFinite(n) && n >= 52 && n <= 300);

    const fallbackWeight = Math.max(52, Math.min(300, Math.round(Number(editDefaultWeight)) || 200));
    const weightsGsm =
      parsed.length > 0 ? Array.from(new Set(parsed)).sort((a, b) => a - b) : [fallbackWeight];
    const defaultWeightGsm = weightsGsm.includes(fallbackWeight) ? fallbackWeight : weightsGsm[0];

    const spec: PaperFamilySpec = {
      id: editId,
      name: cleanName,
      shortName: editShortName.trim() || cleanName,
      examples: editExamples.trim(),
      weightsGsm,
      defaultWeightGsm,
      iccKind: editIccKind,
      defaultIntent: editIntent,
      qualityProfile: editQualityProfile,
      tacPct: Math.max(200, Math.min(360, Math.round(Number(editTacPct)) || 280)),
      pureGrayDefault: editPureGray,
      glossyMode: editGlossy,
      forceBypass: editForceBypass,
      allowDuplex: editAllowDuplex,
      risk: editRisk,
      trayTip:
        editTrayTip.trim() ||
        (editForceBypass
          ? t("paper_guide.default_tray_bypass")
          : t("paper_guide.default_tray_drawers")),
      summary: editSummary.trim(),
      machineNotes: [],
      isCustom: true,
    };

    const ok = await onSaveCustomPaper(spec);
    if (ok) {
      editorOpen = false;
      statusMsg = t("paper_guide.saved_msg", { name: cleanName });
    }
  }

  async function handleDeletePaper(fam: PaperFamilySpec) {
    const ok = await onDeleteCustomPaper(fam.id);
    if (ok) statusMsg = t("paper_guide.deleted_msg", { name: fam.name });
  }

  async function handleImportOne(tpl: StarterPresetTemplate) {
    statusMsg = null;
    await onImportTemplate(tpl);
    statusMsg = t("paper_guide.preset_saved_msg", { label: tpl.label });
  }

  async function handleImportAll() {
    statusMsg = null;
    const count = await onImportAllTemplates();
    statusMsg =
      count > 0
        ? t("paper_guide.imported_count_msg", { count })
        : t("paper_guide.all_present_msg");
  }

  async function handleSaveAliasesClick() {
    statusMsg = null;
    const ok = await onSaveAliases(draftAliases);
    if (ok) statusMsg = t("paper_guide.aliases_saved_msg");
  }

  function handleKeydown(e: KeyboardEvent) {
    if (open && e.key === "Escape") onClose();
  }
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
  <div class="mc-root">
    <button
      type="button"
      class="mc-backdrop"
      aria-label={t("paper_guide.close_aria")}
      onclick={onClose}
    ></button>

    <div class="mc-dialog" role="dialog" aria-modal="true" aria-label={t("paper_guide.title")}>
      <header class="mc-head">
        <div class="mc-title-row">
          <strong>{t("paper_guide.title")}</strong>
          <div class="mc-tabs" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={tab === "guide"}
              class={["mc-tab", { active: tab === "guide" }]}
              onclick={() => (tab = "guide")}
            >
              {t("paper_guide.tab_papers", { count: allFamilies.length })}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === "presets"}
              class={["mc-tab", { active: tab === "presets" }]}
              onclick={() => (tab = "presets")}
            >
              {t("paper_guide.tab_presets", { count: STARTER_PRESET_TEMPLATES.length })}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === "aliases"}
              class={["mc-tab", { active: tab === "aliases" }]}
              onclick={() => (tab = "aliases")}
            >
              {t("paper_guide.tab_slots", { count: customSlots.length })}
            </button>
          </div>
        </div>
        <button type="button" class="mc-close" aria-label={t("common.close")} onclick={onClose}>✕</button>
      </header>

      {#if statusMsg}
        <div class="mc-status mono">{statusMsg}</div>
      {/if}

      <div class="mc-body">
        {#if tab === "guide"}
          <div class="mc-toolbar">
            <span class="muted small">{t("paper_guide.guide_intro")}</span>
            <button
              type="button"
              class="btn primary sm"
              onclick={() => (editorOpen ? (editorOpen = false) : openNewPaperEditor())}
            >
              {editorOpen ? t("paper_guide.close_editor") : t("paper_guide.new_paper_btn")}
            </button>
          </div>

          {#if editorOpen}
            <div class="mc-editor">
              <div class="mc-editor-grid">
                <label class="field">
                  <span>{t("paper_guide.field_name")}</span>
                  <input type="text" placeholder={t("paper_guide.field_name_ph")} bind:value={editName} />
                </label>
                <label class="field">
                  <span>{t("paper_guide.field_short_name")}</span>
                  <input type="text" placeholder={t("paper_guide.field_short_name_ph")} bind:value={editShortName} />
                </label>
                <label class="field">
                  <span>{t("paper_guide.field_weights")}</span>
                  <input type="text" placeholder="160, 230, 300" bind:value={editWeightsText} />
                </label>
                <label class="field">
                  <span>{t("paper_guide.field_default_weight")}</span>
                  <input type="number" min="52" max="300" bind:value={editDefaultWeight} />
                </label>
                <label class="field">
                  <span>{t("paper_guide.field_icc")}</span>
                  <select bind:value={editIccKind}>
                    <option value="coated">{t("paper_guide.icc_coated")}</option>
                    <option value="uncoated">{t("paper_guide.icc_uncoated")}</option>
                  </select>
                </label>
                <label class="field">
                  <span>{t("paper_guide.field_quality")}</span>
                  <select bind:value={editQualityProfile}>
                    <option value="photo">{t("paper_guide.qual_photo")}</option>
                    <option value="graphic">{t("paper_guide.qual_graphic")}</option>
                    <option value="document">{t("paper_guide.qual_document")}</option>
                  </select>
                </label>
                <label class="field">
                  <span>{t("paper_guide.field_intent")}</span>
                  <select bind:value={editIntent}>
                    <option value="perceptual">{t("paper_guide.intent_perceptual")}</option>
                    <option value="relative">{t("paper_guide.intent_relative")}</option>
                    <option value="saturation">{t("paper_guide.intent_saturation")}</option>
                    <option value="absolute">{t("paper_guide.intent_absolute")}</option>
                  </select>
                </label>
                <label class="field">
                  <span>{t("paper_guide.field_tac")}</span>
                  <input type="number" min="200" max="360" step="5" bind:value={editTacPct} />
                </label>
                <label class="field span-2">
                  <span>{t("paper_guide.field_tray_tip")}</span>
                  <input type="text" bind:value={editTrayTip} />
                </label>
                <label class="field span-2">
                  <span>{t("paper_guide.field_examples")}</span>
                  <input type="text" bind:value={editExamples} />
                </label>
              </div>

              <div class="mc-editor-checks">
                <label class="check-row"><input type="checkbox" bind:checked={editGlossy} /><span>{t("paper_guide.chk_glossy")}</span></label>
                <label class="check-row"><input type="checkbox" bind:checked={editForceBypass} /><span>{t("paper_guide.chk_bypass")}</span></label>
                <label class="check-row"><input type="checkbox" bind:checked={editAllowDuplex} /><span>{t("paper_guide.chk_duplex")}</span></label>
                <label class="check-row"><input type="checkbox" bind:checked={editPureGray} /><span>{t("paper_guide.chk_pure_gray")}</span></label>
                <label class="check-row">
                  <input
                    type="checkbox"
                    checked={editRisk === "caution"}
                    onchange={(e) => (editRisk = e.currentTarget.checked ? "caution" : "ok")}
                  />
                  <span>{t("paper_guide.chk_delicate")}</span>
                </label>
              </div>

              <div class="mc-editor-actions">
                <button type="button" class="btn secondary sm" onclick={() => (editorOpen = false)}>
                  {t("common.cancel")}
                </button>
                <button type="button" class="btn primary sm" disabled={busy || !editName.trim()} onclick={submitCustomPaper}>
                  {t("paper_guide.save_paper_btn")}
                </button>
              </div>
            </div>
          {/if}

          <div class="mc-table-wrap">
            <table class="mc-table">
              <thead>
                <tr>
                  <th>{t("paper_guide.col_media")}</th>
                  <th>{t("paper_guide.col_weights")}</th>
                  <th>{t("paper_guide.col_icc_tac")}</th>
                  <th>{t("paper_guide.col_feed")}</th>
                  <th class="col-act">{t("paper_guide.col_actions")}</th>
                </tr>
              </thead>
              <tbody>
                {#each allFamilies as fam (fam.id)}
                  <tr>
                    <td>
                      <div class="mc-cell-name">
                        <strong>{fam.name}</strong>
                        {#if fam.risk === "caution"}
                          <span class="mc-warn-mark" title={t("paper_guide.delicate_title")}>!</span>
                        {/if}
                      </div>
                      {#if fam.examples}
                        <div class="mc-cell-sub">{fam.examples}</div>
                      {/if}
                    </td>
                    <td class="mono">{fam.weightsGsm.join(" · ")} g</td>
                    <td class="mono">
                      {fam.iccKind === "coated" ? "FOGRA39" : "FOGRA29"} · {fam.tacPct}%{fam.glossyMode ? ` · ${t("paper_guide.glossy_abbr")}` : ""}
                    </td>
                    <td class="muted">
                      {fam.forceBypass ? t("paper_guide.feed_bypass") : t("paper_guide.feed_trays_bypass")}
                    </td>
                    <td class="col-act">
                      <div class="mc-row-actions">
                        <button
                          type="button"
                          class="btn primary sm"
                          onclick={() => {
                            onPickFamily(fam.id, fam.defaultWeightGsm);
                            onClose();
                          }}
                        >
                          {t("paper_guide.use_btn")}
                        </button>
                        {#if fam.isCustom}
                          <button type="button" class="link-btn" onclick={() => openEditFromFamily(fam, false)}>
                            {t("paper_guide.edit_btn")}
                          </button>
                          <button type="button" class="link-btn err-link" disabled={busy} onclick={() => handleDeletePaper(fam)}>
                            {t("common.delete")}
                          </button>
                        {:else}
                          <button type="button" class="link-btn" onclick={() => openEditFromFamily(fam, true)}>
                            {t("paper_guide.duplicate_btn")}
                          </button>
                        {/if}
                      </div>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>

          <details class="mc-ref-details">
            <summary>{t("paper_guide.ref_summary")}</summary>
            <div class="mc-table-wrap">
              <table class="mc-table">
                <thead>
                  <tr>
                    <th>{t("paper_guide.ref_col_class")}</th>
                    <th>{t("paper_guide.ref_col_weight")}</th>
                    <th>{t("paper_guide.ref_col_tray")}</th>
                    <th>{t("paper_guide.ref_col_duplex")}</th>
                    <th>{t("paper_guide.ref_col_fuser")}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each PPD_WEIGHT_CLASSES as cls}
                    <tr>
                      <td><strong>{cls.label}</strong></td>
                      <td class="mono">{cls.rangeGsm}</td>
                      <td>{cls.trayRule}</td>
                      <td class="mono">{cls.duplexAllowed ? t("paper_guide.yes") : t("paper_guide.no")}</td>
                      <td class="muted">{cls.fuserNote}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </details>

        {:else if tab === "presets"}
          <div class="mc-toolbar">
            <span class="muted small">
              {t("paper_guide.presets_intro_before")} <code class="mono">keyplate.toml</code>.
            </span>
            <button
              type="button"
              class="btn primary sm"
              disabled={busy || remainingTemplatesCount === 0}
              onclick={handleImportAll}
            >
              {remainingTemplatesCount === 0
                ? t("paper_guide.all_imported_btn")
                : t("paper_guide.import_missing_btn", { count: remainingTemplatesCount })}
            </button>
          </div>

          <div class="mc-table-wrap">
            <table class="mc-table">
              <thead>
                <tr>
                  <th>{t("paper_guide.col_preset")}</th>
                  <th>{t("paper_guide.col_category")}</th>
                  <th>{t("paper_guide.col_specs")}</th>
                  <th class="col-act">{t("paper_guide.col_action")}</th>
                </tr>
              </thead>
              <tbody>
                {#each STARTER_PRESET_TEMPLATES as tpl (tpl.id)}
                  <tr>
                    <td>
                      <strong>{tpl.label}</strong>
                      <div class="mc-cell-sub">{tpl.description}</div>
                    </td>
                    <td class="muted">{categoryLabel(tpl.category)}</td>
                    <td class="mono">
                      {tpl.paper.toUpperCase()} · {tpl.weightGsm}g · {tpl.duplex ? t("paper_guide.spec_duplex") : t("paper_guide.spec_simplex")} · {tpl.grayscale ? t("paper_guide.spec_bw") : t("paper_guide.spec_color")}
                    </td>
                    <td class="col-act">
                      <button
                        type="button"
                        class="btn secondary sm"
                        disabled={busy}
                        onclick={() => handleImportOne(tpl)}
                      >
                        {existingLabels.has(tpl.label) ? t("paper_guide.restore_btn") : t("paper_guide.import_btn")}
                      </button>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>

        {:else}
          <div class="mc-toolbar">
            <span class="muted small">
              {t("paper_guide.aliases_intro_before")} (<span class="mono">http://{printerIp}</span>).
            </span>
            {#if customSlots.length > 0}
              <button type="button" class="btn primary sm" disabled={busy} onclick={handleSaveAliasesClick}>
                {t("paper_guide.save_aliases_btn")}
              </button>
            {/if}
          </div>

          {#if customSlots.length === 0}
            <p class="muted small">{t("paper_guide.no_custom_slots")}</p>
          {:else}
            <div class="mc-alias-grid">
              {#each customSlots as slot (slot.keyword)}
                <label class="mc-alias-row">
                  <span class="mono">{slot.label}</span>
                  <input
                    type="text"
                    placeholder={t("paper_guide.alias_ph")}
                    value={draftAliases[slot.keyword] ?? ""}
                    oninput={(e) => {
                      draftAliases = {
                        ...draftAliases,
                        [slot.keyword]: e.currentTarget.value,
                      };
                    }}
                  />
                </label>
              {/each}
            </div>
          {/if}
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .mc-root {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: grid;
    place-items: center;
    padding: 18px;
  }

  .mc-backdrop {
    position: fixed;
    inset: 0;
    border: 0;
    background: rgba(15, 23, 42, 0.38);
    cursor: default;
  }

  .mc-dialog {
    position: relative;
    z-index: 1;
    width: min(940px, 100%);
    max-height: calc(100vh - 36px);
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    box-shadow: 0 20px 50px rgba(15, 23, 42, 0.24);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .mc-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
    background: var(--surface-alt);
    border-bottom: 1px solid var(--border);
  }

  .mc-title-row {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
    font-size: 0.9rem;
  }

  .mc-tabs {
    display: inline-flex;
    background: var(--border);
    padding: 2px;
    border-radius: 6px;
    gap: 2px;
  }

  .mc-tab {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 600;
    padding: 4px 10px;
    border-radius: 4px;
    cursor: pointer;
  }

  .mc-tab.active {
    background: var(--surface);
    color: var(--ink);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
  }

  .mc-close {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    width: 28px;
    height: 28px;
    border-radius: 6px;
    cursor: pointer;
    font-size: 0.85rem;
  }
  .mc-close:hover {
    background: var(--border);
    color: var(--text);
  }

  .mc-status {
    padding: 6px 14px;
    font-size: 0.74rem;
    background: #f0fdf4;
    color: #166534;
    border-bottom: 1px solid #bbf7d0;
  }

  .mc-body {
    padding: 14px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .mc-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .mc-table-wrap {
    overflow-x: auto;
    border: 1px solid var(--border);
    border-radius: 7px;
  }

  .mc-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.78rem;
  }

  .mc-table th {
    text-align: left;
    font-size: 0.68rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
    background: var(--surface-alt);
    padding: 7px 10px;
    border-bottom: 1px solid var(--border);
    white-space: nowrap;
  }

  .mc-table td {
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
    vertical-align: middle;
  }

  .mc-table tbody tr:last-child td {
    border-bottom: 0;
  }

  .mc-table tbody tr:hover {
    background: var(--surface-alt);
  }

  .mc-cell-name {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .mc-warn-mark {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 15px;
    height: 15px;
    border-radius: 999px;
    background: #fef3c7;
    color: #92400e;
    font-size: 0.68rem;
    font-weight: 800;
  }

  .mc-cell-sub {
    font-size: 0.72rem;
    color: var(--muted);
    margin-top: 2px;
  }

  .col-act {
    text-align: right;
    white-space: nowrap;
  }

  .mc-row-actions {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .err-link {
    color: #b91c1c;
  }

  .mc-editor {
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    background: var(--surface-alt);
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .mc-editor-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 9px;
  }

  .mc-editor-grid .span-2 {
    grid-column: span 2;
  }

  .mc-editor-checks {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
  }

  .mc-editor-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .mc-ref-details summary {
    cursor: pointer;
    font-size: 0.76rem;
    font-weight: 600;
    color: var(--muted);
    padding: 4px 0;
  }

  .mc-ref-details .mc-table-wrap {
    margin-top: 8px;
  }

  .mc-alias-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .mc-alias-row {
    display: grid;
    grid-template-columns: 120px minmax(0, 1fr);
    gap: 8px;
    align-items: center;
    font-size: 0.75rem;
  }

  .mc-alias-row input {
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    padding: 5px 8px;
    font-size: 0.8rem;
    background: var(--surface);
    color: var(--text);
  }

  @media (max-width: 720px) {
    .mc-editor-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .mc-alias-grid {
      grid-template-columns: 1fr;
    }
  }
</style>