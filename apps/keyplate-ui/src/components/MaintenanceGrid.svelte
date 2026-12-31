<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import type { SupplyInfo } from "../lib/types";
  import MaintenanceUnitCard from "./MaintenanceUnitCard.svelte";

  type GroupFilter = "all" | "drums" | "developers" | "mechanical";

  let { supplies }: { supplies: SupplyInfo[] } = $props();

  let filter = $state<GroupFilter>("all");

  const nonToner = $derived(supplies.filter((s) => s.supply_type !== "Toner"));

  const drums = $derived(
    nonToner.filter((s) => {
      const hay = `${s.supply_type} ${s.name}`.toLowerCase();
      return hay.includes("drum") || hay.includes("opc") || hay.includes("tamburo");
    })
  );

  const developers = $derived(
    nonToner.filter((s) => {
      const hay = `${s.supply_type} ${s.name}`.toLowerCase();
      return hay.includes("developer") || hay.includes("svilupp");
    })
  );

  const mechanical = $derived(
    nonToner.filter((s) => !drums.includes(s) && !developers.includes(s))
  );
</script>

<div class="units-panel">
  <div class="units-topbar">
    <span class="units-title">{t("maintenance_grid.title")}</span>

    {#if nonToner.length > 0}
      <div class="units-tabs" role="tablist" aria-label={t("maintenance_grid.filter_aria")}>
        <button
          type="button"
          role="tab"
          aria-selected={filter === "all"}
          class={["utab", { active: filter === "all" }]}
          onclick={() => (filter = "all")}
        >
          {t("maintenance_grid.tab_all")} <span class="mono">{nonToner.length}</span>
        </button>
        {#if drums.length > 0}
          <button
            type="button"
            role="tab"
            aria-selected={filter === "drums"}
            class={["utab", { active: filter === "drums" }]}
            onclick={() => (filter = "drums")}
          >
            {t("maintenance_grid.tab_drums")} <span class="mono">{drums.length}</span>
          </button>
        {/if}
        {#if developers.length > 0}
          <button
            type="button"
            role="tab"
            aria-selected={filter === "developers"}
            class={["utab", { active: filter === "developers" }]}
            onclick={() => (filter = "developers")}
          >
            {t("maintenance_grid.tab_developers")} <span class="mono">{developers.length}</span>
          </button>
        {/if}
        {#if mechanical.length > 0}
          <button
            type="button"
            role="tab"
            aria-selected={filter === "mechanical"}
            class={["utab", { active: filter === "mechanical" }]}
            onclick={() => (filter = "mechanical")}
          >
            {t("maintenance_grid.tab_mechanical")} <span class="mono">{mechanical.length}</span>
          </button>
        {/if}
      </div>
    {/if}
  </div>

  {#if nonToner.length === 0}
    <div class="units-empty muted small">
      {t("maintenance_grid.empty")}
    </div>
  {:else}
    <div class="units-body">
      {#if (filter === "all" || filter === "drums") && drums.length > 0}
        <div class="group-band">
          <div class="group-head">
            <span class="group-kicker">{t("maintenance_grid.drums_kicker")}</span>
            <span class="group-hint">{t("maintenance_grid.drums_hint")}</span>
          </div>
          <div class="units-grid cols-4">
            {#each drums as supply (supply.index)}
              <MaintenanceUnitCard {supply} />
            {/each}
          </div>
        </div>
      {/if}

      {#if (filter === "all" || filter === "developers") && developers.length > 0}
        <div class="group-band">
          <div class="group-head">
            <span class="group-kicker">{t("maintenance_grid.developers_kicker")}</span>
            <span class="group-hint">{t("maintenance_grid.developers_hint")}</span>
          </div>
          <div class="units-grid cols-4">
            {#each developers as supply (supply.index)}
              <MaintenanceUnitCard {supply} />
            {/each}
          </div>
        </div>
      {/if}

      {#if (filter === "all" || filter === "mechanical") && mechanical.length > 0}
        <div class="group-band">
          <div class="group-head">
            <span class="group-kicker">{t("maintenance_grid.mechanical_kicker")}</span>
            <span class="group-hint">{t("maintenance_grid.mechanical_hint")}</span>
          </div>
          <div class="units-grid cols-3">
            {#each mechanical as supply (supply.index)}
              <MaintenanceUnitCard {supply} />
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .units-panel {
    flex: 1;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 8px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .units-topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 0 14px;
    min-height: 41px;
    background: var(--surface-alt);
    border-bottom: 1px solid var(--border);
  }

  .units-title {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text);
    padding: 9px 0;
  }

  .units-tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    overflow-x: auto;
  }

  .utab {
    appearance: none;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 600;
    padding: 10px 9px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }

  .utab span {
    font-size: 0.68rem;
    opacity: 0.72;
  }

  .utab.active {
    color: var(--ink);
    border-bottom-color: var(--ink);
  }

  .units-empty {
    flex: 1;
    display: grid;
    place-items: center;
    padding: 40px 20px;
    text-align: center;
  }

  .units-body {
    display: flex;
    flex-direction: column;
  }

  .group-band {
    padding: 12px 14px 14px;
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .group-band:last-child {
    border-bottom: 0;
  }

  .group-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .group-kicker {
    font-size: 0.67rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .group-hint {
    font-size: 0.71rem;
    color: var(--muted);
  }

  .units-grid {
    display: grid;
    gap: 8px;
  }

  .units-grid.cols-4 {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }

  .units-grid.cols-3 {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  @media (max-width: 1100px) {
    .units-grid.cols-4 {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .units-grid.cols-3 {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @media (max-width: 600px) {
    .units-grid.cols-4,
    .units-grid.cols-3 {
      grid-template-columns: 1fr;
    }
  }
</style>