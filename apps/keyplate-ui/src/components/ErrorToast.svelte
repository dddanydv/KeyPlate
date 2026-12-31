<script lang="ts">
  import { dismissToast, getActiveToast } from "../lib/errorCenter.svelte";
  import { t } from "../lib/i18n.svelte";

  let { onOpenLog }: { onOpenLog: () => void } = $props();

  const toast = $derived(getActiveToast());
</script>

{#if toast}
  <div class="kp-toast-wrap" role="alert" aria-live="assertive">
    <div class="kp-toast">
      <span class="kp-toast-bar" aria-hidden="true"></span>
      <div class="kp-toast-body">
        <span class="kp-toast-src mono">{toast.source}</span>
        <span class="kp-toast-msg">{toast.summary}</span>
      </div>
      <div class="kp-toast-actions">
        <button
          type="button"
          class="kp-toast-btn"
          onclick={() => {
            dismissToast();
            onOpenLog();
          }}
        >
          {t("errors.details_btn")}
        </button>
        <button
          type="button"
          class="kp-toast-close"
          aria-label={t("common.close")}
          onclick={dismissToast}
        >
          ✕
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .kp-toast-wrap {
    position: fixed;
    right: 20px;
    bottom: max(20px, env(safe-area-inset-bottom));
    z-index: 8800;
    max-width: min(420px, calc(100vw - 28px));
    animation: toast-in 0.22s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .kp-toast {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 11px 12px 11px 10px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.9);
    backdrop-filter: blur(18px) saturate(160%);
    -webkit-backdrop-filter: blur(18px) saturate(160%);
    border: 1px solid rgba(185, 28, 28, 0.24);
    box-shadow:
      0 18px 40px -12px rgba(15, 23, 42, 0.24),
      0 4px 12px -2px rgba(15, 23, 42, 0.08);
  }

  .kp-toast-bar {
    width: 3.5px;
    align-self: stretch;
    border-radius: 999px;
    background: #dc2626;
    flex-shrink: 0;
  }

  .kp-toast-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .kp-toast-src {
    font-size: 0.65rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: #991b1b;
  }

  .kp-toast-msg {
    font-size: 0.8rem;
    font-weight: 500;
    color: var(--text);
    line-height: 1.35;
  }

  .kp-toast-actions {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .kp-toast-btn {
    appearance: none;
    border: 1px solid var(--border-strong);
    background: rgba(255, 255, 255, 0.85);
    color: var(--text);
    border-radius: 7px;
    padding: 5px 9px;
    font-size: 0.74rem;
    font-weight: 600;
    cursor: pointer;
  }
  .kp-toast-btn:hover {
    background: var(--surface);
    border-color: var(--ink);
  }

  .kp-toast-close {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    width: 24px;
    height: 24px;
    border-radius: 6px;
    cursor: pointer;
    font-size: 0.76rem;
    display: grid;
    place-items: center;
  }
  .kp-toast-close:hover {
    background: rgba(24, 24, 27, 0.07);
    color: var(--text);
  }

  @keyframes toast-in {
    from { opacity: 0; transform: translateY(10px) scale(0.98); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }

  @media (max-width: 640px) {
    .kp-toast-wrap {
      left: 14px;
      right: 14px;
      max-width: none;
    }
  }
</style>