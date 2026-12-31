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

  const RING_R = 20;
  const RING_C = 2 * Math.PI * RING_R;

  const channel = $derived.by(() => {
    const raw = `${supply.color ?? ""} ${supply.name}`.toLowerCase();
    if (raw.includes("cyan") || raw.includes("ciano")) {
      return { code: "C", label: t("toner.cyan"), color: "#0095d9" };
    }
    if (raw.includes("magenta")) {
      return { code: "M", label: t("toner.magenta"), color: "#d11572" };
    }
    if (raw.includes("yellow") || raw.includes("giallo")) {
      return { code: "Y", label: t("toner.yellow"), color: "#d49b00" };
    }
    if (raw.includes("black") || raw.includes("nero")) {
      return { code: "K", label: t("toner.black"), color: "#181a1f" };
    }
    return null;
  });

  const meta = $derived.by((): { kind: UnitKind; title: string; role: string } => {
    const hay = `${supply.supply_type} ${supply.name}`.toLowerCase();

    if (hay.includes("waste") || hay.includes("recupero")) {
      return { kind: "waste", title: t("unit_card.waste_title"), role: t("unit_card.waste_role") };
    }
    if (hay.includes("drum") || hay.includes("opc") || hay.includes("tamburo")) {
      return {
        kind: "drum",
        title: channel ? t("unit_card.drum_title_channel", { channel: channel.label }) : t("unit_card.drum_title"),
        role: t("unit_card.drum_role"),
      };
    }
    if (hay.includes("developer") || hay.includes("svilupp")) {
      return {
        kind: "developer",
        title: channel ? t("unit_card.developer_title_channel", { channel: channel.label }) : t("unit_card.developer_title"),
        role: t("unit_card.developer_role"),
      };
    }
    if (hay.includes("fus") || hay.includes("forno")) {
      return { kind: "fuser", title: t("unit_card.fuser_title"), role: t("unit_card.fuser_role") };
    }
    if (hay.includes("belt") || hay.includes("cinghia")) {
      return { kind: "belt", title: t("unit_card.belt_title"), role: t("unit_card.belt_role") };
    }
    if (hay.includes("transfer") && hay.includes("roller")) {
      return { kind: "roller", title: t("unit_card.roller_title"), role: t("unit_card.roller_role") };
    }
    if (hay.includes("ozone") || hay.includes("filter") || hay.includes("filtro")) {
      return {
        kind: "filter",
        title: hay.includes("ozone") ? t("unit_card.ozone_filter_title") : t("unit_card.air_filter_title"),
        role: t("unit_card.filter_role"),
      };
    }
    return { kind: "generic", title: supply.name, role: t("unit_card.generic_role") };
  });

  const pct = $derived(
    supply.percent != null ? Math.max(0, Math.min(100, supply.percent)) : null
  );

  const ringOffset = $derived(pct != null ? RING_C * (1 - pct / 100) : 0);

  const health = $derived.by((): "ok" | "warn" | "err" => {
    if (pct != null) {
      if (pct <= 15) return "err";
      if (pct <= 30) return "warn";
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
      if (pct <= 15) return t("unit_card.status_replace_soon");
      if (pct <= 30) return t("unit_card.status_worn");
      return t("unit_card.status_optimal");
    }
    const st = supply.status_label.toLowerCase();
    if (st.includes("ok")) return t("unit_card.status_normal");
    return supply.status_label;
  });

  const accentColor = $derived(channel?.color ?? "#1f2937");
  const ringStroke = $derived(
    health === "err" ? "#dc2626" : health === "warn" ? "#d97706" : accentColor
  );
</script>

