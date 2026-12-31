<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import type { SupplyInfo } from "../lib/types";

  type UnitKind =
    | "drum"
    | "developer"
    | "waste"
    | "fuser"
    | "belt"
    | "roller"
    | "filter"
    | "generic";

  let { supply }: { supply: SupplyInfo } = $props();

  const channel = $derived.by(() => {
    const raw = `${supply.color ?? ""} ${supply.name}`.toLowerCase();
    if (raw.includes("cyan") || raw.includes("ciano")) {
      return { code: "C", label: t("toner.cyan"), color: "#0891b2" };
    }
    if (raw.includes("magenta")) {
      return { code: "M", label: t("toner.magenta"), color: "#be185d" };
    }
    if (raw.includes("yellow") || raw.includes("giallo")) {
      return { code: "Y", label: t("toner.yellow"), color: "#ca8a04" };
    }
    if (raw.includes("black") || raw.includes("nero")) {
      return { code: "K", label: t("toner.black"), color: "#1f2328" };
    }
    return null;
  });

  const meta = $derived.by((): { kind: UnitKind; title: string; role: string } => {
    const hay = `${supply.supply_type} ${supply.name}`.toLowerCase();

    if (hay.includes("waste") || hay.includes("recupero")) {
      return {
        kind: "waste",
        title: t("unit_card.waste_title"),
        role: t("unit_card.waste_role"),
      };
    }
    if (hay.includes("drum") || hay.includes("opc") || hay.includes("tamburo")) {
      return {
        kind: "drum",
        title: channel
          ? t("unit_card.drum_title_channel", { channel: channel.label })
          : t("unit_card.drum_title"),
        role: t("unit_card.drum_role"),
      };
    }
    if (hay.includes("developer") || hay.includes("svilupp")) {
      return {
        kind: "developer",
        title: channel
          ? t("unit_card.developer_title_channel", { channel: channel.label })
          : t("unit_card.developer_title"),
        role: t("unit_card.developer_role"),
      };
    }
    if (hay.includes("fus") || hay.includes("forno")) {
      return {
        kind: "fuser",
        title: t("unit_card.fuser_title"),
        role: t("unit_card.fuser_role"),
      };
    }
    if (hay.includes("belt") || hay.includes("cinghia")) {
      return {
        kind: "belt",
        title: t("unit_card.belt_title"),
        role: t("unit_card.belt_role"),
      };
    }
    if (hay.includes("transfer") && hay.includes("roller")) {
      return {
        kind: "roller",
        title: t("unit_card.roller_title"),
        role: t("unit_card.roller_role"),
      };
    }
    if (hay.includes("ozone") || hay.includes("filter") || hay.includes("filtro")) {
      return {
        kind: "filter",
        title: hay.includes("ozone")
          ? t("unit_card.ozone_filter_title")
          : t("unit_card.air_filter_title"),
        role: t("unit_card.filter_role"),
      };
    }
    return {
      kind: "generic",
      title: supply.name,
      role: t("unit_card.generic_role"),
    };
  });

  const pct = $derived(
    supply.percent != null ? Math.max(0, Math.min(100, supply.percent)) : null
  );

  const health = $derived.by((): "ok" | "warn" | "err" => {
    if (pct != null) {
      if (pct <= 12) return "err";
      if (pct <= 28) return "warn";
      return "ok";
    }
    const st = supply.status_label.toLowerCase();
    if (st.includes("pien") || st.includes("full") || st.includes("esaur") || st.includes("sostit")) {
      return "err";
    }
    if (st.includes("quasi") || st.includes("warn") || st.includes("bass")) {
      return "warn";
    }
    return "ok";
  });

  const readableStatus = $derived.by(() => {
    if (pct != null) {
      if (pct <= 12) return t("unit_card.status_replace_soon");
      if (pct <= 28) return t("unit_card.status_worn");
      return t("unit_card.status_optimal");
    }
    const st = supply.status_label.toLowerCase();
    if (st.includes("ok")) return t("unit_card.status_normal");
    return supply.status_label;
  });

  const accentColor = $derived(channel?.color ?? "#1f2937");
</script>

<article
  class={["unit-cell", health]}
  style:--unit-accent={accentColor}
  title={`${meta.title} — ${meta.role}`}
