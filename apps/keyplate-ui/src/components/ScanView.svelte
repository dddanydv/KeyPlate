<script lang="ts">
  import { onMount } from "svelte";
  import { reportError } from "../lib/errorCenter.svelte";
  import { t } from "../lib/i18n.svelte";
  import type { PrinterProfile } from "../lib/types";
  import {
    acquireScanPages,
    clearScanSession,
    deleteScanPage,
    exportScanSession,
    getScanSession,
    pickScanExportPath,
    probeWsdScanner,
    reorderScanPage,
    rotateScanPage,
    type ScanColorKey,
    type ScanExportFormat,
    type ScanPageDto,
    type ScanPaperKey,
    type ScanSessionSnapshot,
    type ScanSourceKey,
    type ScannerProbeDto,
  } from "../lib/scanApi";

  let { printer }: { printer: PrinterProfile | null } = $props();

  let probe = $state<ScannerProbeDto | null>(null);
  let probing = $state(false);

  let source = $state<ScanSourceKey>("platen");
  let dpi = $state<number>(300);
  let color = $state<ScanColorKey>("color");
  let paper = $state<ScanPaperKey>("a4");
  let brightness = $state<number>(0);
  let contrast = $state<number>(0);

  let session = $state<ScanSessionSnapshot>({ pages: [], total_bytes: 0 });
  let selectedPageId = $state<number | null>(null);

  let scanning = $state(false);
  let pageBusy = $state(false);
  let exporting = $state(false);
  let exportFormat = $state<ScanExportFormat>("pdf");

  let statusMsg = $state<string | null>(null);
  let errorMsg = $state<string | null>(null);

  const selectedPage = $derived<ScanPageDto | null>(
    session.pages.find((p) => p.id === selectedPageId) ??
      session.pages[session.pages.length - 1] ??
      null
  );

  const selectedIdx = $derived(
    selectedPage ? session.pages.findIndex((p) => p.id === selectedPage.id) : -1
  );

  const scanPresets: {
    labelKey: string;
    source: ScanSourceKey;
    dpi: number;
    color: ScanColorKey;
    paper: ScanPaperKey;
  }[] = [
    { labelKey: "scan.preset_doc_a4", source: "platen", dpi: 300, color: "color", paper: "a4" },
    { labelKey: "scan.preset_archive_gray", source: "platen", dpi: 200, color: "grayscale", paper: "a4" },
    { labelKey: "scan.preset_photo_600", source: "platen", dpi: 600, color: "color", paper: "a4" },
    { labelKey: "scan.preset_adf_duplex", source: "adf_duplex", dpi: 300, color: "color", paper: "a4" },
  ];

  function applyPreset(p: (typeof scanPresets)[number]) {
    source = p.source;
    dpi = p.dpi;
    color = p.color;
    paper = p.paper;
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  async function runProbe() {
    if (!printer) return;
    probing = true;
    try {
      const res = await probeWsdScanner(printer.id);
      probe = res.online
        ? res
        : { ...res, message: reportError("Scanner", res.message, false).summary };
    } catch (e) {
      probe = {
        printer_name: printer.name,
        ip: printer.ip,
        online: false,
        discovered_via_wsd: false,
        endpoint_url: `http://${printer.ip}:8080/ScannerService`,
        message: reportError("Scanner", e, false).summary,
      };
    } finally {
      probing = false;
    }
  }

  async function runAcquire(replaceSession: boolean) {
    if (!printer || scanning) return;
    scanning = true;
    errorMsg = null;
    statusMsg = null;
    const prevCount = replaceSession ? 0 : session.pages.length;

    try {
      const next = await acquireScanPages({
        printer_id: printer.id,
        source,
        dpi,
        color,
        paper,
        brightness,
        contrast,
        replace_session: replaceSession,
      });
      session = next;
      if (next.pages.length > 0) {
        selectedPageId = next.pages[next.pages.length - 1].id;
      }
      const added = Math.max(0, next.pages.length - prevCount);
      statusMsg =
        added === 1
          ? t("scan.acquired_one", { dpi })
          : t("scan.acquired_other", { count: added, dpi });
    } catch (e) {
      errorMsg = reportError("Scanner", e).summary;
    } finally {
      scanning = false;
    }
  }

  async function handleRotate(clockwise: boolean) {
    if (!selectedPage || pageBusy) return;
    pageBusy = true;
    errorMsg = null;
    try {
      session = await rotateScanPage(selectedPage.id, clockwise);
    } catch (e) {
      errorMsg = reportError("Scanner", e).summary;
    } finally {
      pageBusy = false;
    }
  }

  async function handleReorder(delta: number) {
    if (!selectedPage || pageBusy) return;
    pageBusy = true;
    errorMsg = null;
    try {
      session = await reorderScanPage(selectedPage.id, delta);
    } catch (e) {
      errorMsg = reportError("Scanner", e).summary;
    } finally {
      pageBusy = false;
    }
  }

  async function handleDelete() {
    if (!selectedPage || pageBusy) return;
    pageBusy = true;
    errorMsg = null;
    const oldIdx = selectedIdx;
    try {
      const next = await deleteScanPage(selectedPage.id);
      session = next;
      if (next.pages.length === 0) {
        selectedPageId = null;
      } else {
        const nextIdx = Math.min(oldIdx, next.pages.length - 1);
        selectedPageId = next.pages[Math.max(0, nextIdx)].id;
      }
    } catch (e) {
      errorMsg = reportError("Scanner", e).summary;
    } finally {
      pageBusy = false;
    }
  }

  async function handleClearAll() {
    if (session.pages.length === 0 || pageBusy) return;
    pageBusy = true;
    errorMsg = null;
    statusMsg = null;
    try {
      session = await clearScanSession();
      selectedPageId = null;
    } catch (e) {
      errorMsg = reportError("Scanner", e).summary;
    } finally {
      pageBusy = false;
    }
  }

  async function handleExport() {
    if (!printer || session.pages.length === 0 || exporting) return;
    errorMsg = null;
    statusMsg = null;

    const targetPath = await pickScanExportPath(exportFormat);
    if (!targetPath) return;

    exporting = true;
    try {
      const res = await exportScanSession({
        printer_id: printer.id,
        format: exportFormat,
        export_path: targetPath,
      });
      statusMsg = res.message;
    } catch (e) {
      errorMsg = reportError("Scanner", e).summary;
    } finally {
      exporting = false;
    }
  }

  onMount(async () => {
    try {
      const existing = await getScanSession();
      session = existing;
      if (existing.pages.length > 0) {
        selectedPageId = existing.pages[existing.pages.length - 1].id;
      }
    } catch {
      // ignora in preview browser
    }
    await runProbe();
  });
</script>

<section class="page wide scan-workspace">
  <div class="scan-split">
    <!-- INSPECTOR SINISTRO UNIFICATO -->
    <aside class="scan-inspector">
      <div class="insp-topbar">
        <div class="insp-device">
          <span
            class={["status-dot", { ok: !!probe?.online, err: probe && !probe.online }]}
            title={probe?.message ?? t("scan.probe_title")}
          ></span>
          <div class="insp-device-meta">
            <strong>{printer?.name ?? t("scan.no_scanner")}</strong>
            <span class="mono muted">
              {probe?.endpoint_url?.replace(/^https?:\/\//, "") ?? (printer ? `${printer.ip}:8080` : "—")}
            </span>
          </div>
        </div>

        <button
          type="button"
          class="btn secondary sm"
          disabled={probing || !printer}
          onclick={runProbe}
        >
          {probing ? "…" : t("scan.probe_btn")}
        </button>
      </div>

      {#if probe && !probe.online}
        <div class="strip-err">{probe.message}</div>
      {/if}

      <div class="insp-body">
        <div class="insp-section">
          <div class="sec-kicker">{t("scan.quick_presets")}</div>
          <div class="preset-grid">
            {#each scanPresets as p}
              <button
                type="button"
                class={[
                  "preset-btn",
                  {
                    active:
                      source === p.source &&
                      dpi === p.dpi &&
                      color === p.color &&
                      paper === p.paper,
                  },
                ]}
                onclick={() => applyPreset(p)}
              >
                {t(p.labelKey)}
              </button>
            {/each}
          </div>
        </div>

        <div class="insp-section">
          <div class="sec-kicker">{t("scan.acquisition")}</div>
          <div class="form-grid-2">
            <label class="field">
              <span>{t("scan.source")}</span>
              <select bind:value={source}>
                <option value="platen">{t("scan.source_platen")}</option>
                <option value="adf">{t("scan.source_adf")}</option>
                <option value="adf_duplex">{t("scan.source_adf_duplex")}</option>
              </select>
            </label>

            <label class="field">
              <span>{t("scan.resolution")}</span>
              <select bind:value={dpi}>
                <option value={150}>{t("scan.dpi_150")}</option>
                <option value={200}>{t("scan.dpi_200")}</option>
                <option value={300}>{t("scan.dpi_300")}</option>
                <option value={600}>{t("scan.dpi_600")}</option>
              </select>
            </label>

            <label class="field">
              <span>{t("scan.color_mode")}</span>
              <select bind:value={color}>
                <option value="color">{t("scan.color_rgb")}</option>
                <option value="grayscale">{t("scan.color_gray")}</option>
                <option value="bw">{t("scan.color_bw")}</option>
              </select>
            </label>

            <label class="field">
              <span>{t("scan.paper_size")}</span>
              <select bind:value={paper}>
                <option value="a4">{t("scan.paper_a4")}</option>
                <option value="a3">{t("scan.paper_a3")}</option>
                <option value="a5">{t("scan.paper_a5")}</option>
                <option value="letter">{t("scan.paper_letter")}</option>
                <option value="auto">{t("common.auto")}</option>
              </select>
            </label>
          </div>
        </div>

        <div class="insp-section">
          <div class="sec-head">
            <span class="sec-kicker">{t("scan.tonal_section")}</span>
            {#if brightness !== 0 || contrast !== 0}
              <button
                type="button"
                class="link-btn"
                onclick={() => {
                  brightness = 0;
                  contrast = 0;
                }}
              >
                {t("scan.reset")}
              </button>
            {/if}
          </div>

          <div class="sliders-stack">
            <label class="slider-item">
              <div class="slider-head">
                <span>{t("scan.brightness")}</span>
                <span class="mono">{brightness > 0 ? `+${brightness}` : brightness}</span>
              </div>
              <input type="range" min="-500" max="500" step="25" bind:value={brightness} />
            </label>

            <label class="slider-item">
              <div class="slider-head">
                <span>{t("scan.contrast")}</span>
                <span class="mono">{contrast > 0 ? `+${contrast}` : contrast}</span>
              </div>
              <input type="range" min="-500" max="500" step="25" bind:value={contrast} />
            </label>
          </div>
        </div>
      </div>

      {#if errorMsg}
        <div class="strip-err">{errorMsg}</div>
      {/if}
      {#if statusMsg}
        <div class="strip-ok">{statusMsg}</div>
      {/if}

      <div class="insp-footer">
        <button
          type="button"
          class="btn primary full-btn"
          disabled={scanning || !printer}
          onclick={() => runAcquire(false)}
        >
          {#if scanning}
            {t("scan.scanning")}
          {:else if session.pages.length === 0}
            {t("scan.start_scan")}
          {:else}
            {t("scan.add_page")}
          {/if}
        </button>

        {#if session.pages.length > 0}
          <button
            type="button"
            class="btn secondary sm full-btn"
            disabled={scanning || !printer}
            onclick={() => runAcquire(true)}
          >
            {t("scan.new_session")}
          </button>
        {/if}
      </div>
    </aside>

    <!-- VIEWPORT DESTRO (BANCO SCANSIONE STILE SOFT-PROOF) -->
    <div class="scan-viewport">
      <div class="vp-toolbar">
        <div class="vp-left">
          <span class="vp-title">{t("scan.workbench_title")}</span>
          <span class="vp-count mono">
            {t("scan.pages_abbr", { count: session.pages.length })}
            {#if session.total_bytes > 0}· {formatBytes(session.total_bytes)}{/if}
          </span>
        </div>

        {#if selectedPage}
          <div class="vp-tools">
            <div class="vp-seg">
              <button
                type="button"
                class="vp-tool-btn"
                disabled={pageBusy}
                title={t("scan.rotate_ccw_title")}
                onclick={() => handleRotate(false)}
              >
                ↺ 90°
              </button>
              <button
                type="button"
                class="vp-tool-btn"
                disabled={pageBusy}
                title={t("scan.rotate_cw_title")}
                onclick={() => handleRotate(true)}
              >
                ↻ 90°
              </button>
            </div>

            <div class="vp-seg">
              <button
                type="button"
                class="vp-tool-btn"
                disabled={pageBusy || selectedIdx <= 0}
                title={t("scan.move_before_title")}
                onclick={() => handleReorder(-1)}
              >
                ←
              </button>
              <button
                type="button"
                class="vp-tool-btn"
                disabled={pageBusy || selectedIdx < 0 || selectedIdx >= session.pages.length - 1}
                title={t("scan.move_after_title")}
                onclick={() => handleReorder(1)}
              >
                →
              </button>
            </div>

            <span class="vp-div" aria-hidden="true"></span>

            <button
              type="button"
              class="btn danger-ghost sm"
              disabled={pageBusy}
              onclick={handleDelete}
            >
              {t("common.delete")}
            </button>
            <button
              type="button"
              class="link-btn"
              disabled={pageBusy}
              onclick={handleClearAll}
            >
              {t("scan.clear_all")}
            </button>
          </div>
        {/if}
      </div>

      <div class="vp-canvas">
        {#if scanning && session.pages.length === 0}
          <div class="vp-empty mono">{t("scan.acquiring_wsd")}</div>
        {:else if !selectedPage}
          <div class="vp-empty">
            <div class="vp-empty-title">{t("scan.empty_title")}</div>
            <p class="muted small">
              {t("scan.empty_desc_before")} <strong>{t("scan.start_scan")}</strong>.
            </p>
          </div>
        {:else}
          <div class="page-sheet">
            <img
              class="page-img"
              src={selectedPage.preview_data_url}
              alt={t("scan.page_alt", { index: selectedPage.index })}
            />
            {#if scanning || pageBusy}
              <div class="busy-badge mono">
                {scanning ? t("scan.busy_acquiring") : t("scan.busy_updating")}
              </div>
            {/if}
          </div>
        {/if}
      </div>

      {#if session.pages.length > 0}
        <div class="vp-filmstrip" role="listbox" aria-label={t("scan.filmstrip_aria")}>
          {#each session.pages as pg (pg.id)}
            <button
              type="button"
              class={["thumb-item", { active: selectedPage?.id === pg.id }]}
              onclick={() => (selectedPageId = pg.id)}
            >
              <img src={pg.preview_data_url} alt={t("scan.thumb_alt", { index: pg.index })} />
              <span class="thumb-num mono">{pg.index}</span>
            </button>
          {/each}
        </div>
      {/if}

      <div class="vp-statusbar mono">
        {#if selectedPage}
          <span>
            {t("scan.status_page_info", {
              index: selectedPage.index,
              total: session.pages.length,
              w: selectedPage.width_px,
              h: selectedPage.height_px,
              dpi: selectedPage.dpi,
            })}
          </span>
          <span>{formatBytes(selectedPage.size_bytes)}</span>
        {:else}
          <span>{t("scan.status_ready")}</span>
          <span>{dpi} DPI · {paper.toUpperCase()}</span>
        {/if}
      </div>
    </div>
  </div>

  <!-- BARRA AZIONE INFERIORE (Stile action-bar-clean) -->
  <footer class="scan-actionbar">
    <div class="bar-left">
      <strong>{printer?.name ?? t("scan.default_scanner_name")}</strong>
      <span class="sep">·</span>
      <span class="mono muted small">
        {session.pages.length > 0
          ? session.pages.length === 1
            ? t("scan.session_pages_one", { size: formatBytes(session.total_bytes) })
            : t("scan.session_pages_other", {
                count: session.pages.length,
                size: formatBytes(session.total_bytes),
              })
          : t("scan.session_empty")}
      </span>
    </div>

    <div class="bar-right">
      <select
        class="format-select"
        aria-label={t("scan.export_format_aria")}
        bind:value={exportFormat}
      >
        <option value="pdf">{t("scan.format_pdf")}</option>
        <option value="jpeg">{t("scan.format_jpeg")}</option>
        <option value="png">{t("scan.format_png")}</option>
      </select>

      <button
        type="button"
        class="btn primary sm"
        disabled={session.pages.length === 0 || exporting || scanning}
        onclick={handleExport}
      >
        {exporting ? t("scan.exporting") : t("scan.export_btn")}
      </button>
    </div>
  </footer>
</section>

<style>
  .scan-workspace {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: calc(100vh - 44px);
    min-width: 0;
  }

  .scan-split {
    flex: 1;
    display: grid;
    grid-template-columns: 350px minmax(0, 1fr);
    gap: 12px;
    min-height: 0;
    align-items: stretch;
  }

  /* Inspector Sinistro */
  .scan-inspector {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 8px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .insp-topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 12px;
    background: var(--surface-alt);
    border-bottom: 1px solid var(--border);
  }

  .insp-device {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
  }

  .status-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--muted);
  }
  .status-dot.ok {
    background: #16a34a;
  }
  .status-dot.err {
    background: #dc2626;
  }

  .insp-device-meta {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    font-size: 0.81rem;
  }

  .insp-device-meta strong,
  .insp-device-meta span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .insp-device-meta span {
    font-size: 0.7rem;
  }

  .insp-body {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }

  .insp-section {
    padding: 12px;
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .sec-kicker {
    font-size: 0.67rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .preset-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }

  .preset-btn {
    appearance: none;
    border: 1px solid var(--border-strong);
    background: var(--surface-alt);
    color: var(--text);
    border-radius: 6px;
    padding: 6px 8px;
    font-size: 0.74rem;
    font-weight: 600;
    cursor: pointer;
    text-align: center;
  }
  .preset-btn:hover {
    border-color: var(--ink);
    background: var(--surface);
  }
  .preset-btn.active {
    background: var(--ink);
    border-color: var(--ink);
    color: #ffffff;
  }

  .form-grid-2 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 9px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .field span {
    font-size: 0.73rem;
    color: var(--muted);
    font-weight: 500;
  }

  .field select {
    width: 100%;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    padding: 6px 8px;
    font-size: 0.8rem;
    background: var(--surface);
    color: var(--text);
  }

  .sliders-stack {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .slider-item {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .slider-head {
    display: flex;
    justify-content: space-between;
    font-size: 0.73rem;
    color: var(--muted);
  }

  .insp-footer {
    padding: 11px 12px;
    background: var(--surface-alt);
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .full-btn {
    width: 100%;
  }

  .strip-err {
    padding: 7px 12px;
    background: #fef2f2;
    border-top: 1px solid #fecaca;
    border-bottom: 1px solid #fecaca;
    color: #991b1b;
    font-size: 0.74rem;
    line-height: 1.35;
  }

  .strip-ok {
    padding: 7px 12px;
    background: #f0fdf4;
    border-top: 1px solid #bbf7d0;
    border-bottom: 1px solid #bbf7d0;
    color: #166534;
    font-size: 0.74rem;
    line-height: 1.35;
  }

  /* Viewport Destro */
  .scan-viewport {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 8px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .vp-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 8px 12px;
    background: var(--surface-alt);
    border-bottom: 1px solid var(--border);
    min-height: 41px;
  }

  .vp-left {
    display: flex;
    align-items: center;
    gap: 9px;
  }

  .vp-title {
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--text);
  }

  .vp-count {
    font-size: 0.72rem;
    color: var(--muted);
  }

  .vp-tools {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .vp-seg {
    display: inline-flex;
    background: var(--border);
    border-radius: 5px;
    padding: 2px;
    gap: 2px;
  }

  .vp-tool-btn {
    appearance: none;
    border: 0;
    background: var(--surface);
    color: var(--text);
    font-size: 0.73rem;
    font-weight: 600;
    padding: 3px 8px;
    border-radius: 4px;
    cursor: pointer;
  }
  .vp-tool-btn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .vp-div {
    width: 1px;
    height: 16px;
    background: var(--border-strong);
  }

  .vp-canvas {
    flex: 1;
    background: #dbd9d2;
    min-height: 360px;
    display: grid;
    place-items: center;
    padding: 20px;
    overflow: auto;
  }

  .vp-empty {
    text-align: center;
    max-width: 340px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 0.82rem;
  }

  .vp-empty-title {
    font-weight: 700;
    font-size: 0.9rem;
    color: var(--text);
  }

  .vp-empty p {
    margin: 0;
  }

  .page-sheet {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    max-width: 100%;
  }

  .page-img {
    max-width: 100%;
    max-height: 500px;
    background: #ffffff;
    border: 1px solid #c6c3ba;
    box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
    object-fit: contain;
    display: block;
  }

  .busy-badge {
    position: absolute;
    bottom: 10px;
    right: 10px;
    background: rgba(15, 23, 42, 0.86);
    color: #ffffff;
    font-size: 0.72rem;
    padding: 4px 8px;
    border-radius: 5px;
  }

  .vp-filmstrip {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    background: var(--surface);
    border-top: 1px solid var(--border);
    overflow-x: auto;
  }

  .thumb-item {
    position: relative;
    appearance: none;
    flex-shrink: 0;
    border: 1.5px solid var(--border-strong);
    background: var(--surface-alt);
    border-radius: 5px;
    padding: 2px;
    width: 54px;
    height: 72px;
    cursor: pointer;
    overflow: hidden;
  }

  .thumb-item.active {
    border-color: var(--ink);
    box-shadow: 0 0 0 1px var(--ink);
  }

  .thumb-item img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: 3px;
    display: block;
  }

  .thumb-num {
    position: absolute;
    bottom: 3px;
    right: 3px;
    background: rgba(15, 23, 42, 0.82);
    color: #ffffff;
    font-size: 0.65rem;
    padding: 1px 4px;
    border-radius: 3px;
  }

  .vp-statusbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 12px;
    background: var(--surface-alt);
    border-top: 1px solid var(--border);
    font-size: 0.7rem;
    color: var(--muted);
  }

  /* Barra azione inferiore */
  .scan-actionbar {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 9px 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
  }

  .bar-left {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.82rem;
    flex-wrap: wrap;
  }

  .bar-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .format-select {
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    padding: 5px 9px;
    font-size: 0.79rem;
    background: var(--surface);
    color: var(--text);
  }

  @media (max-width: 960px) {
    .scan-workspace {
      min-height: auto;
    }
    .scan-split {
      grid-template-columns: 1fr;
    }
    .vp-canvas {
      min-height: 280px;
    }
  }

  @media (max-width: 520px) {
    .form-grid-2 {
      grid-template-columns: 1fr;
    }
  }
</style>