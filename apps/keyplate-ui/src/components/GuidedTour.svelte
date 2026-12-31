<script lang="ts">
  import { onMount } from "svelte";
  import { isBasic } from "../lib/experienceProfile.svelte";
  import { t } from "../lib/i18n.svelte";

  interface TourStepSpec {
    selectors: string[];
    titleKey: string;
    bodyKey: string;
    needsDrawer?: boolean;
    tightChildren?: string;
  }

  interface SpotlightRect {
    top: number;
    left: number;
    width: number;
    height: number;
    right: number;
    bottom: number;
  }

  let {
    onClose,
    onSetDrawer,
  }: {
    onClose: () => void;
    onSetDrawer?: (open: boolean) => void;
  } = $props();

  const steps = $derived.by((): TourStepSpec[] => {
    const basic = isBasic();
    return [
      {
        selectors: ['[data-tour="nav"]'],
        tightChildren: ".nav-btn",
        needsDrawer: true,
        titleKey: "tour.s1_title",
        bodyKey: "tour.s1_body",
      },
      {
        selectors: ['[data-tour="workspace"]'],
        needsDrawer: false,
        titleKey: "tour.s2_title",
        bodyKey: "tour.s2_body",
      },
      {
        selectors: ['[data-tour="nav-print"]'],
        needsDrawer: true,
        titleKey: "tour.s3_title",
        bodyKey: basic ? "tour.s3_body_basic" : "tour.s3_body",
      },
      {
        selectors: ['[data-tour="account-desktop"]', '[data-tour="account-mobile"]'],
        needsDrawer: false,
        titleKey: "tour.s4_title",
        bodyKey: basic ? "tour.s4_body_basic" : "tour.s4_body",
      },
      {
        selectors: ['[data-tour="nav-settings"]'],
        needsDrawer: true,
        titleKey: "tour.s5_title",
        bodyKey: basic ? "tour.s5_body_basic" : "tour.s5_body",
      },
    ];
  });

  let stepIndex = $state(0);
  let rect = $state<SpotlightRect | null>(null);
  let vw = $state(1200);
  let vh = $state(800);

  const activeStep = $derived(steps[stepIndex] ?? steps[0]);
  const isMobile = $derived(vw <= 820);

  function closeTour() {
    onSetDrawer?.(false);
    onClose();
  }

  function findVisibleTarget(selectors: string[]): HTMLElement | null {
    for (const sel of selectors) {
      const el = document.querySelector<HTMLElement>(sel);
      if (!el) continue;
      const r = el.getBoundingClientRect();
      if (r.width > 4 && r.height > 4 && r.right > 0 && r.left < window.innerWidth) {
        return el;
      }
    }
    return null;
  }

  function computeRawBounds(el: HTMLElement, step: TourStepSpec): DOMRect {
    if (step.tightChildren) {
      const kids = Array.from(el.querySelectorAll<HTMLElement>(step.tightChildren));
      if (kids.length > 0) {
        let minL = Infinity;
        let minT = Infinity;
        let maxR = -Infinity;
        let maxB = -Infinity;
        for (const k of kids) {
          const kr = k.getBoundingClientRect();
          if (kr.width <= 0 || kr.height <= 0) continue;
          minL = Math.min(minL, kr.left);
          minT = Math.min(minT, kr.top);
          maxR = Math.max(maxR, kr.right);
          maxB = Math.max(maxB, kr.bottom);
        }
        if (Number.isFinite(minL) && maxR > minL && maxB > minT) {
          return new DOMRect(minL, minT, maxR - minL, maxB - minT);
        }
      }
    }
    return el.getBoundingClientRect();
  }

  function measure() {
    vw = window.innerWidth;
    vh = window.innerHeight;
    const el = findVisibleTarget(activeStep.selectors);
    if (!el) {
      rect = null;
      return;
    }
    const raw = computeRawBounds(el, activeStep);
    const pad = 7;
    const maxH =
      activeStep.selectors[0] === '[data-tour="workspace"]'
        ? Math.min(raw.height, vh * 0.52)
        : raw.height;
    const top = Math.max(4, raw.top - pad);
    const left = Math.max(4, raw.left - pad);
    const right = Math.min(vw - 4, raw.right + pad);
    const bottom = Math.min(vh - 4, raw.top + maxH + pad);
    rect = {
      top,
      left,
      right,
      bottom,
      width: Math.max(16, right - left),
      height: Math.max(16, bottom - top),
    };
  }

  const cardStyle = $derived.by(() => {
    if (isMobile || !rect) return "";
    const cardW = 340;
    const cardH = 196;
    const gap = 16;

    if (vw - rect.right >= cardW + gap + 14) {
      const left = rect.right + gap;
      const top = Math.max(16, Math.min(vh - cardH - 16, rect.top));
      return `left:${left}px;top:${top}px;`;
    }
    if (vh - rect.bottom >= cardH + gap + 14) {
      const top = rect.bottom + gap;
      const left = Math.max(16, Math.min(vw - cardW - 16, rect.right - cardW));
      return `left:${left}px;top:${top}px;`;
    }
    if (rect.top >= cardH + gap + 14) {
      const top = rect.top - cardH - gap;
      const left = Math.max(16, Math.min(vw - cardW - 16, rect.left));
      return `left:${left}px;top:${top}px;`;
    }
    const left = Math.max(16, (vw - cardW) / 2);
    const top = Math.max(16, vh - cardH - 22);
    return `left:${left}px;top:${top}px;`;
  });

  function next() {
    if (stepIndex < steps.length - 1) stepIndex += 1;
    else closeTour();
  }

  function prev() {
    if (stepIndex > 0) stepIndex -= 1;
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") closeTour();
    else if (e.key === "ArrowRight" || e.key === "Enter") next();
    else if (e.key === "ArrowLeft") prev();
  }

  $effect(() => {
    const step = steps[stepIndex] ?? steps[0];
    const mobileNow = window.innerWidth <= 820;

    if (mobileNow && onSetDrawer) {
      onSetDrawer(Boolean(step.needsDrawer));
      const t1 = setTimeout(measure, 250);
      const t2 = setTimeout(measure, 360);
      return () => {
        clearTimeout(t1);
        clearTimeout(t2);
      };
    }

    const raf = requestAnimationFrame(measure);
    return () => cancelAnimationFrame(raf);
  });

  onMount(() => {
    const onResize = () => {
      if (window.innerWidth <= 820 && onSetDrawer) {
        onSetDrawer(Boolean(activeStep.needsDrawer));
        setTimeout(measure, 250);
      } else {
        measure();
      }
    };
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", measure, true);
    return () => {
      onSetDrawer?.(false);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", measure, true);
    };
  });