>
  <div class="unit-top">
    <div class="unit-svg-box" aria-hidden="true">
      {#if meta.kind === "drum"}
        <svg viewBox="0 0 88 54" fill="none">
          <rect x="3" y="21" width="7" height="12" rx="2" fill="#52525b" />
          <rect x="78" y="21" width="7" height="12" rx="2" fill="#52525b" />
          <rect x="10" y="12" width="7" height="30" rx="2.5" fill="#27272a" />
          <rect x="71" y="12" width="7" height="30" rx="2.5" fill="#27272a" />
          <rect x="17" y="11" width="54" height="32" rx="4" fill="#0f766e" fill-opacity="0.82" />
          <rect x="17" y="15" width="54" height="7" fill="#99f6e4" fill-opacity="0.34" />
          <rect x="17" y="34" width="54" height="9" fill="#042f2e" fill-opacity="0.32" />
          <rect x="17" y="11" width="6" height="32" fill={accentColor} />
          <rect x="65" y="11" width="6" height="32" fill={accentColor} />
          <rect x="17" y="11" width="54" height="32" rx="4" stroke="#18181b" stroke-opacity="0.2" />
        </svg>
      {:else if meta.kind === "developer"}
        <svg viewBox="0 0 88 54" fill="none">
          <rect x="8" y="10" width="72" height="34" rx="6" fill="#27272a" />
          <rect x="12" y="14" width="64" height="11" rx="3" fill="#3f3f46" />
          <rect x="14" y="17" width="44" height="5" rx="2.5" fill={accentColor} />
          <rect x="12" y="29" width="64" height="10" rx="4" fill="#a1a1aa" />
          <rect x="12" y="31" width="64" height="2.5" fill="#f4f4f5" fill-opacity="0.65" />
          <circle cx="69" cy="19.5" r="4" fill="#d4d4d8" stroke="#18181b" stroke-width="1.2" />
          <circle cx="69" cy="19.5" r="1.5" fill="#27272a" />
        </svg>
      {:else if meta.kind === "fuser"}
        <svg viewBox="0 0 88 54" fill="none">
          <rect x="8" y="8" width="72" height="38" rx="6" fill="#e7e5e0" stroke="#b8b3a8" stroke-width="1.3" />
          <rect x="15" y="13" width="58" height="12" rx="6" fill="#c2410c" />
          <rect x="19" y="15.5" width="50" height="3" rx="1.5" fill="#fdba74" fill-opacity="0.65" />
          <rect x="15" y="29" width="58" height="12" rx="6" fill="#3f3f46" />
          <rect x="19" y="31.5" width="50" height="2.5" rx="1.2" fill="#a1a1aa" fill-opacity="0.5" />
          <path d="M32 6 C33 4, 31 3, 32 1" stroke="#ea580c" stroke-width="1.4" stroke-linecap="round" />
          <path d="M44 6 C45 4, 43 3, 44 1" stroke="#ea580c" stroke-width="1.4" stroke-linecap="round" />
          <path d="M56 6 C57 4, 55 3, 56 1" stroke="#ea580c" stroke-width="1.4" stroke-linecap="round" />
        </svg>
      {:else if meta.kind === "belt"}
        <svg viewBox="0 0 88 54" fill="none">
          <rect x="24" y="6" width="8" height="3.5" rx="1.5" fill="#0891b2" />
          <rect x="35" y="6" width="8" height="3.5" rx="1.5" fill="#be185d" />
          <rect x="46" y="6" width="8" height="3.5" rx="1.5" fill="#ca8a04" />
          <rect x="57" y="6" width="8" height="3.5" rx="1.5" fill="#18181b" />
          <rect x="9" y="14" width="70" height="28" rx="14" fill="#23252a" stroke="#52525b" stroke-width="2.2" />
          <rect x="18" y="21" width="52" height="14" rx="7" fill="#f5f4f0" />
          <circle cx="22" cy="28" r="6" fill="#a1a1aa" stroke="#3f3f46" stroke-width="1.4" />
          <circle cx="66" cy="28" r="6" fill="#a1a1aa" stroke="#3f3f46" stroke-width="1.4" />
          <circle cx="22" cy="28" r="2" fill="#27272a" />
          <circle cx="66" cy="28" r="2" fill="#27272a" />
        </svg>
      {:else if meta.kind === "waste"}
        <svg viewBox="0 0 88 54" fill="none">
          <rect x="20" y="6" width="14" height="7" rx="2" fill="#3f3f46" />
          <rect x="54" y="6" width="14" height="7" rx="2" fill="#3f3f46" />
          <rect x="12" y="13" width="64" height="34" rx="6" fill="#efede8" stroke="#a8a298" stroke-width="1.4" />
          <rect
            x="14"
            y={health === "err" ? 19 : health === "warn" ? 29 : 36}
            width="60"
            height={health === "err" ? 26 : health === "warn" ? 16 : 9}
            rx="4"
            fill={health === "err" ? "#991b1b" : "#3f3f46"}
            fill-opacity="0.72"
          />
          <rect x="24" y="19" width="40" height="22" rx="3" stroke="#71717a" stroke-dasharray="3 2" stroke-width="1" />
        </svg>
      {:else if meta.kind === "roller"}
        <svg viewBox="0 0 88 54" fill="none">
          <rect x="6" y="24" width="76" height="6" rx="3" fill="#a1a1aa" />
          <rect x="16" y="16" width="56" height="22" rx="9" fill="#3f3f46" />
          <rect x="18" y="19" width="52" height="5" rx="2.5" fill="#71717a" fill-opacity="0.6" />
          <rect x="11" y="19" width="5" height="16" rx="2" fill="#d4d4d8" stroke="#71717a" />
          <rect x="72" y="19" width="5" height="16" rx="2" fill="#d4d4d8" stroke="#71717a" />
        </svg>
      {:else if meta.kind === "filter"}
        <svg viewBox="0 0 88 54" fill="none">
          <rect x="14" y="9" width="60" height="36" rx="5" fill="#e7e5e0" stroke="#a8a298" stroke-width="1.4" />
          <line x1="24" y1="13" x2="24" y2="41" stroke="#71717a" stroke-width="2" />
          <line x1="34" y1="13" x2="34" y2="41" stroke="#71717a" stroke-width="2" />
          <line x1="44" y1="13" x2="44" y2="41" stroke="#71717a" stroke-width="2" />
          <line x1="54" y1="13" x2="54" y2="41" stroke="#71717a" stroke-width="2" />
          <line x1="64" y1="13" x2="64" y2="41" stroke="#71717a" stroke-width="2" />
        </svg>
      {:else}
        <svg viewBox="0 0 88 54" fill="none">
          <rect x="16" y="10" width="56" height="34" rx="6" fill="#e7e5e0" stroke="#a8a298" stroke-width="1.4" />
          <circle cx="44" cy="27" r="9" stroke="#3f3f46" stroke-width="2.5" />
          <circle cx="44" cy="27" r="3" fill="#3f3f46" />
        </svg>
      {/if}
    </div>

    <div class="unit-meta">
      <div class="unit-title-row">
        {#if channel}
          <span class="unit-code mono" style:background={channel.color}>{channel.code}</span>
        {/if}
        <strong class="unit-name">{meta.title}</strong>
      </div>
      <span class={["unit-status", health]}>{readableStatus}</span>
    </div>

    {#if pct != null}
      <span class="unit-pct mono">{pct}%</span>
    {:else}
      <span class={["unit-tag", health]}>{readableStatus}</span>
    {/if}
  </div>

  {#if pct != null}
    <div class="unit-track">
      <div class={["unit-fill", health]} style:width={`${pct}%`}></div>
    </div>
  {/if}
</article>

<style>
  .unit-cell {
    border: 1px solid var(--border);
    border-radius: 7px;
    background: var(--surface-alt);
    padding: 9px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }

  .unit-cell.warn {
    border-color: #f3d796;
    background: #fffdf4;
  }

  .unit-cell.err {
    border-color: #fecaca;
    background: #fef2f2;
  }

  .unit-top {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
  }

  .unit-svg-box {
    width: 52px;
    height: 34px;
    flex-shrink: 0;
    border-radius: 5px;
    background: var(--surface);
    border: 1px solid var(--border);
    padding: 2px 3px;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .unit-svg-box svg {
    width: 100%;
    height: 100%;
    display: block;
  }

  .unit-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .unit-title-row {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }

  .unit-code {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    border-radius: 4px;
    color: #ffffff;
    font-size: 0.67rem;
    font-weight: 800;
    flex-shrink: 0;
  }

  .unit-name {
    font-size: 0.79rem;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .unit-status {
    font-size: 0.7rem;
    color: var(--muted);
  }
  .unit-status.warn {
    color: #92400e;
    font-weight: 600;
  }
  .unit-status.err {
    color: #991b1b;
    font-weight: 600;
  }

  .unit-pct {
    font-size: 0.92rem;
    font-weight: 700;
    color: var(--text);
    flex-shrink: 0;
  }

  .unit-tag {
    font-size: 0.68rem;
    font-weight: 700;
    padding: 2px 6px;
    border-radius: 4px;
    border: 1px solid #bbf7d0;
    background: #f0fdf4;
    color: #166534;
    flex-shrink: 0;
  }
  .unit-tag.warn {
    border-color: #f3d796;
    background: #fffbeb;
    color: #92400e;
  }
  .unit-tag.err {
    border-color: #fecaca;
    background: #fef2f2;
    color: #991b1b;
  }

  .unit-track {
    height: 5px;
    border-radius: 999px;
    background: var(--border);
    overflow: hidden;
  }

  .unit-fill {
    height: 100%;
    border-radius: 999px;
    background: var(--unit-accent);
  }
  .unit-fill.warn {
    background: #d97706;
  }
  .unit-fill.err {
    background: #dc2626;
  }
</style>