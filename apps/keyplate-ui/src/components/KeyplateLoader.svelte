<script lang="ts">
  import { t } from "../lib/i18n.svelte";

  let {
    variant = "splash",
    statusText = "",
    fadingOut = false,
    size = 132,
  }: {
    variant?: "splash" | "inline";
    statusText?: string;
    fadingOut?: boolean;
    size?: number;
  } = $props();

  const resolvedSize = $derived(variant === "inline" ? Math.min(size, 64) : size);
</script>

<div
  class={["kp-loader", variant, { fading: fadingOut }]}
  role="status"
  aria-live="polite"
  aria-busy={!fadingOut}
>
  <div class="kp-loader-inner">
    <div class="kp-mark-stage" style:--mark-size={`${resolvedSize}px`}>
      <svg
        class="kp-logo-svg"
        xmlns="http://www.w3.org/2000/svg"
        viewBox="0 0 512 512"
        aria-hidden="true"
      >
        <!-- Sfondo scheda carta patinata -->
        <rect class="kp-card" x="20" y="20" width="472" height="472" rx="106" fill="#f9f9f7" />

        <!-- Livello 1: Crocino di registro tipografico -->
        <g class="kp-crosshair" fill="none" stroke="#152033" stroke-linecap="round">
          <circle class="kp-ring-outer" cx="256" cy="256" r="158" stroke-width="13" />
          <path class="kp-ring-arc" d="M 366 184 A 130 130 0 0 1 366 328" stroke-width="10" />

          <g class="kp-axis-n">
            <line x1="256" y1="54" x2="256" y2="140" stroke-width="13" />
            <line x1="240" y1="124" x2="272" y2="124" stroke-width="10" />
          </g>
          <g class="kp-axis-s">
            <line x1="256" y1="372" x2="256" y2="458" stroke-width="13" />
            <line x1="240" y1="388" x2="272" y2="388" stroke-width="10" />
          </g>
          <g class="kp-axis-w">
            <line x1="54" y1="256" x2="132" y2="256" stroke-width="13" />
            <line x1="114" y1="240" x2="114" y2="272" stroke-width="10" />
          </g>
          <g class="kp-axis-e">
            <line x1="352" y1="256" x2="458" y2="256" stroke-width="13" />
            <line x1="384" y1="240" x2="384" y2="272" stroke-width="10" />
          </g>
        </g>

        <!-- Livello 2..6: Lastre CMYK + ombra con sovrastampa multiply reale -->
        <g style="isolation: isolate">
          <g class="kp-plate plate-shadow">
            <polygon
              points="126,150 184,92 184,322 126,380"
              fill="#9aa3ad"
              fill-opacity="0.78"
              style="mix-blend-mode: multiply"
            />
          </g>

          <g class="kp-plate plate-c">
            <polygon
              points="328,108 400,108 134,374 126,374 126,310"
              fill="#00a8e8"
              style="mix-blend-mode: multiply"
            />
          </g>

          <g class="kp-plate plate-m">
            <polygon
              points="344,136 416,136 178,374 126,374 126,352"
              fill="#e6007e"
              style="mix-blend-mode: multiply"
            />
          </g>

          <g class="kp-plate plate-y">
            <polygon
              points="266,222 418,374 346,374 230,258"
              fill="#f7dc00"
              style="mix-blend-mode: multiply"
            />
            <polygon
              points="142,320 198,320 198,364 142,420"
              fill="#f7dc00"
              style="mix-blend-mode: multiply"
            />
          </g>

          <g class="kp-plate plate-k" fill="#152033" fill-opacity="0.95" style="mix-blend-mode: multiply">
            <polygon points="144,180 196,128 196,354 144,374" />
            <polygon points="218,252 252,252 142,374 96,374" />
            <polygon points="222,214 406,398 334,398 186,250" />
          </g>
        </g>
      </svg>
    </div>

    {#if variant === "splash"}
      <div class="kp-wordmark">
        <span class="kp-title">Keyplate</span>
        <span class="kp-sub">{t("app.studio_subtitle")}</span>
      </div>

      <div class="kp-cmyk-bar" aria-hidden="true">
        <span class="chip c">C</span>
        <span class="chip m">M</span>
        <span class="chip y">Y</span>
        <span class="chip k">K</span>
      </div>

      <div class="kp-track" aria-hidden="true">
        <div class="kp-track-fill"></div>
      </div>

      <div class="kp-status mono">
        {statusText || t("loader.loading_config")}
      </div>
    {:else if statusText}
      <div class="kp-status inline mono">{statusText}</div>
    {/if}
  </div>
</div>

<style>
  .kp-loader.splash {
    position: fixed;
    inset: 0;
    z-index: 9999;
    display: grid;
    place-items: center;
    padding: max(24px, env(safe-area-inset-top)) max(20px, env(safe-area-inset-right))
      max(24px, env(safe-area-inset-bottom)) max(20px, env(safe-area-inset-left));
    background:
      radial-gradient(circle at 50% 42%, rgba(0, 168, 232, 0.06), transparent 46%),
      radial-gradient(circle at 56% 54%, rgba(230, 0, 126, 0.05), transparent 44%),
      linear-gradient(180deg, #faf9f6 0%, #f1efe9 100%);
    transition:
      opacity 0.36s cubic-bezier(0.22, 1, 0.36, 1),
      transform 0.36s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .kp-loader.splash::before {
    content: "";
    position: absolute;
    inset: 0;
    background-image:
      linear-gradient(to right, rgba(21, 32, 51, 0.035) 1px, transparent 1px),
      linear-gradient(to bottom, rgba(21, 32, 51, 0.035) 1px, transparent 1px);
    background-size: 32px 32px;
    mask-image: radial-gradient(circle at center, black 35%, transparent 80%);
    pointer-events: none;
  }

  .kp-loader.splash.fading {
    opacity: 0;
    transform: scale(1.015);
    pointer-events: none;
  }

  .kp-loader.inline {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 10px;
  }

  .kp-loader-inner {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    max-width: 320px;
    width: 100%;
    text-align: center;
  }

  .kp-mark-stage {
    width: var(--mark-size);
    height: var(--mark-size);
    border-radius: 26%;
    box-shadow:
      0 18px 40px -14px rgba(21, 32, 51, 0.22),
      0 2px 6px rgba(21, 32, 51, 0.08);
    overflow: hidden;
    background: #f9f9f7;
  }

  .kp-loader.inline .kp-mark-stage {
    box-shadow: 0 4px 12px rgba(21, 32, 51, 0.12);
  }

  .kp-logo-svg {
    width: 100%;
    height: 100%;
    display: block;
  }

  /* Origini di trasformazione nel sistema coordinate 512x512 */
  .kp-ring-outer,
  .kp-ring-arc,
  .kp-axis-n,
  .kp-axis-s,
  .kp-axis-w,
  .kp-axis-e,
  .kp-plate {
    transform-box: view-box;
    transform-origin: 256px 256px;
    will-change: transform, opacity;
  }

  /* 1. Crocino di registro: collimazione meccanica */
  .kp-ring-outer {
    animation: kp-ring-breathe 2.6s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }

  .kp-ring-arc {
    stroke-dasharray: 168;
    animation: kp-arc-sweep 2.6s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }

  .kp-axis-n {
    animation: kp-tick-n 2.6s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }
  .kp-axis-s {
    animation: kp-tick-s 2.6s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }
  .kp-axis-w {
    animation: kp-tick-w 2.6s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }
  .kp-axis-e {
    animation: kp-tick-e 2.6s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }

  /* 2. Lastre CMYK indipendenti: fuori registro -> aggancio a registro perfetto -> hold */
  .plate-shadow {
    animation: kp-reg-shadow 2.6s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }
  .plate-c {
    animation: kp-reg-c 2.6s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }
  .plate-m {
    animation: kp-reg-m 2.6s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }
  .plate-y {
    animation: kp-reg-y 2.6s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }
  .plate-k {
    animation: kp-reg-k 2.6s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }

  @keyframes kp-ring-breathe {
    0%, 100% { transform: rotate(0deg) scale(1); }
    24% { transform: rotate(-7deg) scale(1.02); }
    54%, 76% { transform: rotate(0deg) scale(1); }
    86% { transform: rotate(3deg) scale(1.01); }
  }

  @keyframes kp-arc-sweep {
    0%, 100% { stroke-dashoffset: 0; opacity: 0.9; }
    25% { stroke-dashoffset: 56; opacity: 0.45; }
    54%, 76% { stroke-dashoffset: 0; opacity: 1; }
  }

  @keyframes kp-tick-n {
    0%, 100% { transform: translateY(0px); }
    22% { transform: translateY(-14px); }
    52%, 78% { transform: translateY(0px); }
  }
  @keyframes kp-tick-s {
    0%, 100% { transform: translateY(0px); }
    22% { transform: translateY(14px); }
    52%, 78% { transform: translateY(0px); }
  }
  @keyframes kp-tick-w {
    0%, 100% { transform: translateX(0px); }
    22% { transform: translateX(-14px); }
    52%, 78% { transform: translateX(0px); }
  }
  @keyframes kp-tick-e {
    0%, 100% { transform: translateX(0px); }
    22% { transform: translateX(14px); }
    52%, 78% { transform: translateX(0px); }
  }

  @keyframes kp-reg-shadow {
    0%, 100% { transform: translate(0px, 0px); }
    24% { transform: translate(-18px, -16px); }
    52%, 78% { transform: translate(0px, 0px); }
  }

  @keyframes kp-reg-c {
    0%, 100% { transform: translate(0px, 0px); }
    26% { transform: translate(24px, -22px); }
    54%, 78% { transform: translate(0px, 0px); }
  }

  @keyframes kp-reg-m {
    0%, 100% { transform: translate(0px, 0px); }
    28% { transform: translate(22px, 14px); }
    56%, 78% { transform: translate(0px, 0px); }
  }

  @keyframes kp-reg-y {
    0%, 100% { transform: translate(0px, 0px); }
    30% { transform: translate(-14px, 24px); }
    58%, 78% { transform: translate(0px, 0px); }
  }

  @keyframes kp-reg-k {
    0%, 100% { transform: translate(0px, 0px) scale(1); }
    24% { transform: translate(-8px, 6px) scale(0.985); }
    52%, 78% { transform: translate(0px, 0px) scale(1); }
  }

  /* Tipografia e barra CMYK */
  .kp-wordmark {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
  }

  .kp-title {
    font-size: 1.35rem;
    font-weight: 800;
    letter-spacing: -0.02em;
    color: #152033;
    line-height: 1.1;
  }

  .kp-sub {
    font-size: 0.72rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.14em;
    color: #64748b;
  }

  .kp-cmyk-bar {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }

  .chip {
    width: 22px;
    height: 22px;
    border-radius: 6px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 0.68rem;
    font-weight: 800;
    animation: kp-chip-pulse 2.6s ease-in-out infinite;
  }
  .chip.c {
    background: #00a8e8;
    color: #ffffff;
    animation-delay: 0s;
  }
  .chip.m {
    background: #e6007e;
    color: #ffffff;
    animation-delay: 0.14s;
  }
  .chip.y {
    background: #f7dc00;
    color: #152033;
    animation-delay: 0.28s;
  }
  .chip.k {
    background: #152033;
    color: #ffffff;
    animation-delay: 0.42s;
  }

  @keyframes kp-chip-pulse {
    0%, 100% { transform: translateY(0); opacity: 0.85; }
    28% { transform: translateY(-3px); opacity: 1; }
    56% { transform: translateY(0); opacity: 1; }
  }

  .kp-track {
    width: 190px;
    height: 3px;
    border-radius: 999px;
    background: rgba(21, 32, 51, 0.1);
    overflow: hidden;
  }

  .kp-track-fill {
    width: 48%;
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, #00a8e8 0%, #e6007e 45%, #f7dc00 78%, #152033 100%);
    animation: kp-bar-slide 1.5s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }

  @keyframes kp-bar-slide {
    0% { transform: translateX(-110%); }
    100% { transform: translateX(225%); }
  }

  .kp-status {
    font-size: 0.74rem;
    color: #475569;
    min-height: 1.2em;
  }

  .kp-status.inline {
    font-size: 0.72rem;
  }

  @media (max-width: 520px) {
    .kp-mark-stage {
      width: min(var(--mark-size), 108px);
      height: min(var(--mark-size), 108px);
    }
    .kp-title {
      font-size: 1.2rem;
    }
    .kp-track {
      width: 164px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .kp-ring-outer,
    .kp-ring-arc,
    .kp-axis-n,
    .kp-axis-s,
    .kp-axis-w,
    .kp-axis-e,
    .kp-plate,
    .chip,
    .kp-track-fill {
      animation: none !important;
    }
  }
</style>