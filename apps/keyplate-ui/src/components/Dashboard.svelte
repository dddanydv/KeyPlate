<script lang="ts">
  import { onMount } from "svelte";
  import { getLocale, t } from "../lib/i18n.svelte";
  import {
    formatUptime,
    translateAlert,
    translatePrinterStatus,
    translateTrayName,
    translateTrayStatus,
    trayFillPercent,
  } from "../lib/formatters";
  import { notifyLocal } from "../lib/notifications.svelte";
  import { getJobHistory, type JobRecordDto } from "../lib/settingsApi";
  import {
    getSpoolerConfig,
    pickBatchPrintFiles,
    spoolerBatchPrint,
    spoolerClearPrinted,
    spoolerDeleteJob,
    spoolerDownloadSource,
    spoolerHealth,
    spoolerHoldJob,
    spoolerListJobs,
    spoolerPrintJob,
    spoolerUploadFiles,
    type SpoolHealthDto,
    type SpoolJobDto,
    type SpoolJobStatus,
    type SpoolerConfigDto,
  } from "../lib/spoolerApi";
  import type { PrinterProfile, PrinterTelemetry } from "../lib/types";
  import TonerCartridge from "./TonerCartridge.svelte";

  type QueueTab = "all" | "hold" | "processed" | "active" | "printed";

  let {
    printers,
    selectedPrinterId,
    activePrinter,
    telemetry,
    loading,
    error,
    droppedBatch = null,
    onSelectPrinter,
    onRefresh,
    onGoPrint,
    onGoScan,
    onGoSettings,
    onOpenSpoolJob,
  }: {
    printers: PrinterProfile[];
    selectedPrinterId: string;
    activePrinter: PrinterProfile | null;
    telemetry: PrinterTelemetry | null;
    loading: boolean;
    error: string | null;
    droppedBatch?: { paths: string[]; seq: number } | null;
    onSelectPrinter: (id: string) => void;
    onRefresh: () => void;
    onGoPrint: () => void;
    onGoScan: () => void;
    onGoSettings: () => void;
    onOpenSpoolJob: (localPath: string, job: SpoolJobDto) => void;
  } = $props();

  const toners = $derived(
    (telemetry?.supplies ?? []).filter((s) => s.supply_type === "Toner")
  );
  const trays = $derived(telemetry?.input_trays ?? []);
  const isSleeping = $derived(
    (telemetry?.alerts ?? []).some((a) => a.description.toLowerCase().includes("sleep"))
  );
  const localizedAlerts = $derived(
    (telemetry?.alerts ?? [])
      .filter((a) => !a.description.toLowerCase().includes("sleep"))
      .map(translateAlert)
  );

  // Stato modalità: Spooler LAN vs Standalone locale
  let spoolerCfg = $state<SpoolerConfigDto | null>(null);
  let health = $state<SpoolHealthDto | null>(null);
  let jobs = $state<SpoolJobDto[]>([]);
  let localHistory = $state<JobRecordDto[]>([]);
  let spoolErr = $state<string | null>(null);
  let spoolBusy = $state(false);
  let sseLive = $state(false);
  let queueTab = $state<QueueTab>("all");
  let selectedIds = $state<string[]>([]);
  let lastBatchSeq = 0;
  let jobsBaselineReady = false;
  let knownJobStates = new Map<string, SpoolJobStatus>();

  function applyJobsSnapshot(nextList: SpoolJobDto[]) {
    if (jobsBaselineReady) {
      for (const j of nextList) {
        const prev = knownJobStates.get(j.id);
        if (!prev && j.status === "hold") {
          void notifyLocal(
            "new_hold",
            t("notifications.new_hold_title"),
            t("notifications.new_hold_body", { file: j.file_name, origin: j.origin || "LAN" }),
            `hold:${j.id}`
          );
        } else if (prev && prev !== "printed" && j.status === "printed") {
          void notifyLocal(
            "job_completed",
            t("notifications.job_completed_title"),
            t("notifications.job_completed_body", {
              file: j.file_name,
              printer: j.printer_name || activePrinter?.name || "Keyplate",
            }),
            `printed:${j.id}:${j.print_count}`
          );
        } else if (prev && prev !== "error" && j.status === "error") {
          void notifyLocal(
            "job_error",
            t("notifications.job_error_title"),
            t("notifications.job_error_body", {
              file: j.file_name,
              error: j.last_error || t("dashboard.status_error"),
            }),
            `err:${j.id}:${j.updated_at}`
          );
        }
      }
    }
    knownJobStates = new Map(nextList.map((j) => [j.id, j.status]));
    jobsBaselineReady = true;
    jobs = nextList;
    const validIds = new Set(nextList.map((j) => j.id));
    selectedIds = selectedIds.filter((id) => validIds.has(id));
  }

  const isSpoolerMode = $derived(Boolean(spoolerCfg?.enabled));

  const counts = $derived.by(() => {
    let hold = 0;
    let processed = 0;
    let active = 0;
    let printed = 0;
    for (const j of jobs) {
      if (j.status === "hold") hold += 1;
      else if (j.status === "processed") processed += 1;
      else if (j.status === "queued" || j.status === "printing" || j.status === "error") active += 1;
      else if (j.status === "printed") printed += 1;
    }
    return { all: jobs.length, hold, processed, active, printed };
  });

  const filteredJobs = $derived.by(() => {
    switch (queueTab) {
      case "hold":
        return jobs.filter((j) => j.status === "hold");
      case "processed":
        return jobs.filter((j) => j.status === "processed");
      case "active":
        return jobs.filter(
          (j) => j.status === "queued" || j.status === "printing" || j.status === "error"
        );
      case "printed":
        return jobs.filter((j) => j.status === "printed");
      default:
        return jobs;
    }
  });

  const selectedJobs = $derived(jobs.filter((j) => selectedIds.includes(j.id)));
  const selectedPrintableIds = $derived(
    selectedJobs
      .filter((j) => j.has_payload && j.status !== "printing" && j.status !== "queued")
      .map((j) => j.id)
  );
  const selectedDeletableIds = $derived(
    selectedJobs.filter((j) => j.status !== "printing").map((j) => j.id)
  );

  async function refreshSpooler(silent = false) {
    if (!spoolerCfg?.enabled) {
      health = null;
      jobs = [];
      spoolErr = null;
      return;
    }
    if (!silent) spoolBusy = true;
    try {
      const [h, list] = await Promise.all([spoolerHealth(), spoolerListJobs()]);
      health = h;
      spoolErr = null;
      applyJobsSnapshot(list);
    } catch (e) {
      health = null;
      spoolErr = String(e);
    } finally {
      if (!silent) spoolBusy = false;
    }
  }

  async function uploadPathsToHold(paths: string[]) {
    if (paths.length === 0) return;
    if (!spoolerCfg?.enabled) {
      spoolErr = t("dashboard.spooler_enable_hint");
      return;
    }
    spoolBusy = true;
    spoolErr = null;
    try {
      await spoolerUploadFiles(paths, activePrinter?.id ?? null);
      await refreshSpooler(true);
    } catch (e) {
      spoolErr = String(e);
    } finally {
      spoolBusy = false;
    }
  }

  async function handlePickBatch() {
    const paths = await pickBatchPrintFiles();
    await uploadPathsToHold(paths);
  }

  async function handleOpenInPrepress(job: SpoolJobDto) {
    spoolBusy = true;
    spoolErr = null;
    try {
      const localPath = await spoolerDownloadSource(job.id, job.file_name);
      onOpenSpoolJob(localPath, job);
    } catch (e) {
      spoolErr = String(e);
    } finally {
      spoolBusy = false;
    }
  }

  async function handlePrintJob(id: string) {
    spoolBusy = true;
    spoolErr = null;
    try {
      await spoolerPrintJob(id);
      await refreshSpooler(true);
    } catch (e) {
      spoolErr = String(e);
    } finally {
      spoolBusy = false;
    }
  }

  async function handleHoldJob(id: string) {
    spoolBusy = true;
    spoolErr = null;
    try {
      await spoolerHoldJob(id);
      await refreshSpooler(true);
    } catch (e) {
      spoolErr = String(e);
    } finally {
      spoolBusy = false;
    }
  }

  async function handleDeleteJob(id: string) {
    spoolBusy = true;
    spoolErr = null;
    try {
      await spoolerDeleteJob(id);
      await refreshSpooler(true);
    } catch (e) {
      spoolErr = String(e);
    } finally {
      spoolBusy = false;
    }
  }

  async function handleBatchPrintSelected() {
    if (selectedPrintableIds.length === 0) return;
    spoolBusy = true;
    spoolErr = null;
    try {
      await spoolerBatchPrint(selectedPrintableIds);
      selectedIds = [];
      await refreshSpooler(true);
    } catch (e) {
      spoolErr = String(e);
    } finally {
      spoolBusy = false;
    }
  }

  async function handleBatchDeleteSelected() {
    if (selectedDeletableIds.length === 0) return;
    spoolBusy = true;
    spoolErr = null;
    try {
      for (const id of selectedDeletableIds) {
        await spoolerDeleteJob(id);
      }
      selectedIds = [];
      await refreshSpooler(true);
    } catch (e) {
      spoolErr = String(e);
    } finally {
      spoolBusy = false;
    }
  }

  async function handleClearPrinted() {
    spoolBusy = true;
    spoolErr = null;
    try {
      await spoolerClearPrinted();
      await refreshSpooler(true);
    } catch (e) {
      spoolErr = String(e);
    } finally {
      spoolBusy = false;
    }
  }

  function toggleRow(id: string) {
    if (selectedIds.includes(id)) {
      selectedIds = selectedIds.filter((x) => x !== id);
    } else {
      selectedIds = [...selectedIds, id];
    }
  }

  function toggleAllVisible() {
    const visible = filteredJobs.map((j) => j.id);
    const allSelected = visible.length > 0 && visible.every((id) => selectedIds.includes(id));
    if (allSelected) {
      selectedIds = selectedIds.filter((id) => !visible.includes(id));
    } else {
      selectedIds = Array.from(new Set([...selectedIds, ...visible]));
    }
  }

  function statusLabel(s: SpoolJobStatus): string {
    switch (s) {
      case "hold":
        return t("dashboard.status_hold");
      case "processed":
        return t("dashboard.status_processed");
      case "queued":
        return t("dashboard.status_queued");
      case "printing":
        return t("dashboard.status_printing");
      case "printed":
        return t("dashboard.status_printed");
      case "error":
        return t("dashboard.status_error");
    }
  }

  function localKindLabel(k: JobRecordDto["kind"]): string {
    if (k === "PrintImage") return t("settings.system.kind_image");
    if (k === "PrintPdf") return t("settings.system.kind_pdf");
    return t("settings.system.kind_scan");
  }

  function localStatusLabel(s: JobRecordDto["status"]): string {
    if (s === "Completed") return t("settings.system.status_completed");
    if (s === "DryRun") return t("settings.system.status_dryrun");
    return t("settings.system.status_failed");
  }

  function cleanFileName(path: string): string {
    const parts = path.split(/[\\/]/);
    const raw = parts[parts.length - 1] || path;
    return raw.replace(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}_/i, "");
  }

  function formatBytes(n: number): string {
    if (n <= 0) return "—";
    if (n < 1024 * 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
    return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  }

  function jobProgressPct(job: {
    status: string;
    bytes_sent: number;
    payload_bytes: number;
  }): number {
    if (job.status === "queued" || job.payload_bytes <= 0) return 0;
    return Math.min(100, Math.round((job.bytes_sent / job.payload_bytes) * 100));
  }

  function formatTime(unix: number): string {
    if (!unix) return "—";
    const loc = getLocale();
    return new Date(unix * 1000).toLocaleTimeString(loc === "it" ? "it-IT" : loc, {
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function formatDateTime(unix: number): string {
    if (!unix) return "—";
    const loc = getLocale();
    return new Date(unix * 1000).toLocaleString(loc === "it" ? "it-IT" : loc, {
      day: "2-digit",
      month: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function formatNumber(n: number): string {
    const loc = getLocale();
    return n.toLocaleString(loc === "it" ? "it-IT" : loc);
  }

  $effect(() => {
    if (droppedBatch && droppedBatch.seq !== lastBatchSeq) {
      lastBatchSeq = droppedBatch.seq;
      uploadPathsToHold(droppedBatch.paths);
    }
  });

  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | null = null;
    let es: EventSource | null = null;
    let alive = true;

    (async () => {
      const [cfg, hist] = await Promise.all([
        getSpoolerConfig(),
        getJobHistory().catch(() => ({ records: [] })),
      ]);
      if (!alive) return;
      spoolerCfg = cfg;
      localHistory = [...hist.records].reverse();

      if (cfg.enabled) {
        await refreshSpooler(false);
        if (!alive) return;

        // Connessione real-time SSE (/api/events) con fallback automatico a polling lento
        const cleanUrl = cfg.url.trim().replace(/\/+$/, "");
        if (cleanUrl && typeof EventSource !== "undefined") {
          const base = /^https?:\/\//i.test(cleanUrl) ? cleanUrl : `http://${cleanUrl}`;
          const sseUrl = cfg.token?.trim()
            ? `${base}/api/events?token=${encodeURIComponent(cfg.token.trim())}`
            : `${base}/api/events`;
          try {
            es = new EventSource(sseUrl);
            es.addEventListener("snapshot", (ev) => {
              if (!alive) return;
              try {
                const data = JSON.parse((ev as MessageEvent).data) as {
                  health: SpoolHealthDto;
                  jobs: SpoolJobDto[];
                };
                health = data.health;
                spoolErr = null;
                sseLive = true;
                applyJobsSnapshot(data.jobs);
              } catch {
                // ignora frame malformati
              }
            });
            es.addEventListener("progress", (ev) => {
              if (!alive) return;
              try {
                const data = JSON.parse((ev as MessageEvent).data) as {
                  id: string;
                  bytes_sent: number;
                };
                jobs = jobs.map((j) =>
                  j.id === data.id ? { ...j, bytes_sent: data.bytes_sent } : j
                );
              } catch {
                // ignora
              }
            });
            es.onerror = () => {
              if (alive) sseLive = false;
            };
          } catch {
            sseLive = false;
          }
        }

        const scheduleFallbackPoll = () => {
          const delay = sseLive
            ? 25000
            : jobs.some((j) => j.status === "printing" || j.status === "queued")
              ? 800
              : 4000;
          timer = setTimeout(async () => {
            if (!sseLive) {
              await refreshSpooler(true);
            }
            if (alive) scheduleFallbackPoll();
          }, delay);
        };
        scheduleFallbackPoll();
      }
    })();

    return () => {
      alive = false;
      es?.close();
      if (timer) clearTimeout(timer);
    };
  });
</script>

<section class="page wide jc-workspace">
  <!-- DOCK HARDWARE COMPATTO (1 riga toolbar + 1 riga telemetria CMYK/Vassoi) -->
  <div class="dock-shell">
    <div class="dock-topbar">
      <div class="dock-left">
        <select
          class="dock-select"
          aria-label={t("dashboard.active_printer_aria")}
          value={selectedPrinterId}
          onchange={(e) => onSelectPrinter(e.currentTarget.value)}
        >
          {#each printers as p}
            <option value={p.id}>{p.name} ({p.ip})</option>
          {/each}
        </select>

        {#if telemetry && !error}
          <span class={["dock-status", { sleep: isSleeping }]}>
            <i></i>{isSleeping
              ? t("dashboard.standby")
              : translatePrinterStatus(telemetry.printer_status)}
          </span>
        {:else if error}
          <span class="dock-status err"><i></i>{t("dashboard.printer_offline")}</span>
        {:else}
          <span class="dock-status"><i></i>{t("dashboard.checking")}</span>
        {/if}

        {#if telemetry}
          <span class="dock-meta mono">
            {telemetry.total_pages != null
              ? t("dashboard.pages_short", { count: formatNumber(telemetry.total_pages) })
              : ""}
            {#if telemetry.uptime_seconds} · {formatUptime(telemetry.uptime_seconds)}{/if}
          </span>
        {/if}
      </div>

      <div class="dock-actions">
        <button
          type="button"
          class="btn secondary sm"
          onclick={onRefresh}
          disabled={loading}
          title={t("dashboard.refresh_snmp_title")}
        >
          {loading ? t("dashboard.refreshing") : t("common.refresh")}
        </button>
        <button type="button" class="btn secondary sm" onclick={onGoScan}>
          {t("dashboard.quick_scan")}
        </button>
        <button type="button" class="btn primary sm" onclick={onGoPrint}>
          {t("dashboard.quick_print")}
        </button>
      </div>
    </div>

    {#if error}
      <div class="strip-err">{t("dashboard.printer_unreachable", { error })}</div>
    {/if}

    <div class="dock-telemetry">
      <div class="dock-toners">
        {#if toners.length > 0}
          {#each toners as supply (supply.index)}
            <TonerCartridge {supply} compact={true} />
          {/each}
        {:else}
          <div class="muted small">{t("dashboard.toners_unavailable")}</div>
        {/if}
      </div>

      <div class="dock-vdiv" aria-hidden="true"></div>

      <div class="dock-trays">
        {#each trays as tray (tray.index)}
          <div class={["tray-row", { empty: trayFillPercent(tray) === 0 }]}>
            <strong class="tray-r-name">{translateTrayName(tray.name)}</strong>
            <span class="tray-r-size mono">{tray.paper_size_guess ?? t("dashboard.custom_paper")}</span>
            <div class="tray-track">
              <div
                class={["tray-fill", { low: trayFillPercent(tray) <= 15 }]}
                style:width={`${trayFillPercent(tray)}%`}
              ></div>
            </div>
            <span class="tray-r-val mono">{translateTrayStatus(tray.status_label)}</span>
          </div>
        {/each}
      </div>
    </div>

    {#if localizedAlerts.length > 0}
      <div class="dock-alerts">
        {#each localizedAlerts as al, i}
          {#if i > 0}<span class="sep">·</span>{/if}
          <span class={["dock-alert-txt", al.tone]}>{al.label}</span>
        {/each}
      </div>
    {/if}
  </div>

  <!-- JOB CENTER / STANDALONE WORKSPACE -->
  <div class="jc-panel">
    <div class="jc-toolbar">
      <div class="jc-toolbar-left">
        <span class="jc-title">{t("dashboard.job_center")}</span>
        {#if !isSpoolerMode}
          <span class="spool-meta">{t("mode.standalone")}</span>
        {:else if health}
          <span class="spool-meta ok">
            <i></i>
            <span class="mono">{spoolerCfg?.url.replace(/^https?:\/\//, "")}</span>
            {#if sseLive}
              <span class="spool-live mono">{t("loader.live_badge")}</span>
            {/if}
          </span>
        {:else}
          <span class="spool-meta err">
            <i></i>
            <span>{t("mode.spooler_offline")}</span>
          </span>
        {/if}
      </div>

      <div class="jc-toolbar-right">
        {#if isSpoolerMode}
          {#if selectedIds.length > 0}
            <div class="jc-batch-inline">
              <span class="mono small muted">
                {t("dashboard.selected_short", { count: selectedIds.length })}
              </span>
              {#if selectedPrintableIds.length > 0}
                <button
                  type="button"
                  class="btn primary sm"
                  disabled={spoolBusy}
                  onclick={handleBatchPrintSelected}
                >
                  {t("dashboard.print_selected", { count: selectedPrintableIds.length })}
                </button>
              {/if}
              {#if selectedDeletableIds.length > 0}
                <button
                  type="button"
                  class="btn danger-ghost sm"
                  disabled={spoolBusy}
                  onclick={handleBatchDeleteSelected}
                >
                  {t("common.delete")}
                </button>
              {/if}
            </div>
            <span class="jc-vdiv" aria-hidden="true"></span>
          {/if}

          {#if counts.printed > 0}
            <button
              type="button"
              class="link-btn"
              disabled={spoolBusy}
              onclick={handleClearPrinted}
            >
              {t("dashboard.clear_printed")}
            </button>
          {/if}
          <button
            type="button"
            class="btn secondary sm"
            disabled={spoolBusy}
            title={t("dashboard.refresh_queue_title")}
            onclick={() => refreshSpooler(false)}
          >
            ↻
          </button>
          <button
            type="button"
            class="btn primary sm"
            disabled={spoolBusy || !health}
            onclick={handlePickBatch}
          >
            {t("dashboard.upload_files")}
          </button>
        {:else}
          <button type="button" class="btn secondary sm" onclick={onGoSettings}>
            {t("mode.switch_to_spooler")}
          </button>
        {/if}
      </div>
    </div>

    {#if isSpoolerMode}
      <div class="jc-tabs" role="tablist" aria-label={t("dashboard.queue_filters_aria")}>
        <button
          type="button"
          role="tab"
          aria-selected={queueTab === "all"}
          class={["jc-tab", { active: queueTab === "all" }]}
          onclick={() => (queueTab = "all")}
        >
          {t("dashboard.tab_all")} <span class="mono">{counts.all}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={queueTab === "hold"}
          class={["jc-tab", { active: queueTab === "hold" }]}
          onclick={() => (queueTab = "hold")}
        >
          {t("dashboard.tab_hold")} <span class="mono">{counts.hold}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={queueTab === "processed"}
          class={["jc-tab", { active: queueTab === "processed" }]}
          onclick={() => (queueTab = "processed")}
        >
          {t("dashboard.tab_processed")} <span class="mono">{counts.processed}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={queueTab === "active"}
          class={["jc-tab", { active: queueTab === "active" }]}
          onclick={() => (queueTab = "active")}
        >
          {t("dashboard.tab_active")} <span class="mono">{counts.active}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={queueTab === "printed"}
          class={["jc-tab", { active: queueTab === "printed" }]}
          onclick={() => (queueTab = "printed")}
        >
          {t("dashboard.tab_printed")} <span class="mono">{counts.printed}</span>
        </button>
      </div>

      {#if spoolErr}
        <div class="strip-err">
          <div>{spoolErr}</div>
          {#if !health}
            <div class="fallback-hint">{t("mode.fallback_hint")}</div>
          {/if}
        </div>
      {/if}

      <div class="jc-body">
        {#if filteredJobs.length === 0}
          <div class="jc-empty">
            <div class="jc-empty-title">{t("dashboard.empty_title")}</div>
            <p class="muted small">
              {t("dashboard.empty_desc_before")}
              <strong>{t("dashboard.upload_files")}</strong>
              {t("dashboard.empty_desc_after")}
            </p>
          </div>
        {:else}
          <div class="jc-table-wrap">
            <table class="jc-table">
              <thead>
                <tr>
                  <th class="col-chk">
                    <input
                      type="checkbox"
                      aria-label={t("dashboard.select_all_aria")}
                      checked={filteredJobs.length > 0 && filteredJobs.every((j) => selectedIds.includes(j.id))}
                      onchange={toggleAllVisible}
                    />
                  </th>
                  <th>{t("dashboard.col_status")}</th>
                  <th>{t("dashboard.col_doc")}</th>
                  <th>{t("dashboard.col_media")}</th>
                  <th>{t("dashboard.col_copies")}</th>
                  <th>{t("dashboard.col_origin")}</th>
                  <th class="col-act">{t("dashboard.col_actions")}</th>
                </tr>
              </thead>
              <tbody>
                {#each filteredJobs as job (job.id)}
                  <tr class={{ selected: selectedIds.includes(job.id) }}>
                    <td class="col-chk">
                      <input
                        type="checkbox"
                        aria-label={t("dashboard.select_job_aria", { name: job.file_name })}
                        checked={selectedIds.includes(job.id)}
                        onchange={() => toggleRow(job.id)}
                      />
                    </td>
                    <td>
                      <span class={["job-state", job.status]}>{statusLabel(job.status)}</span>
                      {#if (job.status === "printing" || job.status === "queued") && job.payload_bytes > 0}
                        <div class="job-prog-wrap">
                          <div class="job-prog-track">
                            <div
                              class={["job-prog-fill", { queued: job.status === "queued" }]}
                              style:width={job.status === "queued" ? "35%" : `${jobProgressPct(job)}%`}
                            ></div>
                          </div>
                          <div class="mono job-sub">
                            {job.status === "queued"
                              ? t("dashboard.starting_send")
                              : `${jobProgressPct(job)}% · ${formatBytes(job.bytes_sent)} / ${formatBytes(job.payload_bytes)}`}
                          </div>
                        </div>
                      {/if}
                    </td>
                    <td>
                      <div class="job-name" title={job.file_name}>{job.file_name}</div>
                      <div class="job-sub mono">
                        {formatTime(job.updated_at)}
                        · {formatBytes(job.has_payload ? job.payload_bytes : job.source_bytes)}
                        {#if job.print_count > 0}· {job.print_count}×{/if}
                      </div>
                      {#if job.last_error}
                        <div class="job-err">{job.last_error}</div>
                      {/if}
                    </td>
                    <td>
                      <div class="job-meta">{job.paper_label || t("dashboard.to_configure")}</div>
                      <div class="job-sub">{job.engine_label || job.summary}</div>
                    </td>
                    <td class="mono">{job.copies}</td>
                    <td>
                      <div class="job-meta">{job.origin}</div>
                      <div class="job-sub mono">{job.printer_name}</div>
                    </td>
                    <td class="col-act">
                      <div class="jc-row-act">
                        {#if job.has_source && job.status !== "printing"}
                          <button
                            type="button"
                            class="btn secondary sm"
                            disabled={spoolBusy}
                            onclick={() => handleOpenInPrepress(job)}
                          >
                            {t("dashboard.action_prepress")}
                          </button>
                        {/if}
                        {#if job.has_payload && job.status !== "printing" && job.status !== "queued"}
                          <button
                            type="button"
                            class="btn primary sm"
                            disabled={spoolBusy}
                            onclick={() => handlePrintJob(job.id)}
                          >
                            {job.status === "printed"
                              ? t("dashboard.action_reprint")
                              : t("dashboard.action_print")}
                          </button>
                        {/if}
                        {#if job.status === "queued"}
                          <button
                            type="button"
                            class="btn secondary sm"
                            disabled={spoolBusy}
                            onclick={() => handleHoldJob(job.id)}
                          >
                            {t("dashboard.action_hold")}
                          </button>
                        {/if}
                        {#if job.status !== "printing"}
                          <button
                            type="button"
                            class="link-btn err-link"
                            disabled={spoolBusy}
                            onclick={() => handleDeleteJob(job.id)}
                          >
                            {t("common.delete")}
                          </button>
                        {/if}
                      </div>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </div>

      <footer class="jc-statusbar mono">
        <span>
          {counts.all === 1
            ? t("dashboard.footer_summary_one", {
                total: counts.all,
                hold: counts.hold,
                processed: counts.processed,
              })
            : t("dashboard.footer_summary_other", {
                total: counts.all,
                hold: counts.hold,
                processed: counts.processed,
              })}
        </span>
        <span>
          {health
            ? t("dashboard.footer_spooler_info", {
                version: health.version,
                uptime: formatUptime(health.uptime_secs),
              })
            : t("dashboard.footer_reconnecting")}
        </span>
      </footer>
    {:else}
      {#if spoolErr}
        <div class="strip-err">{spoolErr}</div>
      {/if}

      <div class="standalone-banner">
        <div class="standalone-copy">
          <strong>{t("dashboard.standalone_title")}</strong>
          <p class="muted small">{t("mode.standalone_desc")}</p>
        </div>
        <div class="standalone-cta">
          <button type="button" class="btn primary sm" onclick={onGoPrint}>
            {t("dashboard.quick_print")}
          </button>
          <button type="button" class="btn secondary sm" onclick={onGoScan}>
            {t("dashboard.quick_scan")}
          </button>
          <button type="button" class="btn secondary sm" onclick={onGoSettings}>
            {t("dashboard.standalone_open_spooler_settings")}
          </button>
        </div>
      </div>

      <div class="jc-body">
        {#if localHistory.length === 0}
          <div class="jc-empty">
            <div class="jc-empty-title">
              {t("dashboard.standalone_recent_title", { count: 0 })}
            </div>
            <p class="muted small">{t("dashboard.standalone_no_recent")}</p>
          </div>
        {:else}
          <div class="standalone-subhead">
            <span>{t("dashboard.standalone_recent_title", { count: localHistory.length })}</span>
          </div>
          <div class="jc-table-wrap">
            <table class="jc-table">
              <thead>
                <tr>
                  <th>{t("settings.system.col_date")}</th>
                  <th>{t("settings.system.col_type")}</th>
                  <th>{t("settings.system.col_doc")}</th>
                  <th>{t("settings.system.col_details")}</th>
                  <th>{t("settings.system.col_size")}</th>
                  <th>{t("settings.system.col_status")}</th>
                </tr>
              </thead>
              <tbody>
                {#each localHistory.slice(0, 12) as rec, idx (`${rec.timestamp_unix}-${idx}`)}
                  <tr>
                    <td class="mono muted">{formatDateTime(rec.timestamp_unix)}</td>
                    <td>{localKindLabel(rec.kind)}</td>
                    <td>
                      <div class="job-name" title={rec.target}>{cleanFileName(rec.target)}</div>
                    </td>
                    <td class="mono muted">{rec.summary}</td>
                    <td class="mono">{formatBytes(rec.bytes)}</td>
                    <td>
                      <span class={["job-state", rec.status === "Completed" ? "printed" : rec.status === "Failed" ? "error" : "hold"]}>
                        {localStatusLabel(rec.status)}
                      </span>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </div>

      <footer class="jc-statusbar mono">
        <span>{t("mode.standalone")}</span>
        <span>{t("dashboard.standalone_footer_right")}</span>
      </footer>
    {/if}
  </div>
</section>

<style>
  .jc-workspace {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: calc(100vh - 96px);
    min-width: 0;
  }

  /* Hardware Dock */
  .dock-shell {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    box-shadow: var(--shadow-sm);
    overflow: hidden;
    flex-shrink: 0;
  }

  .dock-topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 9px 14px;
    background: var(--surface-alt);
    border-bottom: 1px solid var(--border);
  }

  .dock-left {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    flex: 1;
    flex-wrap: wrap;
  }

  .dock-select {
    border: 1px solid var(--border-strong);
    border-radius: 7px;
    padding: 5px 10px;
    font-size: 0.81rem;
    font-weight: 600;
    background: var(--surface);
    color: var(--text);
    max-width: 360px;
    min-width: 0;
  }

  .dock-status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.74rem;
    font-weight: 600;
    color: #166534;
    white-space: nowrap;
  }
  .dock-status i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #16a34a;
  }
  .dock-status.sleep {
    color: #92400e;
  }
  .dock-status.sleep i {
    background: #d97706;
  }
  .dock-status.err {
    color: #991b1b;
  }
  .dock-status.err i {
    background: #dc2626;
  }

  .dock-meta {
    font-size: 0.72rem;
    color: var(--muted);
    white-space: nowrap;
  }

  .dock-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .dock-telemetry {
    display: grid;
    grid-template-columns: minmax(0, 1.55fr) 1px minmax(260px, 1fr);
    gap: 14px;
    align-items: center;
    padding: 12px 14px;
  }

  .dock-vdiv {
    width: 1px;
    align-self: stretch;
    background: var(--border);
  }

  .dock-toners {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 9px;
  }

  .dock-trays {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .tray-row {
    display: grid;
    grid-template-columns: minmax(98px, 1.15fr) 36px minmax(54px, 1fr) 44px;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    border: 1px solid var(--border);
    border-radius: 7px;
    background: var(--surface-alt);
    font-size: 0.74rem;
    min-width: 0;
  }

  .tray-row.empty {
    opacity: 0.62;
  }

  .tray-r-name {
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tray-r-size {
    font-size: 0.68rem;
    color: var(--muted);
    text-align: center;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 1px 4px;
  }

  .tray-row .tray-track {
    height: 5px;
    background: #e2e4ea;
  }

  .tray-r-val {
    font-size: 0.71rem;
    font-weight: 600;
    color: var(--muted);
    text-align: right;
    white-space: nowrap;
  }

  .dock-alerts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 5px 12px;
    border-top: 1px solid var(--border);
    background: #fffdf4;
    font-size: 0.72rem;
  }

  .dock-alert-txt {
    color: #92400e;
    font-weight: 500;
  }
  .dock-alert-txt.err {
    color: #991b1b;
    font-weight: 600;
  }
  .dock-alert-txt.info {
    color: var(--muted);
  }

  .strip-err {
    padding: 7px 12px;
    background: #fef2f2;
    border-bottom: 1px solid #fecaca;
    color: #991b1b;
    font-size: 0.75rem;
  }

  .fallback-hint {
    margin-top: 3px;
    color: #7f1d1d;
    font-weight: 500;
  }

  /* Job Center a tutta altezza */
  .jc-panel {
    flex: 1;
    min-height: 360px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    box-shadow: var(--shadow-sm);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .spool-meta {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 0.74rem;
    color: var(--muted);
    padding-left: 10px;
    border-left: 1px solid var(--border-strong);
  }
  .spool-meta i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #9ca3af;
    flex-shrink: 0;
  }
  .spool-meta.ok i { background: #16a34a; }
  .spool-meta.err { color: #991b1b; }
  .spool-meta.err i { background: #dc2626; }

  .spool-live {
    font-size: 0.64rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: #15803d;
    padding: 1px 5px;
    border-radius: 4px;
    border: 1px solid #d1e7d8;
    background: #f4fbf6;
  }

  .jc-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 8px 12px;
    background: var(--surface-alt);
    border-bottom: 1px solid var(--border);
  }

  .jc-toolbar-left {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    flex-wrap: wrap;
  }

  .jc-title {
    font-size: 0.84rem;
    font-weight: 700;
    color: var(--text);
  }

  .mode-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 0.7rem;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--border-strong);
    background: var(--surface);
    color: var(--muted);
  }
  .mode-pill i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
  }
  .mode-pill.standalone {
    background: #f8fafc;
    border-color: #cbd5e1;
    color: #334155;
  }
  .mode-pill.spooler-ok {
    background: #f0fdf4;
    border-color: #bbf7d0;
    color: #166534;
  }
  .mode-pill.spooler-ok i {
    background: #16a34a;
  }
  .mode-pill.spooler-err {
    background: #fef2f2;
    border-color: #fecaca;
    color: #991b1b;
  }
  .mode-pill.spooler-err i {
    background: #dc2626;
  }

  .standalone-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 12px 14px;
    background: #fafaf8;
    border-bottom: 1px solid var(--border);
  }

  .standalone-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 0.82rem;
  }

  .standalone-copy p {
    margin: 0;
  }

  .standalone-cta {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .standalone-subhead {
    padding: 7px 12px;
    font-size: 0.68rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
    background: var(--surface);
    border-bottom: 1px solid var(--border);
  }

  .jc-toolbar-right {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .jc-batch-inline {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }

  .jc-vdiv {
    width: 1px;
    height: 16px;
    background: var(--border-strong);
  }

  .jc-tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
    overflow-x: auto;
    flex-shrink: 0;
  }

  .jc-tab {
    appearance: none;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: 0.76rem;
    font-weight: 600;
    padding: 8px 10px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }

  .jc-tab span {
    font-size: 0.68rem;
    opacity: 0.72;
  }

  .jc-tab.active {
    color: var(--ink);
    border-bottom-color: var(--ink);
  }

  .jc-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .jc-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 7px;
    padding: 32px 20px;
  }

  .jc-empty-title {
    font-size: 0.88rem;
    font-weight: 700;
    color: var(--text);
  }

  .jc-empty p {
    margin: 0;
    max-width: 440px;
    line-height: 1.45;
  }

  .jc-table-wrap {
    flex: 1;
    overflow: auto;
  }

  .jc-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.78rem;
  }

  .jc-table th {
    position: sticky;
    top: 0;
    text-align: left;
    font-size: 0.67rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
    background: var(--surface-alt);
    padding: 7px 10px;
    border-bottom: 1px solid var(--border);
    white-space: nowrap;
  }

  .jc-table td {
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
    vertical-align: middle;
  }

  .jc-table tbody tr:hover {
    background: var(--surface-alt);
  }

  .jc-table tbody tr.selected {
    background: #f5f4f0;
  }

  .col-chk {
    width: 32px;
    text-align: center;
  }

  .col-act {
    text-align: right;
    white-space: nowrap;
  }

  .job-state {
    display: inline-block;
    font-size: 0.69rem;
    font-weight: 700;
    padding: 2px 6px;
    border-radius: 4px;
    border: 1px solid var(--border-strong);
    background: var(--surface-alt);
    color: var(--text);
  }
  .job-state.hold {
    background: #f8fafc;
    border-color: #cbd5e1;
    color: #334155;
  }
  .job-state.processed {
    background: #f0f9ff;
    border-color: #bae6fd;
    color: #0369a1;
  }
  .job-state.queued,
  .job-state.printing {
    background: #fffbeb;
    border-color: #f3d796;
    color: #92400e;
  }
  .job-state.printed {
    background: #f0fdf4;
    border-color: #bbf7d0;
    color: #166534;
  }
  .job-state.error {
    background: #fef2f2;
    border-color: #fecaca;
    color: #991b1b;
  }

  .job-name {
    font-weight: 600;
    color: var(--text);
    max-width: 210px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .job-meta {
    font-size: 0.76rem;
    color: var(--text);
  }

  .job-sub {
    font-size: 0.7rem;
    color: var(--muted);
    margin-top: 2px;
  }

  .job-err {
    font-size: 0.7rem;
    color: #b91c1c;
    margin-top: 2px;
  }

  .jc-row-act {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .err-link {
    color: #b91c1c;
  }

  .jc-statusbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 6px 12px;
    background: var(--surface-alt);
    border-top: 1px solid var(--border);
    font-size: 0.7rem;
    color: var(--muted);
    flex-shrink: 0;
  }

  @media (max-width: 1120px) {
    .dock-telemetry {
      grid-template-columns: 1fr;
      gap: 10px;
    }
    .dock-vdiv {
      display: none;
    }
    .dock-toners {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }

  @media (max-width: 780px) {
    .jc-workspace {
      min-height: auto;
    }
    .dock-topbar {
      flex-direction: column;
      align-items: stretch;
      gap: 10px;
    }
    .dock-left {
      flex: none;
      width: 100%;
      gap: 6px 10px;
    }
    .dock-select {
      max-width: 100%;
      width: 100%;
    }
    .dock-actions {
      width: 100%;
      flex-wrap: wrap;
    }
    .dock-actions :global(.btn) {
      flex: 1 1 auto;
      justify-content: center;
      text-align: center;
      white-space: nowrap;
    }
    .dock-trays {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 560px) {
    .dock-toners {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .job-prog-wrap {
    margin-top: 5px;
    min-width: 132px;
  }
  .job-prog-track {
    height: 5px;
    border-radius: 999px;
    background: var(--border);
    overflow: hidden;
  }
  .job-prog-fill {
    height: 100%;
    border-radius: 999px;
    background: var(--ink);
    transition: width 0.25s ease;
  }
  .job-prog-fill.queued {
    background: #d97706;
    opacity: 0.7;
  }
</style>