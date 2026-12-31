<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import type { SupplyInfo } from "../lib/types";

  let { supply, compact = false }: { supply: SupplyInfo; compact?: boolean } = $props();

  const channel = $derived.by(() => {
    const raw = (supply.color ?? supply.name).toLowerCase();
    if (raw.includes("cyan")) {
      return { code: "C", name: t("toner.cyan"), main: "#0891b2", deep: "#0e7490", light: "#67e8f9" };
    }
    if (raw.includes("magenta")) {
      return { code: "M", name: t("toner.magenta"), main: "#be185d", deep: "#9d174d", light: "#f472b6" };
    }
    if (raw.includes("yellow")) {
      return { code: "Y", name: t("toner.yellow"), main: "#ca8a04", deep: "#a16207", light: "#fde047" };
    }
    return { code: "K", name: t("toner.black"), main: "#1f2328", deep: "#0b0d10", light: "#6b7280" };
  });

  const pct = $derived(Math.max(0, Math.min(100, supply.percent ?? 0)));
  const isLow = $derived(supply.percent != null && pct <= 20);
  const isWarning = $derived(supply.percent != null && pct > 20 && pct <= 30);

  const tubeTop = 34;
  const tubeHeight = 88;
  const fillHeight = $derived((pct / 100) * tubeHeight);
  const fillY = $derived(tubeTop + (tubeHeight - fillHeight));

  const statusText = $derived.by(() => {
    if (supply.percent == null) return supply.status_label;
    if (pct <= 15) return t("toner.status_replace");
    if (pct <= 30) return t("toner.status_low");
    return t("common.ok");
  });
</script>

<article
  class={[compact ? "toner-mini" : "toner-card", { low: isLow, warn: isWarning }]}
  style:--toner-color={channel.main}
  style:--toner-light={channel.light}
  title={`${channel.name}: ${supply.percent != null ? `${pct}%` : supply.status_label}`}
>
  <div class={compact ? "toner-mini-visual" : "toner-visual"} aria-hidden="true">
    <svg class={compact ? "cartridge-mini-svg" : "cartridge-svg"} viewBox="0 0 68 144" fill="none">
      <defs>
        <clipPath id={`tube-clip-${channel.code}-${supply.index}-${compact ? "c" : "f"}`}>
          <rect x="14" y="32" width="40" height="92" rx="10" />
        </clipPath>
        <linearGradient
          id={`toner-grad-${channel.code}-${supply.index}-${compact ? "c" : "f"}`}
          x1="14"
          y1="0"
          x2="54"
          y2="0"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stop-color={channel.deep} />
          <stop offset="35%" stop-color={channel.main} />
          <stop offset="72%" stop-color={channel.light} stop-opacity="0.92" />
          <stop offset="100%" stop-color={channel.deep} />
        </linearGradient>
        <linearGradient
          id={`glass-sheen-${channel.code}-${supply.index}-${compact ? "c" : "f"}`}
          x1="14"
          y1="0"
          x2="54"
          y2="0"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stop-color="#0f172a" stop-opacity="0.12" />
          <stop offset="22%" stop-color="#ffffff" stop-opacity="0.45" />
          <stop offset="36%" stop-color="#ffffff" stop-opacity="0.06" />
          <stop offset="85%" stop-color="#0f172a" stop-opacity="0.06" />
          <stop offset="100%" stop-color="#0f172a" stop-opacity="0.16" />
        </linearGradient>
      </defs>

      <rect x="25" y="4" width="18" height="7" rx="2.5" fill="#27272a" />
      <rect x="20" y="10" width="28" height="10" rx="3" fill="#18181b" />
      <rect x="16" y="20" width="36" height="8" rx="2" fill="#d4d4d8" stroke="#a1a1aa" stroke-width="1" />
      <rect x="16" y="26" width="36" height="4" fill={channel.main} />

      <rect x="14" y="32" width="40" height="92" rx="10" fill="#efede8" stroke="#d5d1c8" stroke-width="1.2" />

      <g clip-path={`url(#tube-clip-${channel.code}-${supply.index}-${compact ? "c" : "f"})`}>
        <rect
          class="toner-fill-rect"
          x="14"
          y={fillY}
          width="40"
          height={fillHeight + 4}
          fill={`url(#toner-grad-${channel.code}-${supply.index}-${compact ? "c" : "f"})`}
        />
        {#if pct > 2}
          <ellipse
            class="toner-meniscus"
            cx="34"
            cy={fillY}
            rx="20"
            ry="3.2"
            fill={channel.light}
            fill-opacity="0.55"
          />
        {/if}
        <rect x="14" y="32" width="40" height="92" fill={`url(#glass-sheen-${channel.code}-${supply.index}-${compact ? "c" : "f"})`} />
      </g>

      <line x1="17" y1="56" x2="23" y2="56" stroke="#71717a" stroke-opacity="0.45" stroke-width="1" />
      <line x1="17" y1="78" x2="26" y2="78" stroke="#71717a" stroke-opacity="0.55" stroke-width="1.2" />
      <line x1="17" y1="100" x2="23" y2="100" stroke="#71717a" stroke-opacity="0.45" stroke-width="1" />

      <rect x="16" y="124" width="36" height="9" rx="3" fill="#27272a" />
      <rect x="22" y="133" width="24" height="5" rx="2" fill="#52525b" />
    </svg>
  </div>

  {#if compact}
    <div class="toner-mini-meta">
      <div class="toner-mini-top">
        <span class="toner-mini-code mono">{channel.code}</span>
        <span class="toner-mini-pct mono">{supply.percent != null ? `${pct}%` : "—"}</span>
      </div>
      <span class="toner-mini-sub">{channel.name}</span>
    </div>
  {:else}
    <div class="toner-info">
      <div class="toner-head">
        <span class="toner-code mono">{channel.code}</span>
        <span class="toner-name">{channel.name}</span>
      </div>
      <div class="toner-pct mono">{supply.percent != null ? `${pct}%` : supply.status_label}</div>
      <div class="toner-state">{statusText}</div>
    </div>
  {/if}
</article>

<style>
  .toner-mini {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px 6px 6px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-alt);
    min-width: 0;
  }

  .toner-mini.low {
    border-color: #fecaca;
    background: #fef2f2;
  }

  .toner-mini.warn {
    border-color: #f3d796;
    background: #fffdf4;
  }

  .toner-mini-visual {
    flex-shrink: 0;
    display: flex;
    align-items: center;
  }

  .cartridge-mini-svg {
    width: 24px;
    height: 48px;
    display: block;
  }

  .toner-mini-meta {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .toner-mini-top {
    display: flex;
    align-items: baseline;
    gap: 5px;
  }

  .toner-mini-code {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    border-radius: 4px;
    background: var(--toner-color);
    color: #ffffff;
    font-size: 0.68rem;
    font-weight: 800;
  }

  .toner-mini-pct {
    font-size: 0.92rem;
    font-weight: 700;
    color: var(--text);
  }

  .toner-mini-sub {
    font-size: 0.69rem;
    color: var(--muted);
  }
</style>