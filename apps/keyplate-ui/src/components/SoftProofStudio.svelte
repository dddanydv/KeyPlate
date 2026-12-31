<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { getAutoPreflight } from "../lib/prepressPrefs.svelte";
  import type {
    CellGeometry,
    PdfModeKey,
    PdfPreflightCheck,
    PreviewViewMode,
    PrintFileInfo,
    SoftProofResponse,
  } from "../lib/printTypes";

  let {
    fileInfo,
    proof,
    loading,
    error,
    viewMode,
    tacWarnPct,
    pdfPage,
    pdfMode,
    basicMode = false,
    vdpActive = false,
    vdpHasPos2 = false,
    vdpHasPerf = false,
    onChangeViewMode,
    onChangePdfPage,
    onPickFile,
    onPickVdpCoord,
    onChangeTacWarnPct,
  }: {
    fileInfo: PrintFileInfo | null;
    proof: SoftProofResponse | null;
    loading: boolean;
    error: string | null;
    viewMode: PreviewViewMode;
    tacWarnPct: number;
    pdfPage: number;
    pdfMode: PdfModeKey;
    basicMode?: boolean;
    vdpActive?: boolean;
    vdpHasPos2?: boolean;
    vdpHasPerf?: boolean;
    onChangeViewMode: (mode: PreviewViewMode) => void;
    onChangePdfPage: (page: number) => void;
    onPickFile: () => void;
    onPickVdpCoord?: (target: "pos1" | "pos2" | "perf", xMm: number, yMm: number) => void;
    onChangeTacWarnPct?: (pct: number) => void;
  } = $props();

  const pdfChecks = $derived<PdfPreflightCheck[]>(
    fileInfo?.kind === "pdf" && getAutoPreflight() ? (fileInfo.pdf_preflight?.checks ?? []) : []
  );

  function formatPreflightCheck(ch: PdfPreflightCheck): string {
    const val = ch.value ?? "—";
    switch (ch.code) {
      case "color_rgb": return t("preflight.check_color_rgb", { val });
      case "color_cmyk": return t("preflight.check_color_cmyk", { val });
      case "color_other": return t("preflight.check_color_other", { val });
      case "bleed_ok": return t("preflight.check_bleed_ok", { val });
      case "bleed_small": return t("preflight.check_bleed_small", { val });
      case "bleed_missing": return t("preflight.check_bleed_missing");
      case "fonts_embedded": return t("preflight.check_fonts_embedded", { val });
      case "fonts_unembedded": return t("preflight.check_fonts_unembedded", { val });
      case "transparency": return t("preflight.check_transparency");
      case "spot_colors": return t("preflight.check_spot_colors");
      case "pdfx": return t("preflight.check_pdfx", { val });
      default: return ch.value ? `${ch.code}: ${ch.value}` : ch.code;
    }
  }

  let zoomPct = $state(100);
  let vdpPickTarget = $state<"off" | "pos1" | "pos2" | "perf">("off");
  let tacGuideOpen = $state(false);

  $effect(() => {
    if (!vdpActive) {
      vdpPickTarget = "off";
    }
  });

  function stepZoom(delta: number) {
    zoomPct = Math.max(75, Math.min(300, zoomPct + delta));
  }

  function handleCanvasWheel(e: WheelEvent) {
    if (!e.ctrlKey && !e.metaKey) return;
    e.preventDefault();
    stepZoom(e.deltaY < 0 ? 25 : -25);
  }

  function handleZoomKeydown(e: KeyboardEvent) {
    if (tacGuideOpen && e.key === "Escape") {
      tacGuideOpen = false;
      return;
    }
    if (!canRenderVisual || !(e.ctrlKey || e.metaKey)) return;
    if (e.key === "+" || e.key === "=") {
      e.preventDefault();
      stepZoom(25);
    } else if (e.key === "-") {
      e.preventDefault();
      stepZoom(-25);
    } else if (e.key === "0") {
      e.preventDefault();
      zoomPct = 100;
    }
  }

  let sheetEl = $state<HTMLDivElement | null>(null);
  let vdpDrag = $state<{
    target: "pos1" | "pos2" | "perf";
    cell: CellGeometry;
    relX: number;
    relY: number;
    active: boolean;
  } | null>(null);

  $effect(() => {
    if (proof && vdpDrag && !vdpDrag.active) {
      vdpDrag = null;
    }
  });

  function cellTrimMm(c: CellGeometry, pageW: number, pageH: number) {
    return {
      tx0: (c.trim_x_pct / 100) * pageW,
      tw: (c.trim_w_pct / 100) * pageW,
      ty0: pageH * (1 - (c.trim_y_pct + c.trim_h_pct) / 100),
      th: (c.trim_h_pct / 100) * pageH,
    };
  }

  function findCellAtMm(xMm: number, yMm: number): CellGeometry | null {
    if (!proof || sheetCells.length === 0) return null;
    const g = proof.geometry;
    for (const c of sheetCells) {
      const { tx0, tw, ty0, th } = cellTrimMm(c, g.page_w_mm, g.page_h_mm);
      if (xMm >= tx0 - 0.5 && xMm <= tx0 + tw + 0.5 && yMm >= ty0 - 0.5 && yMm <= ty0 + th + 0.5) {
        return c;
      }
    }
    return sheetCells[0];
  }

  function pointerToRelMm(clientX: number, clientY: number, cell: CellGeometry) {
    if (!sheetEl || !proof) return null;
    const rect = sheetEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
    const g = proof.geometry;
    const xMm = ((clientX - rect.left) / rect.width) * g.page_w_mm;
    const yMm = ((clientY - rect.top) / rect.height) * g.page_h_mm;
    const { tx0, tw, ty0, th } = cellTrimMm(cell, g.page_w_mm, g.page_h_mm);
    return {
      relX: Math.round(Math.max(0, Math.min(tw, xMm - tx0)) * 2) / 2,
      relY: Math.round(Math.max(0, Math.min(th, yMm - ty0)) * 2) / 2,
    };
  }

  function startVdpDrag(target: "pos1" | "pos2" | "perf", e: PointerEvent) {
    if (!vdpActive || !proof || !sheetEl || !onPickVdpCoord) return;
    e.preventDefault();
    e.stopPropagation();
    const rect = sheetEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const g = proof.geometry;
    const xMm = ((e.clientX - rect.left) / rect.width) * g.page_w_mm;
    const yMm = ((e.clientY - rect.top) / rect.height) * g.page_h_mm;
    const cell = findCellAtMm(xMm, yMm);
    if (!cell) return;
    const rel = pointerToRelMm(e.clientX, e.clientY, cell);
    if (!rel) return;

    vdpDrag = { target, cell, relX: rel.relX, relY: rel.relY, active: true };
    try {
      sheetEl.setPointerCapture(e.pointerId);
    } catch {}
  }

  function handleSheetPointerDown(e: PointerEvent) {
    if (e.button !== 0 || vdpPickTarget === "off") return;
    startVdpDrag(vdpPickTarget, e);
  }

  function handleSheetPointerMove(e: PointerEvent) {
    if (!vdpDrag || !vdpDrag.active) return;
    const rel = pointerToRelMm(e.clientX, e.clientY, vdpDrag.cell);
    if (!rel) return;
    vdpDrag = { ...vdpDrag, relX: rel.relX, relY: rel.relY };
  }

  function finishVdpDrag(e: PointerEvent) {
    if (!vdpDrag || !vdpDrag.active) return;
    const { target, relX, relY } = vdpDrag;
    vdpDrag = { ...vdpDrag, active: false };
    try {
      sheetEl?.releasePointerCapture(e.pointerId);
    } catch {}
    onPickVdpCoord?.(target, relX, relY);
  }

  const liveVdpTexts = $derived.by(() => {
    const base = proof?.geometry.vdp_texts ?? [];
    if (!proof || !vdpDrag || vdpDrag.target === "perf") return base;
    const g = proof.geometry;
    return base.map((t) => {
      if ((t.target ?? "pos1") !== vdpDrag!.target) return t;
      const cell = findCellAtMm(t.x_mm, t.y_mm);
      if (!cell) return t;
      const { tx0, ty0 } = cellTrimMm(cell, g.page_w_mm, g.page_h_mm);
      return { ...t, x_mm: tx0 + vdpDrag!.relX, y_mm: ty0 + vdpDrag!.relY };
    });
  });

  const liveVdpPerfLines = $derived.by(() => {
    const base = proof?.geometry.vdp_perf_lines ?? [];
    if (!proof || !vdpDrag || vdpDrag.target !== "perf") return base;
    const g = proof.geometry;
    return base.map((pl) => {
      const cell = findCellAtMm((pl.x1_mm + pl.x2_mm) * 0.5, (pl.y1_mm + pl.y2_mm) * 0.5);
      if (!cell) return pl;
      const { tx0, tw, ty0, th } = cellTrimMm(cell, g.page_w_mm, g.page_h_mm);
      if (pl.horizontal) {
        const py = ty0 + Math.max(1, Math.min(th - 1, vdpDrag!.relY));
        return { ...pl, x1_mm: tx0, x2_mm: tx0 + tw, y1_mm: py, y2_mm: py };
      }
      const px = tx0 + Math.max(1, Math.min(tw - 1, vdpDrag!.relX));
      return { ...pl, x1_mm: px, x2_mm: px, y1_mm: ty0, y2_mm: ty0 + th };
    });
  });

  const mainModes = $derived<{ id: PreviewViewMode; label: string }[]>([
    { id: "softproof", label: t("proof.mode_softproof") },
    { id: "original", label: t("proof.mode_original") },
    { id: "tac_alert", label: t("proof.mode_tac") },
  ]);

  const plateModes: { id: PreviewViewMode; label: string; color: string }[] = [
    { id: "plate_c", label: "C", color: "#0694c6" },
    { id: "plate_m", label: "M", color: "#c81e6b" },
    { id: "plate_y", label: "Y", color: "#c99700" },
    { id: "plate_k", label: "K", color: "#1e293b" },
  ];

  let marginsVisible = $state(true);

  const canRenderVisual = $derived(
    !!fileInfo &&
      (fileInfo.kind === "image" ||
        (fileInfo.kind === "pdf" && fileInfo.pdfium_available && !fileInfo.pdf_encrypted))
  );

  const totalPdfPages = $derived(
    proof?.pdf_total_pages ?? fileInfo?.pdf_pages ?? 1
  );

  const sheetCells = $derived.by((): CellGeometry[] => {
    const g = proof?.geometry;
    if (!g) return [];
    if (g.cells && g.cells.length > 0) return g.cells;
    return [
      {
        col: 0,
        row: 0,
        clip_x_pct: g.clip_x_pct,
        clip_y_pct: g.clip_y_pct,
        clip_w_pct: g.clip_w_pct,
        clip_h_pct: g.clip_h_pct,
        draw_x_pct: g.draw_x_pct,
        draw_y_pct: g.draw_y_pct,
        draw_w_pct: g.draw_w_pct,
        draw_h_pct: g.draw_h_pct,
        trim_x_pct: Math.max(g.draw_x_pct, g.clip_x_pct),
        trim_y_pct: Math.max(g.draw_y_pct, g.clip_y_pct),
        trim_w_pct: Math.min(g.draw_w_pct, g.clip_w_pct),
        trim_h_pct: Math.min(g.draw_h_pct, g.clip_h_pct),
      },
    ];
  });

  function cellClipInset(c: CellGeometry): string {
    const left = c.clip_x_pct;
    const bottom = c.clip_y_pct;
    const right = Math.max(0, 100 - (c.clip_x_pct + c.clip_w_pct));
    const top = Math.max(0, 100 - (c.clip_y_pct + c.clip_h_pct));
    return `inset(${top.toFixed(3)}% ${right.toFixed(3)}% ${bottom.toFixed(3)}% ${left.toFixed(3)}%)`;
  }

  interface CropSegment {
    x1: number;
    y1: number;
    x2: number;
    y2: number;
  }

  const cropMarkSegments = $derived.by((): CropSegment[] => {
    const g = proof?.geometry;
    if (!g || !g.crop_marks) return [];

    const len = 4.0;
    const off = 1.5;
    const gapX = (g.gap_x_pct / 100) * g.page_w_mm;
    const gapY = (g.gap_y_pct / 100) * g.page_h_mm;
    const innerX = g.cols > 1 ? Math.max(0, Math.min(len, gapX * 0.5 - off - 0.2)) : len;
    const innerY = g.rows > 1 ? Math.max(0, Math.min(len, gapY * 0.5 - off - 0.2)) : len;

    const segs: CropSegment[] = [];
    for (const c of sheetCells) {
      const tx0 = (c.trim_x_pct / 100) * g.page_w_mm;
      const tx1 = ((c.trim_x_pct + c.trim_w_pct) / 100) * g.page_w_mm;
      const tyTop = g.page_h_mm * (1 - (c.trim_y_pct + c.trim_h_pct) / 100);
      const tyBot = g.page_h_mm * (1 - c.trim_y_pct / 100);

      const bx0 = (c.clip_x_pct / 100) * g.page_w_mm;
      const bx1 = ((c.clip_x_pct + c.clip_w_pct) / 100) * g.page_w_mm;
      const byTop = g.page_h_mm * (1 - (c.clip_y_pct + c.clip_h_pct) / 100);
      const byBot = g.page_h_mm * (1 - c.clip_y_pct / 100);

      const leftLen = c.col === 0 ? len : innerX;
      const rightLen = c.col + 1 === g.cols ? len : innerX;
      const topLen = c.row === 0 ? len : innerY;
      const botLen = c.row + 1 === g.rows ? len : innerY;

      if (leftLen >= 0.5) {
        segs.push({ x1: bx0 - off - leftLen, y1: tyTop, x2: bx0 - off, y2: tyTop });
        segs.push({ x1: bx0 - off - leftLen, y1: tyBot, x2: bx0 - off, y2: tyBot });
      }
      if (rightLen >= 0.5) {
        segs.push({ x1: bx1 + off, y1: tyTop, x2: bx1 + off + rightLen, y2: tyTop });
        segs.push({ x1: bx1 + off, y1: tyBot, x2: bx1 + off + rightLen, y2: tyBot });
      }
      if (topLen >= 0.5) {
        segs.push({ x1: tx0, y1: byTop - off - topLen, x2: tx0, y2: byTop - off });
        segs.push({ x1: tx1, y1: byTop - off - topLen, x2: tx1, y2: byTop - off });
      }
      if (botLen >= 0.5) {
        segs.push({ x1: tx0, y1: byBot + off, x2: tx0, y2: byBot + off + botLen });
        segs.push({ x1: tx1, y1: byBot + off, x2: tx1, y2: byBot + off + botLen });
      }
    }
    return segs;
  });

  const lowDpiWarn = $derived(
    fileInfo?.kind === "image" && !!proof && proof.effective_dpi < 180
  );

  function formatKb(bytes: number): string {
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }
</script>