</script>

<svelte:window onkeydown={handleKeydown} />

<div class="tour-layer" role="dialog" aria-modal="true" aria-label={t(activeStep.titleKey)}>
  {#if rect}
    <div class="scrim" style={`top:0;left:0;right:0;height:${rect.top}px;`}></div>
    <div class="scrim" style={`top:${rect.bottom}px;left:0;right:0;bottom:0;`}></div>
    <div class="scrim" style={`top:${rect.top}px;left:0;width:${rect.left}px;height:${rect.height}px;`}></div>
    <div class="scrim" style={`top:${rect.top}px;left:${rect.right}px;right:0;height:${rect.height}px;`}></div>

    <div
      class="spotlight-frame"
      style={`top:${rect.top}px;left:${rect.left}px;width:${rect.width}px;height:${rect.height}px;`}
      aria-hidden="true"
    ></div>
  {:else}
    <div class="scrim full"></div>
  {/if}

  <div class={["tour-card", { mobile: isMobile || !rect }]} style={cardStyle}>
    <div class="tour-card-top">
      <div class="tour-step-meta">
        <span class="tour-cmyk" aria-hidden="true">
          <i class="c"></i><i class="m"></i><i class="y"></i><i class="k"></i>
        </span>
        <span class="mono tour-counter">
          {t("tour.step_counter", { current: stepIndex + 1, total: steps.length })}
        </span>
      </div>
      <button type="button" class="tour-skip" onclick={closeTour}>{t("tour.skip")}</button>
    </div>

    <h3>{t(activeStep.titleKey)}</h3>
    <p>{t(activeStep.bodyKey)}</p>

    <div class="tour-foot">
      <div class="tour-dots" aria-hidden="true">
        {#each steps as _, idx}
          <span class={["tdot", { active: idx === stepIndex, done: idx < stepIndex }]}></span>
        {/each}
      </div>

      <div class="tour-actions">
        {#if stepIndex > 0}
          <button type="button" class="btn secondary sm" onclick={prev}>
            {t("tour.back")}
          </button>
        {/if}
        <button type="button" class="btn primary sm" onclick={next}>
          {stepIndex === steps.length - 1 ? t("tour.done") : t("tour.next")}
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .tour-layer {
    position: fixed;
    inset: 0;
    z-index: 9400;
    pointer-events: none;
  }

  .scrim {
    position: fixed;
    background: rgba(15, 16, 18, 0.48);
    backdrop-filter: blur(5px);
    -webkit-backdrop-filter: blur(5px);
    pointer-events: auto;
    transition:
      top 0.3s cubic-bezier(0.22, 1, 0.36, 1),
      left 0.3s cubic-bezier(0.22, 1, 0.36, 1),
      width 0.3s cubic-bezier(0.22, 1, 0.36, 1),
      height 0.3s cubic-bezier(0.22, 1, 0.36, 1);
  }
  .scrim.full { inset: 0; }

  .spotlight-frame {
    position: fixed;
    border-radius: 12px;
    border: 1.5px solid rgba(255, 255, 255, 0.92);
    box-shadow:
      0 0 0 1px rgba(21, 22, 24, 0.25),
      0 0 0 6px rgba(255, 255, 255, 0.14),
      0 18px 44px rgba(15, 16, 18, 0.32);
    pointer-events: none;
    transition:
      top 0.3s cubic-bezier(0.22, 1, 0.36, 1),
      left 0.3s cubic-bezier(0.22, 1, 0.36, 1),
      width 0.3s cubic-bezier(0.22, 1, 0.36, 1),
      height 0.3s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .tour-card {
    position: fixed;
    width: 340px;
    pointer-events: auto;
    background: rgba(255, 255, 255, 0.94);
    backdrop-filter: blur(22px) saturate(160%);
    -webkit-backdrop-filter: blur(22px) saturate(160%);
    border: 1px solid rgba(24, 24, 27, 0.12);
    border-radius: 14px;
    padding: 16px 18px;
    box-shadow:
      0 24px 60px -14px rgba(15, 23, 42, 0.36),
      0 4px 16px -4px rgba(15, 23, 42, 0.12),
      inset 0 1px 0 rgba(255, 255, 255, 0.85);
    display: flex;
    flex-direction: column;
    gap: 8px;
    transition:
      top 0.3s cubic-bezier(0.22, 1, 0.36, 1),
      left 0.3s cubic-bezier(0.22, 1, 0.36, 1);
    animation: tour-pop 0.22s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .tour-card.mobile {
    left: 14px !important;
    right: 14px !important;
    top: auto !important;
    bottom: max(16px, env(safe-area-inset-bottom)) !important;
    width: auto;
  }

  @keyframes tour-pop {
    from { opacity: 0; transform: translateY(6px) scale(0.985); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }

  .tour-card-top { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  .tour-step-meta { display: inline-flex; align-items: center; gap: 8px; }
  .tour-cmyk { display: inline-flex; gap: 2px; }
  .tour-cmyk i { width: 3.5px; height: 11px; border-radius: 2px; }
  .tour-cmyk .c { background: #00a8e8; }
  .tour-cmyk .m { background: #e6007e; }
  .tour-cmyk .y { background: #f7dc00; }
  .tour-cmyk .k { background: #152033; }

  .tour-counter {
    font-size: 0.68rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .tour-skip {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 0.74rem;
    font-weight: 600;
    cursor: pointer;
    padding: 2px 4px;
  }
  .tour-skip:hover { color: var(--text); }

  .tour-card h3 { margin: 2px 0 0; font-size: 0.98rem; letter-spacing: -0.015em; color: var(--text); }
  .tour-card p { margin: 0; font-size: 0.81rem; line-height: 1.48; color: var(--muted); }

  .tour-foot {
    margin-top: 6px;
    padding-top: 10px;
    border-top: 1px solid rgba(24, 24, 27, 0.08);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .tour-dots { display: inline-flex; align-items: center; gap: 5px; }
  .tdot { width: 6px; height: 6px; border-radius: 999px; background: rgba(24, 24, 27, 0.16); transition: width 0.2s ease, background 0.2s ease; }
  .tdot.done { background: rgba(24, 24, 27, 0.45); }
  .tdot.active { width: 18px; background: var(--ink); }
  .tour-actions { display: inline-flex; gap: 7px; }
</style>