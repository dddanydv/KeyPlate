<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { isTauriRuntime } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { downloadAndInstallUpdate, type UpdateCheckDto } from "../lib/settingsApi";
  import { skipUpdateVersion } from "../lib/updater.svelte";

  interface ProgressState {
    downloaded: number;
    total: number;
    percent: number;
    stage: "idle" | "downloading" | "installing" | "done" | "error";
    error?: string;
  }

  let {
    info,
    onClose,
  }: {
    info: UpdateCheckDto;
    onClose: () => void;
  } = $props();

  let busy = $state(false);
  let statusMsg = $state<string | null>(null);
  let errMsg = $state<string | null>(null);
  let progress = $state<ProgressState>({
    downloaded: 0,
    total: 0,
    percent: 0,
    stage: "idle",
  });

  const highlights = $derived.by(() => {
    const raw = (info.releaseNotes ?? "").trim();
    if (!raw) return [t("updater.default_notes")];
    const lines = raw
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l.length > 0 && !l.startsWith("#") && !l.startsWith("**Full Changelog**"))
      .map((l) =>
        l
          .replace(/^[-*+]\s+/, "")
          .replace(/\*\*(.*?)\*\*/g, "$1")
          .replace(/`([^`]+)`/g, "$1")
          .replace(/\s+by\s+@\S+\s+in\s+https?:\/\/\S+$/i, "")
          .trim()
      )
      .filter(Boolean);
    return lines.length > 0 ? lines.slice(0, 6) : [t("updater.default_notes")];
  });

  function formatMb(bytes: number): string {
    if (!bytes || bytes <= 0) return "";
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  async function openReleasesPage() {
    const url = info.releaseUrl || "https://github.com/dddanydv/KeyPlate/releases";
    if (isTauriRuntime()) {
      await openUrl(url).catch(() => window.open(url, "_blank"));
    } else {
      window.open(url, "_blank", "noopener");
    }
  }

  async function handleDownloadInstall() {
    if (!info.asset) {
      await openReleasesPage();
      return;
    }
    busy = true;
    errMsg = null;
    statusMsg = null;
    progress = {
      downloaded: 0,
      total: info.asset.size,
      percent: 0,
      stage: "downloading",
    };
    try {
      const res = await downloadAndInstallUpdate(info.asset);
      statusMsg = res.message;
      if (res.mode !== "android_native") {
        progress = {
          downloaded: info.asset.size,
          total: info.asset.size,
          percent: 100,
          stage: "done",
        };
        busy = false;
      }
    } catch (e) {
      errMsg = String(e);
      progress = { ...progress, stage: "error", error: errMsg };
      busy = false;
    }
  }

  onMount(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;

    const applyProgress = (p: {
      downloaded?: number;
      total?: number;
      percent?: number;
      stage?: string;
      error?: string;
    }) => {
      if (disposed) return;
      if (p.stage === "error") {
        errMsg = p.error || t("updater.download_error");
        progress = { ...progress, stage: "error", error: errMsg };
        busy = false;
        return;
      }
      const stage =
        p.stage === "installing"
          ? "installing"
          : p.stage === "done"
            ? "done"
            : "downloading";
      progress = {
        downloaded: p.downloaded ?? progress.downloaded,
        total: p.total ?? progress.total,
        percent: p.percent ?? progress.percent,
        stage,
      };
      if (stage === "installing") {
        statusMsg = t("updater.launching_installer");
        busy = false;
      }
    };

    const onAndroidProgress = (ev: Event) => {
      const detail = (ev as CustomEvent).detail;
      if (detail) applyProgress(detail);
    };
    window.addEventListener("keyplate-update-progress", onAndroidProgress);

    if (isTauriRuntime()) {
      listen<{ downloaded: number; total: number; percent: number; stage: string }>(
        "keyplate://update-progress",
        (event) => applyProgress(event.payload)
      )
        .then((fn) => {
          if (disposed) fn();
          else unlisten = fn;
        })
        .catch(() => {});
    }

    return () => {
      disposed = true;
      window.removeEventListener("keyplate-update-progress", onAndroidProgress);
      unlisten?.();
    };
  });
</script>

<div class="upd-backdrop" role="dialog" aria-modal="true" aria-label={t("updater.title")}>
  <div class="upd-card">
    <div class="upd-cmyk-bar" aria-hidden="true">
      <i class="c"></i><i class="m"></i><i class="y"></i><i class="k"></i>
    </div>

    <div class="upd-head">
      <div class="upd-logo-ring" aria-hidden="true">
        <img src="/keyplate-icon.png" alt="" class="upd-logo" />
      </div>

      <div class="upd-title-col">
        <span class="upd-kicker mono">{t("updater.kicker")}</span>
        <h2>{t("updater.title")}</h2>
        <div class="upd-ver-row mono">
          <span class="ver-old">v{info.currentVersion.replace(/^v/i, "")}</span>
          <span class="ver-arr" aria-hidden="true">→</span>
          <span class="ver-new">{info.latestVersion}</span>
          {#if info.asset?.size}
            <span class="ver-size">{formatMb(info.asset.size)}</span>
          {/if}
        </div>
      </div>

      <button type="button" class="upd-close" aria-label={t("common.close")} onclick={onClose}>
        ✕
      </button>
    </div>

    <div class="upd-body">
      <span class="upd-sub">{t("updater.whats_new")}</span>
      <ul class="upd-notes">
        {#each highlights as line, idx (idx)}
          <li>{line}</li>
        {/each}
      </ul>

      {#if progress.stage === "downloading" || progress.stage === "installing" || progress.stage === "done"}
        <div class="upd-progress-box">
          <div class="upd-prog-head">
            <span>
              {progress.stage === "downloading"
                ? t("updater.downloading")
                : t("updater.launching_installer")}
            </span>
            <span class="mono">
              {#if progress.percent > 0}
                {progress.percent}%
              {/if}
              {#if progress.downloaded > 0 && progress.total > 0}
                · {formatMb(progress.downloaded)} / {formatMb(progress.total)}
              {/if}
            </span>
          </div>
          <div class="upd-prog-track">
            <div
              class={["upd-prog-fill", { indeterminate: progress.stage === "downloading" && progress.percent === 0 }]}
              style:width={progress.percent > 0 ? `${progress.percent}%` : undefined}
            ></div>
          </div>
        </div>
      {/if}

      {#if statusMsg}
        <div class="upd-banner ok">{statusMsg}</div>
      {/if}
      {#if errMsg}
        <div class="upd-banner err">{errMsg}</div>
      {/if}
    </div>

    <div class="upd-foot">
      <button
        type="button"
        class="upd-link"
        onclick={() => info.latestVersion && skipUpdateVersion(info.latestVersion)}
      >
        {t("updater.skip_version")}
      </button>

      <div class="upd-actions">
        <button type="button" class="btn secondary sm" onclick={openReleasesPage}>
          {t("updater.open_github")}
        </button>
        <button
          type="button"
          class="btn primary sm"
          disabled={busy}
          onclick={handleDownloadInstall}
        >
          {busy
            ? t("updater.downloading")
            : info.asset
              ? t("updater.download_install")
              : t("updater.open_github")}
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .upd-backdrop {
    position: fixed;
    inset: 0;
    z-index: 9200;
    background: rgba(15, 18, 26, 0.56);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
    display: grid;
    place-items: center;
    padding: 18px;
    animation: upd-fade 0.22s ease;
  }

  @keyframes upd-fade {
    from { opacity: 0; }
    to { opacity: 1; }
  }

  .upd-card {
    width: min(490px, 100%);
    background: #ffffff;
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    box-shadow: 0 28px 68px -16px rgba(15, 23, 42, 0.34);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    animation: upd-pop 0.28s cubic-bezier(0.22, 1, 0.36, 1);
  }

  @keyframes upd-pop {
    from { opacity: 0; transform: translateY(14px) scale(0.97); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }

  .upd-cmyk-bar {
    height: 3px;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
  }
  .upd-cmyk-bar .c { background: #0095d9; }
  .upd-cmyk-bar .m { background: #d11572; }
  .upd-cmyk-bar .y { background: #e5b400; }
  .upd-cmyk-bar .k { background: #181a1f; }

  .upd-head {
    padding: 18px 20px 14px;
    display: flex;
    align-items: center;
    gap: 14px;
    border-bottom: 1px solid var(--border);
    background: linear-gradient(180deg, #fafbfc 0%, #ffffff 100%);
  }

  .upd-logo-ring {
    position: relative;
    width: 54px;
    height: 54px;
    border-radius: 14px;
    background: #131417;
    display: grid;
    place-items: center;
    flex-shrink: 0;
    box-shadow: 0 10px 22px -8px rgba(0, 149, 217, 0.45);
    animation: upd-float 3.2s ease-in-out infinite;
  }

  @keyframes upd-float {
    0%, 100% { transform: translateY(0); }
    50% { transform: translateY(-3px); }
  }

  .upd-logo {
    width: 40px;
    height: 40px;
    display: block;
  }

  .upd-title-col {
    flex: 1;
    min-width: 0;
  }

  .upd-kicker {
    display: block;
    font-size: 0.64rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #0088c2;
  }

  .upd-title-col h2 {
    margin: 2px 0 6px;
    font-size: 1.08rem;
    letter-spacing: -0.02em;
  }

  .upd-ver-row {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    font-size: 0.72rem;
  }

  .ver-old {
    padding: 2px 7px;
    border-radius: 5px;
    background: var(--surface-alt);
    border: 1px solid var(--border);
    color: var(--muted);
  }
  .ver-arr { color: var(--muted); }
  .ver-new {
    padding: 2px 8px;
    border-radius: 5px;
    background: #131417;
    color: #ffffff;
    font-weight: 700;
  }
  .ver-size {
    font-size: 0.68rem;
    color: var(--muted);
  }

  .upd-close {
    appearance: none;
    align-self: flex-start;
    border: 1px solid var(--border);
    background: #ffffff;
    color: var(--muted);
    width: 28px;
    height: 28px;
    border-radius: 7px;
    cursor: pointer;
    font-size: 0.78rem;
    display: grid;
    place-items: center;
  }
  .upd-close:hover { color: var(--text); border-color: var(--border-strong); }

  .upd-body {
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 11px;
  }

  .upd-sub {
    font-size: 0.72rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .upd-notes {
    margin: 0;
    padding-left: 17px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 0.82rem;
    line-height: 1.42;
    color: var(--text);
    max-height: 175px;
    overflow-y: auto;
  }

  .upd-progress-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 9px;
    background: var(--surface-alt);
    border: 1px solid var(--border);
  }

  .upd-prog-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 0.74rem;
    font-weight: 600;
  }

  .upd-prog-track {
    height: 6px;
    border-radius: 999px;
    background: #e2e5ec;
    overflow: hidden;
  }

  .upd-prog-fill {
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, #0095d9 0%, #d11572 55%, #181a1f 100%);
    transition: width 0.2s ease;
  }

  .upd-prog-fill.indeterminate {
    width: 38%;
    animation: upd-slide 1.2s ease-in-out infinite;
  }

  @keyframes upd-slide {
    0% { transform: translateX(-110%); }
    100% { transform: translateX(300%); }
  }

  .upd-banner {
    padding: 8px 11px;
    border-radius: 8px;
    font-size: 0.78rem;
  }
  .upd-banner.ok { background: #f0fdf4; border: 1px solid #bbf7d0; color: #166534; }
  .upd-banner.err { background: #fef2f2; border: 1px solid #fecaca; color: #991b1b; }

  .upd-foot {
    padding: 12px 20px;
    border-top: 1px solid var(--border);
    background: var(--surface-alt);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .upd-link {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 0.76rem;
    font-weight: 600;
    cursor: pointer;
    padding: 4px 2px;
  }
  .upd-link:hover { color: var(--text); text-decoration: underline; }

  .upd-actions {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
</style>