<svelte:window onkeydown={handleZoomKeydown} />

<div class="vp-shell">
  <!-- Barra superiore singola e compatta -->
  <div class="vp-toolbar">
    {#if canRenderVisual && basicMode}
      <span class="vp-title-label">{t("proof.title_preview")}</span>
      <div class="vp-controls">
        <div class="vp-zoom" title={t("proof.zoom_title")}>
          <button
            type="button"
            class="vp-page-btn"
            aria-label={t("proof.zoom_out_aria")}
            disabled={zoomPct <= 75}
            onclick={() => stepZoom(-25)}
          >
            −
          </button>
          <button
            type="button"
            class="vp-zoom-val mono"
            title={t("proof.zoom_reset_title")}
            onclick={() => (zoomPct = 100)}
          >
            {zoomPct}%
          </button>
          <button
            type="button"
            class="vp-page-btn"
            aria-label={t("proof.zoom_in_aria")}
            disabled={zoomPct >= 300}
            onclick={() => stepZoom(25)}
          >
            +
          </button>
        </div>

        {#if totalPdfPages > 1}
          <span class="vp-div" aria-hidden="true"></span>
          <div class="vp-pager">
            <button
              type="button"
              class="vp-page-btn"
              aria-label={t("proof.prev_page_aria")}
              disabled={pdfPage <= 1 || loading}
              onclick={() => onChangePdfPage(Math.max(1, pdfPage - 1))}
            >
              ‹
            </button>
            <span class="mono vp-page-num">{pdfPage} / {totalPdfPages}</span>
            <button
              type="button"
              class="vp-page-btn"
              aria-label={t("proof.next_page_aria")}
              disabled={pdfPage >= totalPdfPages || loading}
              onclick={() => onChangePdfPage(Math.min(totalPdfPages, pdfPage + 1))}
            >
              ›
            </button>
          </div>
        {/if}
      </div>
    {:else if canRenderVisual}
      <div class="vp-controls">
        <div class="vp-seg">
          {#each mainModes as m}
            <button
              type="button"
              class={["vp-seg-btn", { active: viewMode === m.id }]}
              onclick={() => onChangeViewMode(m.id)}
            >
              {m.label}
            </button>
          {/each}
        </div>

        <span class="vp-div" aria-hidden="true"></span>

        <div class="vp-plates" title={t("proof.plates_title")}>
          {#each plateModes as p}
            <button
              type="button"
              class={["vp-plate-btn mono", { active: viewMode === p.id }]}
              style:--plate={p.color}
              onclick={() => onChangeViewMode(p.id)}
            >
              {p.label}
            </button>
          {/each}
        </div>

        <span class="vp-div" aria-hidden="true"></span>

        <button
          type="button"
          class={["vp-toggle", { active: marginsVisible }]}
          onclick={() => (marginsVisible = !marginsVisible)}
          title={t("proof.guides_title")}
        >
          {t("proof.guides_btn")}
        </button>

        <span class="vp-div" aria-hidden="true"></span>

        <div class="vp-zoom" title={t("proof.zoom_title")}>
          <button
            type="button"
            class="vp-page-btn"
            aria-label={t("proof.zoom_out_aria")}
            disabled={zoomPct <= 75}
            onclick={() => stepZoom(-25)}
          >
            −
          </button>
          <button
            type="button"
            class="vp-zoom-val mono"
            title={t("proof.zoom_reset_title")}
            onclick={() => (zoomPct = 100)}
          >
            {zoomPct}%
          </button>
          <button
            type="button"
            class="vp-page-btn"
            aria-label={t("proof.zoom_in_aria")}
            disabled={zoomPct >= 300}
            onclick={() => stepZoom(25)}
          >
            +
          </button>
        </div>
      </div>

      {#if totalPdfPages > 1}
        <div class="vp-pager">
          <button
            type="button"
            class="vp-page-btn"
            aria-label={t("proof.prev_page_aria")}
            disabled={pdfPage <= 1 || loading}
            onclick={() => onChangePdfPage(Math.max(1, pdfPage - 1))}
          >
            ‹
          </button>
          <span class="mono vp-page-num">{pdfPage} / {totalPdfPages}</span>
          <button
            type="button"
            class="vp-page-btn"
            aria-label={t("proof.next_page_aria")}
            disabled={pdfPage >= totalPdfPages || loading}
            onclick={() => onChangePdfPage(Math.min(totalPdfPages, pdfPage + 1))}
          >
            ›
          </button>
        </div>
      {/if}
    {:else}
      <span class="vp-title-label">{t("proof.title_preview")}</span>
    {/if}
  </div>

  {#if !basicMode && vdpActive && canRenderVisual}
    <div class="vp-vdp-bar">
      <span class="muted">{t("proof.vdp_prompt")}</span>
      <div class="vp-seg">
        <button
          type="button"
          class={["vp-seg-btn", { active: vdpPickTarget === "off" }]}
          onclick={() => (vdpPickTarget = "off")}
        >
          {t("proof.vdp_off")}
        </button>
        <button
          type="button"
          class={["vp-seg-btn", { active: vdpPickTarget === "pos1" }]}
          onclick={() => (vdpPickTarget = "pos1")}
        >
          {t("proof.vdp_num1")}
        </button>
        <button
          type="button"
          class={["vp-seg-btn", { active: vdpPickTarget === "pos2" }]}
          onclick={() => (vdpPickTarget = "pos2")}
        >
          {vdpHasPos2 ? t("proof.vdp_mat2") : t("proof.vdp_add_mat2")}
        </button>
        <button
          type="button"
          class={["vp-seg-btn", { active: vdpPickTarget === "perf" }]}
          onclick={() => (vdpPickTarget = "perf")}
        >
          {vdpHasPerf ? t("proof.vdp_perf") : t("proof.vdp_add_perf")}
        </button>
      </div>
    </div>
  {/if}

  <!-- Tavolo luminoso / Canvas pulito -->
  <div class={["vp-canvas", { zoomed: zoomPct > 100 }]} onwheel={handleCanvasWheel}>
    {#if !fileInfo}
      <div class="vp-empty">
        <p class="vp-empty-title">{t("proof.empty_title")}</p>
        <p class="muted">{t("proof.empty_desc")}</p>
        <button type="button" class="btn primary sm" onclick={onPickFile}>{t("proof.load_file_btn")}</button>
      </div>
    {:else if !canRenderVisual}
      <div class="vp-pdf-fallback">
        <div class="mono vp-pdf-ver">PDF {fileInfo.pdf_version ?? "?"}</div>
        <strong>{fileInfo.file_name}</strong>
        <div class="mono muted small">
          {t("print.ticket_pages_short", { count: fileInfo.pdf_pages ?? "?" })}
          {#if fileInfo.pdf_page_mm}· {fileInfo.pdf_page_mm[0]}×{fileInfo.pdf_page_mm[1]} mm{/if}
          · {formatKb(fileInfo.size_bytes)}
        </div>
        {#if fileInfo.pdf_encrypted}
          <div class="vp-inline-err">{t("proof.pdf_encrypted_err")}</div>
        {:else}
          <p class="muted small">{t("proof.pdf_no_preview")}</p>
        {/if}
      </div>
    {:else}
      <div class="sheet-wrap">
        {#if proof}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            bind:this={sheetEl}
            class={[
              "vp-sheet",
              { picking: vdpPickTarget !== "off", dragging: !!vdpDrag?.active, zoomed: zoomPct > 100 },
            ]}
            style:aspect-ratio={`${proof.geometry.page_w_mm} / ${proof.geometry.page_h_mm}`}
            style:width={zoomPct !== 100 ? `${Math.round((425 * zoomPct) / 100)}px` : undefined}
            onpointerdown={handleSheetPointerDown}
            onpointermove={handleSheetPointerMove}
            onpointerup={finishVdpDrag}
            onpointercancel={finishVdpDrag}
          >
            {#if proof.geometry.full_sheet_rendered}
              <img
                class="sheet-img"
                src={proof.data_url}
                alt="Anteprima foglio imposto"
                style:left={`${proof.geometry.draw_x_pct}%`}
                style:bottom={`${proof.geometry.draw_y_pct}%`}
                style:width={`${proof.geometry.draw_w_pct}%`}
                style:height={`${proof.geometry.draw_h_pct}%`}
              />
            {:else}
              {#each sheetCells as cell (`${cell.row}-${cell.col}`)}
                <div class="sheet-clip-layer" style:clip-path={cellClipInset(cell)}>
                  <img
                    class="sheet-img"
                    src={proof.data_url}
                    alt="Anteprima documento"
                    style:left={`${cell.draw_x_pct}%`}
                    style:bottom={`${cell.draw_y_pct}%`}
                    style:width={`${cell.draw_w_pct}%`}
                    style:height={`${cell.draw_h_pct}%`}
                  />
                </div>
              {/each}
            {/if}

            {#if cropMarkSegments.length > 0 || proof.geometry.fold_marks || (proof.geometry.vdp_texts?.length ?? 0) > 0 || (proof.geometry.vdp_perf_lines?.length ?? 0) > 0 || (marginsVisible && proof.geometry.bleed_mm > 0.05)}
              <svg
                class="sheet-marks-svg"
                viewBox={`0 0 ${proof.geometry.page_w_mm} ${proof.geometry.page_h_mm}`}
                preserveAspectRatio="none"
                aria-hidden="true"
              >
                {#if proof.geometry.fold_marks}
                  {#if marginsVisible}
                    <line
                      x1={proof.geometry.page_w_mm * 0.5}
                      y1={(proof.geometry.clip_y_pct / 100) * proof.geometry.page_h_mm}
                      x2={proof.geometry.page_w_mm * 0.5}
                      y2={proof.geometry.page_h_mm * (1 - proof.geometry.clip_y_pct / 100)}
                      stroke="#0284c7"
                      stroke-width="0.9"
                      stroke-dasharray="4 3"
                      vector-effect="non-scaling-stroke"
                    />
                  {/if}
                  <line
                    x1={proof.geometry.page_w_mm * 0.5}
                    y1={Math.max(0.5, (proof.geometry.clip_y_pct / 100) * proof.geometry.page_h_mm - 5.5)}
                    x2={proof.geometry.page_w_mm * 0.5}
                    y2={Math.max(1.0, (proof.geometry.clip_y_pct / 100) * proof.geometry.page_h_mm - 1.5)}
                    stroke="#111111"
                    stroke-width="1"
                    stroke-dasharray="2 1.5"
                    vector-effect="non-scaling-stroke"
                  />
                  <line
                    x1={proof.geometry.page_w_mm * 0.5}
                    y1={Math.min(proof.geometry.page_h_mm - 1.0, proof.geometry.page_h_mm * (1 - proof.geometry.clip_y_pct / 100) + 1.5)}
                    x2={proof.geometry.page_w_mm * 0.5}
                    y2={Math.min(proof.geometry.page_h_mm - 0.5, proof.geometry.page_h_mm * (1 - proof.geometry.clip_y_pct / 100) + 5.5)}
                    stroke="#111111"
                    stroke-width="1"
                    stroke-dasharray="2 1.5"
                    vector-effect="non-scaling-stroke"
                  />
                {/if}
                {#if marginsVisible && proof.geometry.bleed_mm > 0.05}
                  {#each sheetCells as cell (`trim-${cell.row}-${cell.col}`)}
                    <rect
                      x={(cell.trim_x_pct / 100) * proof.geometry.page_w_mm}
                      y={proof.geometry.page_h_mm * (1 - (cell.trim_y_pct + cell.trim_h_pct) / 100)}
                      width={(cell.trim_w_pct / 100) * proof.geometry.page_w_mm}
                      height={(cell.trim_h_pct / 100) * proof.geometry.page_h_mm}
                      fill="none"
                      stroke="#0891b2"
                      stroke-width="0.8"
                      stroke-dasharray="3 2"
                      vector-effect="non-scaling-stroke"
                    />
                  {/each}
                {/if}
                {#each cropMarkSegments as seg}
                  <line
                    x1={seg.x1}
                    y1={seg.y1}
                    x2={seg.x2}
                    y2={seg.y2}
                    stroke="#111111"
                    stroke-width="0.9"
                    vector-effect="non-scaling-stroke"
                  />
                {/each}
                {#each liveVdpPerfLines as pl}
                  <line
                    x1={pl.x1_mm}
                    y1={pl.y1_mm}
                    x2={pl.x2_mm}
                    y2={pl.y2_mm}
                    stroke={pl.color_hex ?? "#111111"}
                    stroke-width={pl.stroke_width_pt ?? 0.8}
                    opacity={pl.opacity ?? 1}
                    stroke-dasharray="2.5 2"
                    vector-effect="non-scaling-stroke"
                  />
                  {#if vdpActive}
                    <line
                      class={["vdp-hit-perf", { horiz: pl.horizontal }]}
                      x1={pl.x1_mm}
                      y1={pl.y1_mm}
                      x2={pl.x2_mm}
                      y2={pl.y2_mm}
                      stroke="transparent"
                      stroke-width="10"
                      vector-effect="non-scaling-stroke"
                      onpointerdown={(e) => startVdpDrag("perf", e)}
                    />
                  {/if}
                {/each}
                {#each liveVdpTexts as t}
                  <text
                    class={{ "vdp-drag-text": vdpActive }}
                    x={t.x_mm}
                    y={t.y_mm}
                    font-size={t.font_size_mm}
                    font-family={t.font_family}
                    font-weight="700"
                    fill={t.color_hex}
                    text-anchor="middle"
                    dominant-baseline="central"
                    transform={t.rotation_deg !== 0 ? `rotate(${t.rotation_deg} ${t.x_mm} ${t.y_mm})` : undefined}
                    onpointerdown={(e) => startVdpDrag(t.target ?? "pos1", e)}
                  >
                    {t.text}
                  </text>
                {/each}
              </svg>
            {/if}

            {#if marginsVisible}
              <div
                class="sheet-margin-guide"
                style:left={`${proof.geometry.clip_x_pct}%`}
                style:bottom={`${proof.geometry.clip_y_pct}%`}
                style:width={`${proof.geometry.clip_w_pct}%`}
                style:height={`${proof.geometry.clip_h_pct}%`}
              ></div>
            {/if}

            {#if loading}
              <div class="stage-overlay mono">{t("proof.updating")}</div>
            {/if}
            {#if vdpDrag?.active}
              <div class="vdp-drag-hud mono">
                {vdpDrag.target === "pos1"
                  ? t("proof.vdp_num1")
                  : vdpDrag.target === "pos2"
                    ? t("proof.vdp_mat2")
                    : t("proof.vdp_perf_full")}
                · X {vdpDrag.relX.toFixed(1)} · Y {vdpDrag.relY.toFixed(1)} mm
              </div>
            {/if}
          </div>
        {:else if loading}
          <div class="vp-empty mono">{t("proof.rendering")}</div>
        {/if}
      </div>
    {/if}
  </div>

  <!-- Eventuali avvisi tecnici compatti (1 riga) -->
  {#if error}
    <div class="vp-strip err">{error}</div>
  {/if}

  {#if proof && !proof.geometry.fits_on_sheet}
    <div class="vp-strip err">
      {t("proof.grid_overflow_err", {
        cols: proof.geometry.cols,
        rows: proof.geometry.rows,
        w: proof.geometry.trim_w_mm.toFixed(1),
        h: proof.geometry.trim_h_mm.toFixed(1),
      })}
    </div>
  {/if}

  {#if !basicMode && viewMode === "tac_alert" && canRenderVisual}
    <div class="vp-strip tac tac-heatbar">
      <div class="tac-legend">
        <span class="tac-key"><i class="sw-amber"></i>{t("preflight.tac_legend_approach")}</span>
        <span class="tac-key"><i class="sw-red"></i>{t("preflight.tac_legend_over", { pct: tacWarnPct })}</span>
        <span class="tac-key"><i class="sw-mag"></i>{t("preflight.tac_legend_crit")}</span>
        {#if proof && (proof.pixels_over_warn_tac_pct ?? 0) > 0}
          <span class="mono tac-area-pill">
            {t("preflight.tac_area_over", { area: (proof.pixels_over_warn_tac_pct ?? 0).toFixed(1) })}
          </span>
        {/if}
      </div>
      <div class="tac-right-tools">
        {#if onChangeTacWarnPct}
          <label class="tac-slider-inline">
            <span class="mono">{tacWarnPct}%</span>
            <input
              type="range"
              min="240"
              max="340"
              step="5"
              aria-label={t("preflight.tac_threshold_label")}
              value={tacWarnPct}
              oninput={(e) => onChangeTacWarnPct(Number(e.currentTarget.value))}
            />
          </label>
        {/if}
        <button
          type="button"
          class="tac-help-btn"
          title={t("tac_guide.open_title")}
          onclick={() => (tacGuideOpen = true)}
        >
          ? {t("tac_guide.open_btn")}
        </button>
      </div>
    </div>
  {/if}

  {#if !basicMode && pdfChecks.length > 0}
    <div class="vp-strip pf-bar">
      <span class="pf-title">{t("preflight.title")}</span>
      <div class="pf-chips">
        {#each pdfChecks as ch (ch.code)}
          <span class={["pf-chip", ch.severity]}>{formatPreflightCheck(ch)}</span>
        {/each}
      </div>
    </div>
  {/if}

  {#if proof && canRenderVisual && (proof.preflight.severity === "warn" || lowDpiWarn)}
    <div class="vp-strip warn">
      {#if lowDpiWarn}
        <span>{t("proof.low_dpi_warn", { dpi: Math.round(proof.effective_dpi) })}</span>
      {:else}
        <span>{proof.preflight.summary}</span>
      {/if}
    </div>
  {/if}

  <!-- Status bar tecnica singola in fondo -->
  {#if proof && canRenderVisual}
    <div class="vp-statusbar mono">
      <div class="vp-stat-left">
        <span>{proof.geometry.page_w_mm.toFixed(0)}×{proof.geometry.page_h_mm.toFixed(0)} mm</span>
        {#if proof.geometry.cols * proof.geometry.rows > 1}
          <span class="sep">·</span>
          <span>{proof.geometry.cols}×{proof.geometry.rows} ({proof.geometry.cols * proof.geometry.rows}/f)</span>
        {/if}
        {#if !basicMode && proof.geometry.trim_w_mm > 0}
          <span class="sep">·</span>
          <span>
            {t("proof.status_trim")} {proof.geometry.trim_w_mm.toFixed(1)}×{proof.geometry.trim_h_mm.toFixed(1)}
            {#if proof.geometry.bleed_mm > 0.05}(+{proof.geometry.bleed_mm.toFixed(1)}){/if}
          </span>
        {/if}
        {#if fileInfo?.kind === "image"}
          <span class="sep">·</span>
          <span class={{ "low-dpi": proof.effective_dpi < 180 }}>
            {Math.round(proof.effective_dpi)} DPI
          </span>
        {:else if !basicMode && fileInfo?.kind === "pdf"}
          <span class="sep">·</span>
          <span>{pdfMode === "rip" ? "RIP ICC" : "PJL"}</span>
        {/if}
        {#if proof.geometry.sheet_label}
          <span class="sep">·</span>
          <strong class="back-tag">{proof.geometry.sheet_label}</strong>
        {:else if proof.geometry.is_back_side}
          <span class="sep">·</span>
          <strong class="back-tag">{t("proof.status_back")}</strong>
        {/if}
      </div>

      {#if !basicMode}
        <div class="vp-stat-right">
          <span class="ink-dot"><i style:background="#0694c6"></i>{proof.stats.avg_c_pct.toFixed(0)}%</span>
          <span class="ink-dot"><i style:background="#c81e6b"></i>{proof.stats.avg_m_pct.toFixed(0)}%</span>
          <span class="ink-dot"><i style:background="#c99700"></i>{proof.stats.avg_y_pct.toFixed(0)}%</span>
          <span class="ink-dot"><i style:background="#1e293b"></i>{proof.stats.avg_k_pct.toFixed(0)}%</span>
          <span class="sep">|</span>
          <button
            type="button"
            class={["tac-stat-btn mono", { "warn-text": proof.stats.max_tac_pct > tacWarnPct + 1 }]}
            title={t("tac_guide.open_title")}
            onclick={() => (tacGuideOpen = true)}
          >
            TAC {proof.stats.max_tac_pct.toFixed(0)}% ?
          </button>
        </div>
      {/if}
    </div>
  {/if}
</div>

{#if tacGuideOpen}
  <div class="tac-modal-layer">
    <button
      type="button"
      class="tac-modal-scrim"
      aria-label={t("common.close")}
      onclick={() => (tacGuideOpen = false)}
    ></button>
    <div class="tac-modal" role="dialog" aria-modal="true" aria-label={t("tac_guide.modal_title")}>
      <header class="tac-m-head">
        <strong>{t("tac_guide.modal_title")}</strong>
        <button type="button" class="btn secondary sm" onclick={() => (tacGuideOpen = false)}>
          {t("common.close")}
        </button>
      </header>
      <div class="tac-m-body">
        <section class="tac-m-sec">
          <h4>{t("tac_guide.what_title")}</h4>
          <p>{t("tac_guide.what_body")}</p>
        </section>

        <section class="tac-m-sec">
          <h4>{t("tac_guide.colors_title")}</h4>
          <div class="tac-swatch-grid">
            <div class="tac-sw-row">
              <i class="sw-box sw-gray"></i>
              <div><strong>{t("tac_guide.col_gray_name")}</strong><span>{t("tac_guide.col_gray_desc")}</span></div>
            </div>
            <div class="tac-sw-row">
              <i class="sw-box sw-amber"></i>
              <div><strong>{t("tac_guide.col_amber_name")}</strong><span>{t("tac_guide.col_amber_desc")}</span></div>
            </div>
            <div class="tac-sw-row">
              <i class="sw-box sw-red"></i>
              <div><strong>{t("tac_guide.col_red_name")}</strong><span>{t("tac_guide.col_red_desc")}</span></div>
            </div>
            <div class="tac-sw-row">
              <i class="sw-box sw-mag"></i>
              <div><strong>{t("tac_guide.col_mag_name")}</strong><span>{t("tac_guide.col_mag_desc")}</span></div>
            </div>
          </div>
        </section>

        <section class="tac-m-sec">
          <h4>{t("tac_guide.controls_title")}</h4>
          <div class="tac-two-col">
            <div class="tac-info-box">
              <strong>{t("tac_guide.ctrl_slider_title")}</strong>
              <p>{t("tac_guide.ctrl_slider_body")}</p>
            </div>
            <div class="tac-info-box">
              <strong>{t("tac_guide.ctrl_rip_title")}</strong>
              <p>{t("tac_guide.ctrl_rip_body")}</p>
            </div>
          </div>
        </section>

        <section class="tac-m-sec">
          <h4>{t("tac_guide.values_title")}</h4>
          <div class="tac-rec-list">
            <div class="tac-rec-row">
              <span>{t("tac_guide.val_coated")}</span>
              <strong class="mono">{t("tac_guide.val_coated_pct")}</strong>
            </div>
            <div class="tac-rec-row">
              <span>{t("tac_guide.val_uncoated")}</span>
              <strong class="mono">{t("tac_guide.val_uncoated_pct")}</strong>
            </div>
            <div class="tac-rec-row">
              <span>{t("tac_guide.val_special")}</span>
              <strong class="mono">{t("tac_guide.val_special_pct")}</strong>
            </div>
          </div>
        </section>
      </div>
    </div>
  </div>
{/if}

<style>
  .vp-shell {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    position: sticky;
    top: 0;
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

  .vp-title-label {
    font-size: 0.72rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .vp-controls {
  display: flex;
  align-items: center;
  gap: 5px;
  flex-wrap: wrap;
  }

  .vp-seg {
    display: inline-flex;
    background: var(--border);
    border-radius: 6px;
    padding: 2px;
    gap: 2px;
  }

  .vp-seg-btn {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 0.74rem;
    font-weight: 600;
    padding: 3px 8px;
    border-radius: 4px;
    cursor: pointer;
  }
  .vp-seg-btn.active {
    background: var(--surface);
    color: var(--ink);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.07);
  }

  .vp-div {
    width: 1px;
    height: 16px;
    background: var(--border-strong);
  }

  .vp-plates {
    display: inline-flex;
    gap: 3px;
  }

  .vp-plate-btn {
    width: 23px;
    height: 23px;
    border-radius: 5px;
    border: 1px solid var(--border-strong);
    background: var(--surface);
    color: var(--plate);
    font-size: 0.72rem;
    font-weight: 800;
    cursor: pointer;
    padding: 0;
  }
  .vp-plate-btn.active {
    background: var(--plate);
    border-color: var(--plate);
    color: #ffffff;
  }

  .vp-toggle {
    appearance: none;
    border: 1px solid var(--border-strong);
    background: var(--surface);
    color: var(--muted);
    border-radius: 5px;
    padding: 3px 8px;
    font-size: 0.73rem;
    font-weight: 600;
    cursor: pointer;
  }
  .vp-toggle.active {
    border-color: var(--ink);
    background: var(--ink);
    color: #ffffff;
  }

  .vp-pager {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .vp-page-btn {
    appearance: none;
    width: 24px;
    height: 24px;
    border-radius: 5px;
    border: 1px solid var(--border-strong);
    background: var(--surface);
    color: var(--text);
    font-size: 0.9rem;
    line-height: 1;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .vp-page-btn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .vp-page-num {
    font-size: 0.74rem;
    color: var(--text);
    min-width: 38px;
    text-align: center;
  }

  .vp-canvas {
    background: #dbd9d2;
    min-height: 490px;
    display: grid;
    place-items: center;
    padding: 24px;
    overflow: hidden;
  }

  .vp-sheet {
    position: relative;
    width: min(100%, 425px);
    max-height: 580px;
    background: #ffffff;
    box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
    border: 1px solid #c6c3ba;
    overflow: hidden;
  }

  .vp-empty {
    max-width: 320px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    font-size: 0.82rem;
  }

  .vp-empty-title {
    margin: 0;
    font-weight: 700;
    font-size: 0.92rem;
  }

  .vp-empty p {
    margin: 0;
  }

  .vp-pdf-fallback {
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    padding: 18px 20px;
    max-width: 340px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .vp-pdf-ver {
    font-size: 0.72rem;
    font-weight: 700;
    color: #991b1b;
  }

  .vp-inline-err {
    font-size: 0.76rem;
    color: #991b1b;
    padding-top: 4px;
  }

  .vp-strip {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    font-size: 0.75rem;
    border-top: 1px solid var(--border);
  }
  .vp-strip.err {
    background: #fef2f2;
    color: #991b1b;
  }
  .vp-strip.warn {
    background: #fffdf4;
    color: #92400e;
  }
  .vp-strip.tac {
    background: #faf9f6;
    color: var(--text);
  }
  .tac-heatbar {
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px 12px;
  }
  .tac-legend {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .tac-key {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 0.72rem;
    font-weight: 600;
  }
  .tac-key i {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    display: inline-block;
  }
  .sw-amber { background: #f59e0b; }
  .sw-red { background: #eb3830; }
  .sw-mag { background: #e6007e; }
  .tac-area-pill {
    font-size: 0.7rem;
    font-weight: 700;
    padding: 1px 7px;
    border-radius: 999px;
    background: #fef2f2;
    color: #991b1b;
    border: 1px solid #fecaca;
  }
  .tac-slider-inline {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 0.72rem;
    font-weight: 700;
  }
  .tac-slider-inline input {
    width: 92px;
    accent-color: #151618;
  }
  .pf-bar {
    background: var(--surface);
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px 10px;
  }
  .pf-title {
    font-size: 0.67rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }
  .pf-chips {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
  }
  .pf-chip {
    font-size: 0.69rem;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--surface-alt);
    color: var(--text);
  }
  .pf-chip.ok { background: #f0fdf4; border-color: #bbf7d0; color: #166534; }
  .pf-chip.warn { background: #fffbeb; border-color: #fde68a; color: #92400e; }
  .pf-chip.info { background: #f0f9ff; border-color: #bae6fd; color: #075985; }
  .tac-right-tools {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .tac-help-btn {
    appearance: none;
    border: 1px solid var(--border-strong);
    background: var(--surface);
    color: var(--text);
    border-radius: 6px;
    padding: 2px 8px;
    font-size: 0.71rem;
    font-weight: 600;
    cursor: pointer;
  }
  .tac-help-btn:hover { border-color: var(--ink); background: var(--surface-alt); }
  .tac-stat-btn {
    appearance: none;
    border: 0;
    background: transparent;
    color: inherit;
    font-size: inherit;
    padding: 1px 4px;
    border-radius: 4px;
    cursor: pointer;
  }
  .tac-stat-btn:hover { background: var(--border); }
  .tac-modal-layer {
    position: fixed;
    inset: 0;
    z-index: 8600;
    display: grid;
    place-items: center;
    padding: 18px;
  }
  .tac-modal-scrim {
    position: fixed;
    inset: 0;
    border: 0;
    background: rgba(15, 16, 18, 0.44);
    backdrop-filter: blur(6px);
    -webkit-backdrop-filter: blur(6px);
    cursor: default;
  }
  .tac-modal {
    position: relative;
    z-index: 1;
    width: min(640px, 100%);
    max-height: 86vh;
    background: rgba(255, 255, 255, 0.96);
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    box-shadow: 0 24px 64px rgba(15, 23, 42, 0.28);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .tac-m-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 12px 16px;
    background: var(--surface-alt);
    border-bottom: 1px solid var(--border);
    font-size: 0.9rem;
  }
  .tac-m-body {
    padding: 16px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .tac-m-sec { display: flex; flex-direction: column; gap: 6px; }
  .tac-m-sec h4 {
    margin: 0;
    font-size: 0.72rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }
  .tac-m-sec p { margin: 0; font-size: 0.81rem; line-height: 1.48; color: var(--text); }
  .tac-swatch-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
  .tac-sw-row {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-alt);
    font-size: 0.77rem;
  }
  .tac-sw-row div { display: flex; flex-direction: column; gap: 2px; }
  .tac-sw-row span { color: var(--muted); font-size: 0.73rem; line-height: 1.35; }
  .sw-box { width: 12px; height: 12px; border-radius: 3px; flex-shrink: 0; margin-top: 2px; display: block; }
  .sw-gray { background: #a1a1aa; }
  .tac-two-col { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
  .tac-info-box {
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-alt);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.78rem;
  }
  .tac-info-box p { font-size: 0.75rem; color: var(--muted); }
  .tac-rec-list { display: flex; flex-direction: column; gap: 5px; }
  .tac-rec-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 7px 10px;
    border: 1px solid var(--border);
    border-radius: 7px;
    background: var(--surface-alt);
    font-size: 0.79rem;
  }
  @media (max-width: 600px) {
    .tac-swatch-grid,
    .tac-two-col { grid-template-columns: 1fr; }
  }

  .vp-statusbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 7px 12px;
    background: var(--surface-alt);
    border-top: 1px solid var(--border);
    font-size: 0.72rem;
    color: var(--muted);
  }

  .vp-stat-left,
  .vp-stat-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .ink-dot {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text);
  }

  .ink-dot i {
    width: 7px;
    height: 7px;
    border-radius: 1.5px;
    display: inline-block;
  }

  .low-dpi {
    color: #b91c1c;
    font-weight: 700;
  }

  @media (max-width: 980px) {
    .vp-shell {
      position: static;
    }
    .vp-canvas {
      min-height: 340px;
      padding: 16px;
    }
  }
  .back-tag {
    color: var(--ink);
  }
  .vp-zoom {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }

  .vp-zoom-val {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: 0.72rem;
    font-weight: 600;
    min-width: 38px;
    text-align: center;
    cursor: pointer;
    padding: 2px 3px;
    border-radius: 4px;
  }
  .vp-zoom-val:hover {
    background: var(--border);
  }

  .vp-vdp-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    padding: 6px 12px;
    font-size: 0.73rem;
    background: var(--surface);
    border-bottom: 1px solid var(--border);
  }

  .vp-canvas.zoomed {
    overflow: auto;
    place-items: start center;
    max-height: 640px;
  }

  .vp-sheet.zoomed {
    max-height: none;
    flex-shrink: 0;
  }

  .vp-sheet.picking {
    cursor: crosshair;
  }
  .vp-sheet.dragging {
    cursor: grabbing;
    user-select: none;
  }

  .vdp-drag-text {
    pointer-events: all;
    cursor: grab;
    user-select: none;
  }

  .vdp-hit-perf {
    pointer-events: stroke;
    cursor: ew-resize;
  }

  .vdp-hit-perf.horiz {
    cursor: ns-resize;
  }

  .vdp-drag-hud {
    position: absolute;
    left: 8px;
    bottom: 8px;
    padding: 4px 8px;
    border-radius: 5px;
    background: rgba(15, 23, 42, 0.88);
    color: #ffffff;
    font-size: 0.72rem;
    pointer-events: none;
    z-index: 6;
  }
</style>