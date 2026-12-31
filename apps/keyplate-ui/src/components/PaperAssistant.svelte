<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import {
    buildPaperSetup,
    getPaperFamily,
    isCustomMediaSlot,
    type PaperFamilyId,
    type PaperFamilySpec,
  } from "../lib/paperCatalog";
  import type { IccProfileInfo, PpdSummaryDto } from "../lib/printTypes";

  export interface PaperAssistantSelection {
    familyId: PaperFamilyId;
    weightGsm: number;
    duplex: boolean;
    grayscale: boolean;
    customSlotKeyword: string;
  }

  let {
    enabled,
    compact = false,
    basicMode = false,
    familyId,
    weightGsm,
    duplex,
    grayscale,
    customSlotKeyword,
    isModified,
    allFamilies,
    ppdSummary,
    iccProfiles,
    mediaAliases,
    busy,
    onToggleEnabled,
    onChangeSelection,
    onReapply,
    onOpenGuide,
  }: {
    enabled: boolean;
    compact?: boolean;
    basicMode?: boolean;
    familyId: PaperFamilyId;
    weightGsm: number;
    duplex: boolean;
    grayscale: boolean;
    customSlotKeyword: string;
    isModified: boolean;
    allFamilies: PaperFamilySpec[];
    ppdSummary: PpdSummaryDto | null;
    iccProfiles: IccProfileInfo[];
    mediaAliases: Record<string, string>;
    busy: boolean;
    onToggleEnabled: (next: boolean) => void;
    onChangeSelection: (next: PaperAssistantSelection) => void;
    onReapply: () => void;
    onOpenGuide: (tab: "guide" | "presets" | "aliases") => void;
  } = $props();

  const standardFamilies = $derived(allFamilies.filter((f) => !f.isCustom));
  const customFamilies = $derived(allFamilies.filter((f) => f.isCustom));
  const activeFamily = $derived(getPaperFamily(familyId, allFamilies));

  const weightOptions = $derived(
    activeFamily.weightsGsm.includes(weightGsm)
      ? activeFamily.weightsGsm
      : [...activeFamily.weightsGsm, weightGsm].sort((a, b) => a - b)
  );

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

  const resolved = $derived(
    buildPaperSetup({
      familyId,
      weightGsm,
      duplex,
      grayscale,
      customSlotKeyword: customSlotKeyword || undefined,
      ppdSummary,
      iccProfiles,
      mediaAliases,
      families: allFamilies,
    })
  );

  const canDuplex = $derived(activeFamily.allowDuplex && resolved.weightClass.duplexAllowed);

  function emit(patch: Partial<PaperAssistantSelection>) {
    onChangeSelection({
      familyId,
      weightGsm,
      duplex,
      grayscale,
      customSlotKeyword,
      ...patch,
    });
  }

  function handleFamilyChange(nextId: PaperFamilyId) {
    const fam = getPaperFamily(nextId, allFamilies);
    emit({
      familyId: nextId,
      weightGsm: fam.defaultWeightGsm,
      duplex: fam.allowDuplex ? duplex : false,
    });
  }

  function handleWeightChange(nextGsm: number) {
    emit({
      weightGsm: nextGsm,
      duplex: nextGsm >= 257 || nextGsm < 60 ? false : duplex,
    });
  }
</script>

