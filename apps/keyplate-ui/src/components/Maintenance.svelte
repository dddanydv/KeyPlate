<script lang="ts">
  import { getLocale, t } from "../lib/i18n.svelte";
  import type { MaintFilter, PrinterTelemetry, SupplyInfo } from "../lib/types";
  import MaintenanceGrid from "./MaintenanceGrid.svelte";

  let {
    telemetry,
    activeFilter = $bindable<MaintFilter>("all"),
  }: {
    telemetry: PrinterTelemetry | null;
    activeFilter?: MaintFilter;
  } = $props();

  function fmtNum(v: number | null | undefined): string {
    if (v == null) return "—";
    const loc = getLocale();
    return v.toLocaleString(loc === "it" ? "it-IT" : loc);
  }

  function unitTone(u: SupplyInfo): "ok" | "warn" | "err" {
    if (u.percent != null) {
      if (u.percent <= 15) return "err";
      if (u.percent <= 30) return "warn";
      return "ok";
    }
    const st = u.status_label.toLowerCase();
    if (st.includes("pien") || st.includes("full") || st.includes("esaur") || st.includes("sostit")) {
      return "err";
    }
    if (st.includes("quasi") || st.includes("warn") || st.includes("bass")) {
      return "warn";
    }
    return "ok";
  }

  function unitChannelColor(u: SupplyInfo): string {
    const raw = `${u.color ?? ""} ${u.name}`.toLowerCase();
    if (raw.includes("cyan") || raw.includes("ciano")) return "#0095d9";
    if (raw.includes("magenta")) return "#d11572";
    if (raw.includes("yellow") || raw.includes("giallo")) return "#d9a400";
    if (raw.includes("black") || raw.includes("nero")) return "#181a1f";
    return "#334155";
  }

  function shortUnitName(u: SupplyInfo): string {
    const hay = `${u.supply_type} ${u.name}`.toLowerCase();
    const raw = `${u.color ?? ""} ${u.name}`.toLowerCase();
    const ch = raw.includes("cyan") || raw.includes("ciano")
      ? t("toner.cyan")
      : raw.includes("magenta")
        ? t("toner.magenta")
        : raw.includes("yellow") || raw.includes("giallo")
          ? t("toner.yellow")
          : raw.includes("black") || raw.includes("nero")
            ? t("toner.black")
            : "";

    if (hay.includes("drum") || hay.includes("opc") || hay.includes("tamburo")) {
      return ch ? t("unit_card.drum_title_channel", { channel: ch }) : t("unit_card.drum_title");
    }
    if (hay.includes("developer") || hay.includes("svilupp")) {
      return ch ? t("unit_card.developer_title_channel", { channel: ch }) : t("unit_card.developer_title");
    }
    if (hay.includes("fus") || hay.includes("forno")) return t("unit_card.fuser_title");
    if (hay.includes("belt") || hay.includes("cinghia")) return t("unit_card.belt_title");
    if (hay.includes("transfer") && hay.includes("roller")) return t("unit_card.roller_title");
    if (hay.includes("waste") || hay.includes("recupero")) return t("unit_card.waste_title");
    if (hay.includes("ozone")) return t("unit_card.ozone_filter_title");
    if (hay.includes("filter") || hay.includes("filtro")) return t("unit_card.air_filter_title");
    return u.name;
  }

  function unitCategory(u: SupplyInfo): MaintFilter {
    const hay = `${u.supply_type} ${u.name}`.toLowerCase();
    if (hay.includes("drum") || hay.includes("opc") || hay.includes("tamburo")) return "drums";
    if (hay.includes("developer") || hay.includes("svilupp")) return "developers";
    return "mechanical";
  }

  const nonToner = $derived((telemetry?.supplies ?? []).filter((s) => s.supply_type !== "Toner"));

  const priorityUnits = $derived.by(() => {
    return [...nonToner]
      .filter((u) => u.percent != null)
      .sort((a, b) => (a.percent ?? 100) - (b.percent ?? 100))
      .slice(0, 3)
      .map((u) => ({
        index: u.index,
        tone: unitTone(u),
        pct: Math.max(0, Math.min(100, u.percent ?? 0)),
        color: unitChannelColor(u),
        name: shortUnitName(u),
        category: unitCategory(u),
      }));
  });

  const colorRatioPct = $derived.by(() => {
    const c = telemetry?.km_counters?.total_color ?? 0;
    const m = telemetry?.km_counters?.total_mono ?? 0;
    const tot = c + m;
    if (tot <= 0) return null;
    return Math.round((c / tot) * 100);
  });

  const healthSummary = $derived.by(() => {
    if (nonToner.length === 0) return { tone: "muted", text: t("maintenance.waiting_telemetry") };
    let err = 0;
    let warn = 0;
    for (const u of nonToner) {
      const tone = unitTone(u);
      if (tone === "err") err += 1;
      else if (tone === "warn") warn += 1;
    }
    if (err > 0) {
      return {
        tone: "err",
        text: err === 1 ? t("maintenance.critical_one", { count: err }) : t("maintenance.critical_other", { count: err }),
      };
    }
    if (warn > 0) {
      return {
        tone: "warn",
        text: warn === 1 ? t("maintenance.warn_one", { count: warn }) : t("maintenance.warn_other", { count: warn }),
      };
    }
    return { tone: "ok", text: t("maintenance.all_ok", { count: nonToner.length }) };
  });