<article class={["inst-card", health, { "has-channel": !!channel }]} style:--unit-accent={accentColor}>
  <div class="inst-main">
    <!-- Indicatore radiale di precisione -->
    <div class="inst-dial" aria-hidden="true">
      {#if pct != null}
        <svg viewBox="0 0 52 52" class="dial-svg">
          <circle cx="26" cy="26" r={RING_R} class="dial-track" />
          <circle
            cx="26"
            cy="26"
            r={RING_R}
            class="dial-arc"
            stroke={ringStroke}
            stroke-dasharray={RING_C}
            stroke-dashoffset={ringOffset}
            transform="rotate(-90 26 26)"
          />
        </svg>
        <span class={["dial-val mono", health]}>{pct}<small>%</small></span>
      {:else}
        <div class={["dial-state-ring", health]}>
          {#if health === "err"}
            <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
              <path d="M10 6v4.5M10 13.8h.01" />
            </svg>
          {:else}
            <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M5.5 10.4 8.6 13.5 14.8 7" />
            </svg>
          {/if}
        </div>
      {/if}
    </div>

    <div class="inst-body">
      <div class="inst-head">
        <div class="inst-title-row">
          {#if channel}
            <span class="ch-pill mono" style:background={channel.color}>{channel.code}</span>
          {/if}
          <strong class="inst-name">{meta.title}</strong>
        </div>
        <span class={["inst-status", health]}><i></i>{readableStatus}</span>
      </div>

      <p class="inst-role">{meta.role}</p>

      {#if pct != null}
        <div class="ruler-wrap" aria-label={`${t("maintenance.remaining_life")}: ${pct}%`}>
          <div class="ruler-track">
            <div class={["ruler-fill", health]} style:width={`${pct}%`}></div>
            <i class="r-tick t25"></i>
            <i class="r-tick t50"></i>
            <i class="r-tick t75"></i>
          </div>
          <div class="ruler-scale mono">
            <span>0</span>
            <span>25</span>
            <span>50</span>
            <span>75</span>
            <span>100%</span>
          </div>
        </div>
      {:else}
        <div class="inst-meta-line mono">
          <span>{t("maintenance.unit_ref", { index: supply.index })}</span>
          <span>·</span>
          <span>{supply.status_label}</span>
        </div>
      {/if}
    </div>
  </div>
</article>

<style>
  .inst-card {
    position: relative;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-alt);
    padding: 13px 15px;
    min-width: 0;
    transition: border-color 0.16s ease, background 0.16s ease, box-shadow 0.16s ease;
    overflow: hidden;
  }

  .inst-card.has-channel {
    border-left: 3px solid var(--unit-accent);
  }

  .inst-card:hover {
    background: #ffffff;
    border-color: var(--border-strong);
    box-shadow: var(--shadow-sm);
  }
  .inst-card.has-channel:hover {
    border-left-color: var(--unit-accent);
  }

  .inst-card.warn {
    border-color: #ebd08c;
    background: #fffdf5;
  }
  .inst-card.err {
    border-color: #f3b5b5;
    background: #fef5f5;
  }

  .inst-main {
    display: flex;
    align-items: center;
    gap: 14px;
    min-width: 0;
  }

  /* Indicatore radiale SVG */
  .inst-dial {
    position: relative;
    width: 54px;
    height: 54px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
  }

  .dial-svg {
    width: 54px;
    height: 54px;
    display: block;
  }

  .dial-track {
    fill: var(--surface);
    stroke: #e2e4ea;
    stroke-width: 4;
  }

  .dial-arc {
    fill: none;
    stroke-width: 4;
    stroke-linecap: round;
    transition: stroke-dashoffset 0.55s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .dial-val {
    position: absolute;
    font-size: 0.86rem;
    font-weight: 800;
    letter-spacing: -0.03em;
    color: var(--text);
  }
  .dial-val small {
    font-size: 0.62rem;
    font-weight: 700;
    opacity: 0.72;
  }
  .dial-val.warn { color: #b45309; }
  .dial-val.err { color: #b91c1c; }

  .dial-state-ring {
    width: 46px;
    height: 46px;
    border-radius: 50%;
    border: 2px solid #bbf7d0;
    background: #f0fdf4;
    color: #15803d;
    display: grid;
    place-items: center;
  }
  .dial-state-ring svg { width: 20px; height: 20px; }
  .dial-state-ring.warn { border-color: #fde68a; background: #fffbeb; color: #b45309; }
  .dial-state-ring.err { border-color: #fecaca; background: #fef2f2; color: #b91c1c; }

  /* Corpo scheda */
  .inst-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .inst-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .inst-title-row {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }

  .ch-pill {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 19px;
    height: 19px;
    border-radius: 4px;
    color: #ffffff;
    font-size: 0.68rem;
    font-weight: 800;
    flex-shrink: 0;
  }

  .inst-name {
    font-size: 0.89rem;
    font-weight: 700;
    color: var(--text);
    line-height: 1.2;
  }

  .inst-status {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 0.72rem;
    font-weight: 600;
    color: #15803d;
    white-space: nowrap;
  }
  .inst-status i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #16a34a;
  }
  .inst-status.warn { color: #92400e; }
  .inst-status.warn i { background: #d97706; }
  .inst-status.err { color: #991b1b; }
  .inst-status.err i { background: #dc2626; }

  .inst-role {
    margin: 0;
    font-size: 0.74rem;
    line-height: 1.38;
    color: var(--muted);
  }

  /* Righello lineare calibrato */
  .ruler-wrap {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding-top: 2px;
  }

  .ruler-track {
    position: relative;
    height: 6px;
    border-radius: 999px;
    background: #e2e4ea;
    overflow: hidden;
  }

  .ruler-fill {
    height: 100%;
    border-radius: 999px;
    background: var(--unit-accent);
    transition: width 0.45s cubic-bezier(0.22, 1, 0.36, 1);
  }
  .ruler-fill.warn { background: #d97706; }
  .ruler-fill.err { background: #dc2626; }

  .r-tick {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 1px;
    background: rgba(255, 255, 255, 0.75);
    pointer-events: none;
  }
  .r-tick.t25 { left: 25%; }
  .r-tick.t50 { left: 50%; }
  .r-tick.t75 { left: 75%; }

  .ruler-scale {
    display: flex;
    justify-content: space-between;
    font-size: 0.62rem;
    color: #8a909e;
  }

  .inst-meta-line {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.7rem;
    color: var(--muted);
    padding-top: 2px;
  }
</style>