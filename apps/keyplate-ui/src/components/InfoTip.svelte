<script lang="ts">
  let {
    title,
    text,
    tip = "",
  }: {
    title: string;
    text: string;
    tip?: string;
  } = $props();

  let open = $state(false);
  let isMobile = $state(false);
  let posTop = $state(0);
  let posLeft = $state(0);

  let btnEl = $state<HTMLButtonElement | null>(null);
  let popEl = $state<HTMLDivElement | null>(null);

  function computePosition() {
    if (typeof window === "undefined" || !btnEl) return;
    isMobile = window.innerWidth <= 680;
    if (isMobile) return;

    const rect = btnEl.getBoundingClientRect();
    const popW = 300;
    const estH = tip ? 155 : 110;
    const margin = 12;

    let left = rect.left + rect.width / 2 - popW / 2;
    left = Math.max(margin, Math.min(window.innerWidth - popW - margin, left));

    const spaceBelow = window.innerHeight - rect.bottom;
    let top =
      spaceBelow >= estH + 12
        ? rect.bottom + 8
        : Math.max(margin, rect.top - estH - 8);

    posLeft = Math.round(left);
    posTop = Math.round(top);
  }

  function toggle(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (open) {
      open = false;
      return;
    }
    computePosition();
    open = true;
  }

  function handleWindowClick(e: MouseEvent) {
    if (!open) return;
    const target = e.target as Node | null;
    if (target && (btnEl?.contains(target) || popEl?.contains(target))) {
      return;
    }
    open = false;
  }

  function handleKeydown(e: KeyboardEvent) {
    if (open && e.key === "Escape") {
      open = false;
    }
  }

  function handleViewportChange() {
    if (open) computePosition();
  }
</script>

<svelte:window
  onclick={handleWindowClick}
  onkeydown={handleKeydown}
  onresize={handleViewportChange}
  onscroll={handleViewportChange}
/>

<button
  bind:this={btnEl}
  type="button"
  class={["info-tip-btn", { active: open }]}
  aria-label={`Informazioni su ${title}`}
  aria-expanded={open}
  title={title}
  onclick={toggle}
>
  i
</button>

{#if open}
  {#if isMobile}
    <div
      class="info-tip-backdrop"
      role="presentation"
      onclick={() => (open = false)}
    ></div>
  {/if}

  <div
    bind:this={popEl}
    class={["info-tip-popover", { mobile: isMobile }]}
    style:top={isMobile ? undefined : `${posTop}px`}
    style:left={isMobile ? undefined : `${posLeft}px`}
    role="dialog"
    aria-label={title}
  >
    <div class="info-tip-head">
      <strong>{title}</strong>
      <button
        type="button"
        class="info-tip-close"
        aria-label="Chiudi"
        onclick={() => (open = false)}
      >
        ✕
      </button>
    </div>
    <p class="info-tip-body">{text}</p>
    {#if tip}
      <p class="info-tip-note"><strong>In pratica:</strong> {tip}</p>
    {/if}
  </div>
{/if}

<style>
  .info-tip-btn {
    appearance: none;
    width: 15px;
    height: 15px;
    flex-shrink: 0;
    border-radius: 999px;
    border: 1px solid var(--border-strong);
    background: transparent;
    color: var(--muted);
    font-size: 0.64rem;
    font-weight: 700;
    font-style: italic;
    font-family: Georgia, serif;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    cursor: pointer;
    transition: background 0.14s ease, border-color 0.14s ease, color 0.14s ease;
  }

  .info-tip-btn:hover,
  .info-tip-btn.active {
    background: var(--ink);
    border-color: var(--ink);
    color: #ffffff;
  }

  .info-tip-backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    background: rgba(15, 23, 42, 0.22);
  }

  .info-tip-popover {
    position: fixed;
    z-index: 95;
    width: 300px;
    background: var(--surface);
    color: var(--text);
    border: 1px solid var(--border-strong);
    border-radius: 9px;
    padding: 11px 12px;
    box-shadow: 0 10px 28px rgba(15, 23, 42, 0.14);
    display: flex;
    flex-direction: column;
    gap: 6px;
    text-align: left;
    font-style: normal;
  }

  .info-tip-popover.mobile {
    left: 12px;
    right: 12px;
    bottom: 14px;
    width: auto;
    border-radius: 12px;
    padding: 13px 14px;
    box-shadow: 0 14px 36px rgba(15, 23, 42, 0.24);
  }

  .info-tip-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 0.8rem;
  }

  .info-tip-close {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    border-radius: 5px;
    width: 22px;
    height: 22px;
    font-size: 0.72rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .info-tip-close:hover {
    background: var(--surface-alt);
    color: var(--text);
  }

  .info-tip-body {
    margin: 0;
    font-size: 0.76rem;
    line-height: 1.45;
    color: var(--text);
  }

  .info-tip-note {
    margin: 0;
    font-size: 0.73rem;
    line-height: 1.4;
    color: var(--muted);
    background: var(--surface-alt);
    border-left: 2px solid var(--ink);
    padding: 5px 8px;
    border-radius: 0 5px 5px 0;
  }
</style>