<div class="pa-root">
  <div class="pa-head">
    {#if basicMode}
      <span class="sec-label">{t("paper_assist.title")}</span>
    {:else}
      <label class="pa-toggle">
        <input
          type="checkbox"
          checked={enabled}
          onchange={(e) => onToggleEnabled(e.currentTarget.checked)}
        />
        <span class="sec-label">{t("paper_assist.title")}</span>
        {#if enabled && isModified}
          <span class="pa-mod mono">{t("paper_assist.modified_tag")}</span>
        {/if}
      </label>

      <div class="pa-links">
        {#if enabled && isModified}
          <button type="button" class="link-btn" disabled={busy} onclick={onReapply}>
            {t("paper_assist.reset_btn")}
          </button>
        {/if}
        <button type="button" class="link-btn" onclick={() => onOpenGuide("guide")}>
          {t("paper_assist.catalog_btn")}
        </button>
      </div>
    {/if}
  </div>

  {#if enabled || basicMode}
    <div class="form-grid">
      <label class="field">
        <span>{t("paper_assist.type_label")}</span>
        <select
          value={familyId}
          onchange={(e) => handleFamilyChange(e.currentTarget.value)}
        >
          <optgroup label={t("paper_assist.group_standard")}>
            {#each standardFamilies as fam}
              <option value={fam.id}>{fam.name}</option>
            {/each}
          </optgroup>
          {#if customFamilies.length > 0}
            <optgroup label={t("paper_assist.group_custom")}>
              {#each customFamilies as fam}
                <option value={fam.id}>{fam.name}</option>
              {/each}
            </optgroup>
          {/if}
        </select>
      </label>

      <label class="field">
        <span>{t("paper_assist.weight_label")}</span>
        <select
          value={weightGsm}
          onchange={(e) => handleWeightChange(Number(e.currentTarget.value))}
        >
          {#each weightOptions as g}
            <option value={g}>{g} g/m²</option>
          {/each}
        </select>
      </label>
    </div>

    {#if !compact && !basicMode && customSlots.length > 0}
      <label class="field">
        <span>{t("paper_assist.slot_label")}</span>
        <select
          value={customSlotKeyword}
          onchange={(e) => emit({ customSlotKeyword: e.currentTarget.value })}
        >
          <option value="">
            {t("paper_assist.slot_auto", {
              label: resolved.weightClass.label,
              range: resolved.weightClass.rangeGsm,
            })}
          </option>
          {#each customSlots as slot}
            <option value={slot.keyword}>
              {mediaAliases[slot.keyword]
                ? `${mediaAliases[slot.keyword]} [${slot.label}]`
                : slot.label}
            </option>
          {/each}
        </select>
      </label>
    {/if}

    <div class="pa-checks">
      <label class={["check-row", { disabled: !canDuplex }]}>
        <input
          type="checkbox"
          disabled={!canDuplex}
          checked={duplex && canDuplex}
          onchange={(e) => emit({ duplex: e.currentTarget.checked })}
        />
        <span>{t("paper_assist.duplex_label")}</span>
      </label>

      <label class="check-row">
        <input
          type="checkbox"
          checked={grayscale}
          onchange={(e) => emit({ grayscale: e.currentTarget.checked })}
        />
        <span>{t("paper_assist.grayscale_label")}</span>
      </label>
    </div>

    {#if !compact && !basicMode}
      <div class="pa-meta mono">
        {resolved.weightClass.label} · {activeFamily.iccKind === "coated" ? "FOGRA39" : "FOGRA29"} · TAC {activeFamily.tacPct}%
      </div>
    {/if}

    {#if resolved.warnings.length > 0}
      <div class="pa-warn">
        {#each resolved.warnings as w}
          <div>{w}</div>
        {/each}
      </div>
    {/if}
  {:else}
    <div class="pa-manual muted">{t("paper_assist.manual_notice")}</div>
  {/if}
</div>

<style>
  .pa-root {
    display: flex;
    flex-direction: column;
    gap: 9px;
    padding: 12px 14px;
  }

  .pa-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .pa-toggle {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
  }

  .pa-toggle input {
    accent-color: var(--ink);
  }

  .pa-mod {
    font-size: 0.68rem;
    color: #b45309;
    font-weight: 600;
  }

  .pa-links {
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }

  .pa-checks {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
    padding-top: 1px;
  }

  .pa-checks .disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .pa-meta {
    font-size: 0.72rem;
    color: var(--muted);
    padding-top: 2px;
  }

  .pa-warn {
    font-size: 0.74rem;
    line-height: 1.38;
    color: #92400e;
    border-left: 2px solid #d97706;
    padding: 3px 0 3px 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .pa-manual {
    font-size: 0.75rem;
    line-height: 1.4;
  }
</style>