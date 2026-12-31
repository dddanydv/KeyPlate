<script lang="ts">
  import { getLocale, t } from "../lib/i18n.svelte";
  import type { PrinterTelemetry } from "../lib/types";
  import MaintenanceGrid from "./MaintenanceGrid.svelte";

  let { telemetry }: { telemetry: PrinterTelemetry | null } = $props();

  function fmtNum(v: number | null | undefined): string {
    if (v == null) return "—";
    const loc = getLocale();
    return v.toLocaleString(loc === "it" ? "it-IT" : loc);
  }

  const colorRatioPct = $derived.by(() => {
    const c = telemetry?.km_counters?.total_color ?? 0;
    const m = telemetry?.km_counters?.total_mono ?? 0;
    const tot = c + m;
    if (tot <= 0) return null;
    return Math.round((c / tot) * 100);
  });

  const healthSummary = $derived.by(() => {
    const units = (telemetry?.supplies ?? []).filter((s) => s.supply_type !== "Toner");
    if (units.length === 0) return { tone: "muted", text: t("maintenance.waiting_telemetry") };

    let err = 0;
    let warn = 0;
    for (const u of units) {
      const st = u.status_label.toLowerCase();
      if (
        (u.percent != null && u.percent <= 12) ||
        st.includes("pien") ||
        st.includes("full") ||
        st.includes("esaur") ||
        st.includes("sostit")
      ) {
        err += 1;
      } else if (
        (u.percent != null && u.percent <= 28) ||
        st.includes("quasi") ||
        st.includes("warn") ||
        st.includes("bass")
      ) {
        warn += 1;
      }
    }

    if (err > 0) {
      return {
        tone: "err",
        text:
          err === 1
            ? t("maintenance.critical_one", { count: err })
            : t("maintenance.critical_other", { count: err }),
      };
    }
    if (warn > 0) {
      return {
        tone: "warn",
        text:
          warn === 1
            ? t("maintenance.warn_one", { count: warn })
            : t("maintenance.warn_other", { count: warn }),
      };
    }
    return { tone: "ok", text: t("maintenance.all_ok", { count: units.length }) };
  });
</script>

<section class="page wide maint-workspace">
  <!-- DOCK CONTATORI COMPATTO (1 barra a 4 celle) -->
  <div class="counters-dock">
    <div class="counter-cell">
      <span class="cell-kicker">{t("maintenance.life_counter")}</span>
      <strong class="cell-val mono">{fmtNum(telemetry?.total_pages)}</strong>
      <span class="cell-sub">{t("maintenance.total_pages_sub")}</span>
    </div>

    <div class="counter-cell">
      <span class="cell-kicker">{t("maintenance.color_mono")}</span>
      <strong class="cell-val mono">
        {fmtNum(telemetry?.km_counters?.total_color)} / {fmtNum(telemetry?.km_counters?.total_mono)}
      </strong>
      {#if colorRatioPct != null}
        <div class="ratio-row">
          <div class="ratio-track">
            <div class="ratio-color" style:width={`${colorRatioPct}%`}></div>
          </div>
          <span class="mono cell-sub">{t("maintenance.color_pct", { pct: colorRatioPct })}</span>
        </div>
      {:else}
        <span class="cell-sub">{t("maintenance.page_breakdown")}</span>
      {/if}
    </div>

    <div class="counter-cell">
      <span class="cell-kicker">{t("maintenance.function_counters")}</span>
      <strong class="cell-val mono">
        {fmtNum(telemetry?.km_counters?.print_total)} · {fmtNum(telemetry?.km_counters?.copy_total)} · {fmtNum(telemetry?.km_counters?.scan_total)}
      </strong>
      <span class="cell-sub">{t("maintenance.function_counters_sub")}</span>
    </div>

    <div class="counter-cell">
      <span class="cell-kicker">{t("maintenance.units_status")}</span>
      <div class={["health-readout", healthSummary.tone]}>
        <i></i>
        <strong>{healthSummary.text}</strong>
      </div>
      <span class="cell-sub mono">
        {telemetry?.serial_number ? `S/N ${telemetry.serial_number}` : t("maintenance.snmp_telemetry")}
      </span>
    </div>
  </div>

  <MaintenanceGrid supplies={telemetry?.supplies ?? []} />
</section>

<style>
  .maint-workspace {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: calc(100vh - 44px);
    min-width: 0;
  }

  .counters-dock {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 8px;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    overflow: hidden;
    flex-shrink: 0;
  }

  .counter-cell {
    padding: 11px 14px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    border-right: 1px solid var(--border);
    min-width: 0;
  }

  .counter-cell:last-child {
    border-right: 0;
  }

  .cell-kicker {
    font-size: 0.66rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .cell-val {
    font-size: 1.05rem;
    font-weight: 700;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cell-sub {
    font-size: 0.7rem;
    color: var(--muted);
  }

  .ratio-row {
    display: flex;
    align-items: center;
    gap: 7px;
    margin-top: 2px;
  }

  .ratio-track {
    flex: 1;
    height: 4px;
    border-radius: 999px;
    background: #d4d4d8;
    overflow: hidden;
  }

  .ratio-color {
    height: 100%;
    background: linear-gradient(90deg, #0891b2, #be185d, #ca8a04);
  }

  .health-readout {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 0.88rem;
    color: var(--text);
    margin-top: 2px;
  }

  .health-readout i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #a1a1aa;
    flex-shrink: 0;
  }
  .health-readout.ok {
    color: #166534;
  }
  .health-readout.ok i {
    background: #16a34a;
  }
  .health-readout.warn {
    color: #92400e;
  }
  .health-readout.warn i {
    background: #d97706;
  }
  .health-readout.err {
    color: #991b1b;
  }
  .health-readout.err i {
    background: #dc2626;
  }

  @media (max-width: 960px) {
    .maint-workspace {
      min-height: auto;
    }
    .counters-dock {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .counter-cell {
      border-bottom: 1px solid var(--border);
    }
    .counter-cell:nth-child(2n) {
      border-right: 0;
    }
    .counter-cell:nth-last-child(-n + 2) {
      border-bottom: 0;
    }
  }

  @media (max-width: 560px) {
    .counters-dock {
      grid-template-columns: 1fr;
    }
    .counter-cell {
      border-right: 0;
      border-bottom: 1px solid var(--border);
    }
    .counter-cell:last-child {
      border-bottom: 0;
    }
  }
</style>