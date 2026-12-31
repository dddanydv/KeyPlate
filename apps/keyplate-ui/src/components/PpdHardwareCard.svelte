<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { formatMediaChoiceLabel } from "../lib/paperCatalog";
  import {
    ACCESSORY_CATALOG,
    PPD_UNIFIED_GROUPS,
    classifyPpdOption,
    getPpdHelp,
    matchUnifiedGroup,
    requiredAccessoryForOption,
    type PpdHelpEntry,
    type UnifiedPpdGroup,
  } from "../lib/ppdGuide";
  import type {
    AccessoryKey,
    InstalledAccessories,
    PpdConflictDto,
    PpdOptionDto,
    PpdSummaryDto,
  } from "../lib/printTypes";

  let {
    printerName,
    ppdSummary,
    ppdOptions,
    mediaAliases,
    accessories,
    accessoriesBusy,
    conflicts,
    forceConstraints = $bindable(),
    onChangePpdOptions,
    onToggleAccessory,
  }: {
    printerName: string;
    ppdSummary: PpdSummaryDto | null;
    ppdOptions: Record<string, string>;
    mediaAliases: Record<string, string>;
    accessories: InstalledAccessories;
    accessoriesBusy: boolean;
    conflicts: PpdConflictDto[];
    forceConstraints: boolean;
    onChangePpdOptions: (next: Record<string, string>) => void;
    onToggleAccessory: (key: AccessoryKey, enabled: boolean, lockedKeywords: string[]) => void;
  } = $props();

  let activeHelp = $state<PpdHelpEntry | null>(null);

  const allOpts = $derived(ppdSummary?.options ?? []);

  const coreOpts = $derived(allOpts.filter((o) => classifyPpdOption(o, accessories) === "core"));
  const qualityOpts = $derived(
    allOpts.filter((o) => classifyPpdOption(o, accessories) === "quality")
  );
  const unlockedAddonOpts = $derived(
    allOpts.filter((o) => classifyPpdOption(o, accessories) === "addon_unlocked")
  );
  const lockedAddonCount = $derived(
    allOpts.filter((o) => classifyPpdOption(o, accessories) === "addon_locked").length
  );
  const rareOpts = $derived(allOpts.filter((o) => classifyPpdOption(o, accessories) === "rare"));

  const unifiedEntries = $derived.by(() => {
    const out: { group: UnifiedPpdGroup; members: PpdOptionDto[] }[] = [];
    for (const g of PPD_UNIFIED_GROUPS) {
      const members = allOpts.filter((o) => matchUnifiedGroup(o)?.id === g.id);
      if (members.length > 0) {
        out.push({ group: g, members });
      }
    }
    return out;
  });

  const unifiedMembersFlat = $derived(unifiedEntries.flatMap((e) => e.members));

  const installedCount = $derived(
    ACCESSORY_CATALOG.filter((a) => accessories[a.key]).length
  );

  function setSingleOption(keyword: string, value: string) {
    const next = { ...ppdOptions };
    if (!value) {
      delete next[keyword];
    } else {
      next[keyword] = value;
    }
    onChangePpdOptions(next);
  }

  function getUnifiedValue(members: PpdOptionDto[]): string {
    if (members.length === 0) return "";
    const values = members.map((m) => ppdOptions[m.keyword] ?? "");
    const first = values[0];
    if (values.every((v) => v === first)) return first;

    const firstChoice = members[0].choices.find((c) => c.keyword === first);
    if (firstChoice) {
      const targetLabel = firstChoice.label.toLowerCase().trim();
      const sameLabel = members.every((m, idx) => {
        const ch = m.choices.find((c) => c.keyword === values[idx]);
        return ch && ch.label.toLowerCase().trim() === targetLabel;
      });
      if (sameLabel) return first;
    }
    return "__mixed__";
  }

  function setUnifiedValue(members: PpdOptionDto[], value: string) {
    if (value === "__mixed__") return;
    const next = { ...ppdOptions };
    if (!value) {
      for (const m of members) {
        delete next[m.keyword];
      }
      onChangePpdOptions(next);
      return;
    }

    const refChoice = members[0].choices.find((c) => c.keyword === value);
    const refLabel = refChoice?.label.toLowerCase().trim() ?? "";

    for (const m of members) {
      const exact = m.choices.find((c) => c.keyword === value);
      if (exact) {
        next[m.keyword] = exact.keyword;
        continue;
      }
      if (refLabel) {
        const byLabel = m.choices.find((c) => c.label.toLowerCase().trim() === refLabel);
        if (byLabel) {
          next[m.keyword] = byLabel.keyword;
        }
      }
    }
    onChangePpdOptions(next);
  }

  function formatChoice(opt: PpdOptionDto, chKeyword: string, chLabel: string): string {
    const raw = chLabel || chKeyword;
    const isMedia =
      opt.keyword.toLowerCase().includes("mediatype") ||
      opt.label.toLowerCase().includes("tipo di carta");
    return isMedia ? formatMediaChoiceLabel(chKeyword, raw, mediaAliases) : raw;
  }

  function handleAccessoryCheck(key: AccessoryKey, enabled: boolean) {
    const lockedKeywords = enabled
      ? []
      : allOpts.filter((o) => requiredAccessoryForOption(o) === key).map((o) => o.keyword);
    onToggleAccessory(key, enabled, lockedKeywords);
  }

  function handleKeydown(e: KeyboardEvent) {
    if (activeHelp && e.key === "Escape") {
      activeHelp = null;
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

{#if ppdSummary && allOpts.length > 0}
  <div class="card ctrl-section">
    <div class="ctrl-head">
      <strong>{t("ppd_card.title")}</strong>
      <span class="muted mono small">{printerName}</span>
    </div>

    <div class="form-grid">
      {#each coreOpts as opt}
        <div class="field">
          <div class="field-head">
            <span>{opt.label || opt.keyword}</span>
            <button
              type="button"
              class="info-btn"
              title={t("ppd_card.info_about", { label: opt.label || opt.keyword })}
              onclick={() => (activeHelp = getPpdHelp(opt))}
            >
              i
            </button>
          </div>
          <select
            aria-label={opt.label || opt.keyword}
            value={ppdOptions[opt.keyword] ?? ""}
            onchange={(e) => setSingleOption(opt.keyword, e.currentTarget.value)}
          >
            <option value="">
              {t("ppd_card.default_choice", {
                choice: opt.default_choice ?? t("ppd_card.printer_fallback"),
              })}
            </option>
            {#each opt.choices as ch}
              <option value={ch.keyword}>{formatChoice(opt, ch.keyword, ch.label)}</option>
            {/each}
          </select>
        </div>
      {/each}
    </div>

    {#if qualityOpts.length > 0 || unifiedEntries.length > 0}
      <div class="ppd-subhead">{t("ppd_card.quality_subhead")}</div>
      <div class="form-grid">
        {#each qualityOpts as opt}
          <div class="field">
            <div class="field-head">
              <span>{opt.label || opt.keyword}</span>
              <button
                type="button"
                class="info-btn"
                title={t("ppd_card.info_about", { label: opt.label || opt.keyword })}
                onclick={() => (activeHelp = getPpdHelp(opt))}
              >
                i
              </button>
            </div>
            <select
              aria-label={opt.label || opt.keyword}
              value={ppdOptions[opt.keyword] ?? ""}
              onchange={(e) => setSingleOption(opt.keyword, e.currentTarget.value)}
            >
              <option value="">
                {t("ppd_card.default_choice", { choice: opt.default_choice ?? "-" })}
              </option>
              {#each opt.choices as ch}
                <option value={ch.keyword}>{ch.label || ch.keyword}</option>
              {/each}
            </select>
          </div>
        {/each}

        {#each unifiedEntries as entry}
          <div class="field">
            <div class="field-head">
              <span>{entry.group.label}</span>
              <button
                type="button"
                class="info-btn"
                title={t("ppd_card.info_about", { label: entry.group.label })}
                onclick={() => (activeHelp = entry.group.help)}
              >
                i
              </button>
            </div>
            <select
              aria-label={entry.group.label}
              value={getUnifiedValue(entry.members)}
              onchange={(e) => setUnifiedValue(entry.members, e.currentTarget.value)}
            >
              {#if getUnifiedValue(entry.members) === "__mixed__"}
                <option value="__mixed__" disabled>{t("ppd_card.mixed_value")}</option>
              {/if}
              <option value="">
                {t("ppd_card.default_choice", {
                  choice: entry.members[0].default_choice ?? t("common.auto"),
                })}
              </option>
              {#each entry.members[0].choices as ch}
                <option value={ch.keyword}>{ch.label || ch.keyword}</option>
              {/each}
            </select>
          </div>
        {/each}
      </div>

      {#if unifiedMembersFlat.length > 0}
        <details class="ppd-extra">
          <summary>{t("ppd_card.separate_tuning", { count: unifiedMembersFlat.length })}</summary>
          <div class="form-grid extra-grid">
            {#each unifiedMembersFlat as opt}
              <div class="field">
                <div class="field-head">
                  <span>{opt.label || opt.keyword}</span>
                  <button
                    type="button"
                    class="info-btn"
                    title={t("ppd_card.info_about", { label: opt.label || opt.keyword })}
                    onclick={() => (activeHelp = getPpdHelp(opt))}
                  >
                    i
                  </button>
                </div>
                <select
                  aria-label={opt.label || opt.keyword}
                  value={ppdOptions[opt.keyword] ?? ""}
                  onchange={(e) => setSingleOption(opt.keyword, e.currentTarget.value)}
                >
                  <option value="">
                    {t("ppd_card.default_choice", { choice: opt.default_choice ?? "-" })}
                  </option>
                  {#each opt.choices as ch}
                    <option value={ch.keyword}>{ch.label || ch.keyword}</option>
                  {/each}
                </select>
              </div>
            {/each}
          </div>
        </details>
      {/if}
    {/if}

    {#if unlockedAddonOpts.length > 0}
      <div class="ppd-subhead">{t("ppd_card.addons_subhead")}</div>
      <div class="form-grid">
        {#each unlockedAddonOpts as opt}
          <div class="field">
            <div class="field-head">
              <span>{opt.label || opt.keyword}</span>
              <button
                type="button"
                class="info-btn"
                title={t("ppd_card.info_about", { label: opt.label || opt.keyword })}
                onclick={() => (activeHelp = getPpdHelp(opt))}
              >
                i
              </button>
            </div>
            <select
              aria-label={opt.label || opt.keyword}
              value={ppdOptions[opt.keyword] ?? ""}
              onchange={(e) => setSingleOption(opt.keyword, e.currentTarget.value)}
            >
              <option value="">
                {t("ppd_card.default_choice", { choice: opt.default_choice ?? "-" })}
              </option>
              {#each opt.choices as ch}
                <option value={ch.keyword}>{ch.label || ch.keyword}</option>
              {/each}
            </select>
          </div>
        {/each}
      </div>
    {/if}

    {#if rareOpts.length > 0}
      <details class="ppd-extra">
        <summary>{t("ppd_card.advanced_ps", { count: rareOpts.length })}</summary>
        <div class="form-grid extra-grid">
          {#each rareOpts as opt}
            <div class="field">
              <div class="field-head">
                <span>{opt.label || opt.keyword}</span>
                <button
                  type="button"
                  class="info-btn"
                  title={t("ppd_card.info_about", { label: opt.label || opt.keyword })}
                  onclick={() => (activeHelp = getPpdHelp(opt))}
                >
                  i
                </button>
              </div>
              <select
                aria-label={opt.label || opt.keyword}
                value={ppdOptions[opt.keyword] ?? ""}
                onchange={(e) => setSingleOption(opt.keyword, e.currentTarget.value)}
              >
                <option value="">
                  {t("ppd_card.default_choice", { choice: opt.default_choice ?? "-" })}
                </option>
                {#each opt.choices as ch}
                  <option value={ch.keyword}>{ch.label || ch.keyword}</option>
                {/each}
              </select>
            </div>
          {/each}
        </div>
      </details>
    {/if}

    {#if conflicts.length > 0}
      <div class="alert-box err conflict-box">
        <strong>{t("ppd_card.conflicts_title", { count: conflicts.length })}</strong>
        <ul>
          {#each conflicts as c}
            <li class="mono">
              {t("ppd_card.conflict_line", {
                opt1: c.option1,
                val1: c.value1,
                opt2: c.option2,
                val2: c.value2,
              })}
            </li>
          {/each}
        </ul>
        <label class="check-row">
          <input type="checkbox" bind:checked={forceConstraints} />
          <span>{t("ppd_card.force_constraints")}</span>
        </label>
      </div>
    {/if}
  </div>

  <div class="card ctrl-section">
    <details class="ppd-extra">
      <summary class="acc-summary">
        <strong>{t("ppd_card.accessories_title")}</strong>
        <span class="muted mono small">
          {installedCount === 0
            ? t("ppd_card.accessories_none")
            : t("ppd_card.accessories_active", { count: installedCount })}
          {#if lockedAddonCount > 0}
            · {t("ppd_card.accessories_hidden", { count: lockedAddonCount })}
          {/if}
        </span>
      </summary>
      <p class="small muted acc-intro">
        {t("ppd_card.accessories_intro_before", { printer: printerName })}
        <code class="mono">keyplate.toml</code>.
      </p>
      <div class="acc-grid">
        {#each ACCESSORY_CATALOG as acc}
          <label class="acc-item">
            <input
              type="checkbox"
              disabled={accessoriesBusy}
              checked={accessories[acc.key]}
              onchange={(e) => handleAccessoryCheck(acc.key, e.currentTarget.checked)}
            />
            <div>
              <div class="acc-name">{acc.label}</div>
              <div class="acc-desc">{acc.description}</div>
            </div>
          </label>
        {/each}
      </div>
    </details>
  </div>
{/if}

{#if activeHelp}
  <div class="modal-root">
    <button
      type="button"
      class="modal-backdrop"
      aria-label={t("ppd_card.close_help_aria")}
      onclick={() => (activeHelp = null)}
    ></button>
    <div class="help-dialog card" role="dialog" aria-modal="true" aria-label={activeHelp.title}>
      <div class="help-head">
        <strong>{activeHelp.title}</strong>
        <button type="button" class="btn secondary sm" onclick={() => (activeHelp = null)}>
          {t("common.close")}
        </button>
      </div>
      <div class="help-section">
        <div class="help-label">{t("ppd_card.help_what")}</div>
        <p>{activeHelp.what}</p>
      </div>
      {#if activeHelp.details}
        <div class="help-section">
          <div class="help-label">{t("ppd_card.help_details")}</div>
          <p>{activeHelp.details}</p>
        </div>
      {/if}
      <div class="help-section tip">
        <div class="help-label">{t("ppd_card.help_tip", { printer: printerName })}</div>
        <p>{activeHelp.tip}</p>
      </div>
    </div>
  </div>
{/if}