</script>

<section class="page wide maint-workspace">
  <!-- CONSOLE TELEMETRIA A 4 COLONNE + BARRA PRIORITA INTEGRATA -->
  <div class="maint-console">
    <div class="console-grid">
      <div class="c-cell">
        <span class="c-kicker">{t("maintenance.life_counter")}</span>
        <strong class="c-hero mono">{fmtNum(telemetry?.total_pages)}</strong>
        <span class="c-sub">{t("maintenance.total_pages_sub")}</span>
      </div>

      <div class="c-cell">
        <span class="c-kicker">{t("maintenance.color_mono")}</span>
        <strong class="c-val mono">
          {fmtNum(telemetry?.km_counters?.total_color)}
          <span class="c-slash">/</span>
          {fmtNum(telemetry?.km_counters?.total_mono)}
        </strong>
        {#if colorRatioPct != null}
          <div class="c-ratio">
            <div class="c-track">
              <div class="c-fill" style:width={`${colorRatioPct}%`}></div>
            </div>
            <span class="mono c-sub">{t("maintenance.color_pct", { pct: colorRatioPct })}</span>
          </div>
        {:else}
          <span class="c-sub">{t("maintenance.page_breakdown")}</span>
        {/if}
      </div>

      <div class="c-cell">
        <span class="c-kicker">{t("maintenance.function_counters")}</span>
        <div class="c-fn-grid">
          <div>
            <strong class="mono">{fmtNum(telemetry?.km_counters?.print_total)}</strong>
            <span>{t("maintenance.prints_lbl")}</span>
          </div>
          <div>
            <strong class="mono">{fmtNum(telemetry?.km_counters?.copy_total)}</strong>
            <span>{t("maintenance.copies_lbl")}</span>
          </div>
          <div>
            <strong class="mono">{fmtNum(telemetry?.km_counters?.scan_total)}</strong>
            <span>{t("maintenance.scans_lbl")}</span>
          </div>
        </div>
      </div>

      <div class="c-cell">
        <span class="c-kicker">{t("maintenance.units_status")}</span>
        <div class={["c-health", healthSummary.tone]}>
          <i></i>
          <strong>{healthSummary.text}</strong>
        </div>
        <span class="c-sub mono">
          {telemetry?.serial_number ? `S/N ${telemetry.serial_number}` : t("maintenance.snmp_telemetry")}
        </span>
      </div>
    </div>

    {#if priorityUnits.length > 0}
      <div class="priority-bar">
        <span class="p-kicker">{t("maintenance.priority_title")}</span>
        <div class="p-items">
          {#each priorityUnits as item (item.index)}
            <button
              type="button"
              class={["p-chip", item.tone]}
              onclick={() => (activeFilter = item.category)}
            >
              <i style:background={item.color}></i>
              <span class="p-name">{item.name}</span>
              <strong class={["mono p-pct", item.tone]}>{item.pct}%</strong>
            </button>
          {/each}
        </div>
      </div>
    {/if}
  </div>

  <MaintenanceGrid supplies={telemetry?.supplies ?? []} bind:filter={activeFilter} />
</section>

<style>
  .maint-workspace {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: calc(100vh - 96px);
    min-width: 0;
  }

  .maint-console {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    box-shadow: var(--shadow-sm);
    overflow: hidden;
    flex-shrink: 0;
  }

  .console-grid {
    display: grid;
    grid-template-columns: 0.9fr 1.1fr 1.25fr 0.95fr;
  }

  .c-cell {
    padding: 14px 16px;
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
    min-width: 0;
  }
  .c-cell:last-child { border-right: 0; }

  .c-kicker {
    font-size: 0.65rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--muted);
  }

  .c-hero {
    font-size: 1.48rem;
    font-weight: 800;
    letter-spacing: -0.03em;
    line-height: 1.12;
    color: var(--text);
  }

  .c-val {
    font-size: 1.08rem;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--text);
  }

  .c-slash {
    color: var(--muted);
    font-weight: 400;
    margin: 0 2px;
  }

  .c-sub {
    font-size: 0.71rem;
    color: var(--muted);
  }

  .c-ratio {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 2px;
  }

  .c-track {
    flex: 1;
    height: 5px;
    border-radius: 999px;
    background: #e2e4ea;
    overflow: hidden;
  }

  .c-fill {
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, #0095d9 0%, #d11572 52%, #e5b400 100%);
  }

  .c-fn-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
    margin-top: 2px;
  }
  .c-fn-grid > div {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .c-fn-grid strong {
    font-size: 0.94rem;
    font-weight: 700;
    color: var(--text);
  }
  .c-fn-grid span {
    font-size: 0.67rem;
    color: var(--muted);
  }

  .c-health {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 0.92rem;
    color: var(--text);
    margin-top: 2px;
  }
  .c-health i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #9ca3af;
    flex-shrink: 0;
  }
  .c-health.ok { color: #166534; }
  .c-health.ok i { background: #16a34a; }
  .c-health.warn { color: #92400e; }
  .c-health.warn i { background: #d97706; }
  .c-health.err { color: #991b1b; }
  .c-health.err i { background: #dc2626; }

  /* Barra Priorita Interventi */
  .priority-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 8px 16px;
    background: var(--surface-alt);
    border-top: 1px solid var(--border);
  }

  .p-kicker {
    font-size: 0.66rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--muted);
  }

  .p-items {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .p-chip {
    appearance: none;
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--text);
    border-radius: 6px;
    padding: 4px 9px;
    font-size: 0.74rem;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    transition: border-color 0.14s ease, box-shadow 0.14s ease;
  }
  .p-chip:hover {
    border-color: var(--border-strong);
    box-shadow: var(--shadow-sm);
  }
  .p-chip i {
    width: 7px;
    height: 7px;
    border-radius: 2px;
    flex-shrink: 0;
  }
  .p-name { font-weight: 600; }
  .p-pct { font-size: 0.75rem; color: var(--text); }
  .p-pct.warn { color: #b45309; }
  .p-pct.err { color: #b91c1c; }

  @media (max-width: 1020px) {
    .maint-workspace { min-height: auto; }
    .console-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .c-cell { border-bottom: 1px solid var(--border); }
    .c-cell:nth-child(2n) { border-right: 0; }
    .c-cell:nth-last-child(-n + 2) { border-bottom: 0; }
  }

  @media (max-width: 580px) {
    .console-grid { grid-template-columns: 1fr; }
    .c-cell { border-right: 0; border-bottom: 1px solid var(--border); }
    .c-cell:last-child { border-bottom: 0; }
  }
</style>