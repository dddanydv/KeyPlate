<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import type { SupplyInfo } from "../lib/types";

  let { supply, compact = false }: { supply: SupplyInfo; compact?: boolean } = $props();

  const channel = $derived.by(() => {
    const raw = (supply.color ?? supply.name).toLowerCase();
    if (raw.includes("cyan") || raw.includes("ciano")) {
      return {
        code: "C",
        name: t("toner.cyan"),
        main: "#0095d9",
        deep: "#035388",
        bright: "#56ccf2",
        crest: "#e0f7ff",
        glow: "rgba(0, 149, 217, 0.16)",
        delay: "0s",
      };
    }
    if (raw.includes("magenta")) {
      return {
        code: "M",
        name: t("toner.magenta"),
        main: "#d11572",
        deep: "#7a0c42",
        bright: "#f76ab0",
        crest: "#ffe3f1",
        glow: "rgba(209, 21, 114, 0.16)",
        delay: "-1.1s",
      };
    }
    if (raw.includes("yellow") || raw.includes("giallo")) {
      return {
        code: "Y",
        name: t("toner.yellow"),
        main: "#e5b400",
        deep: "#946800",
        bright: "#ffea70",
        crest: "#fffbe0",
        glow: "rgba(229, 180, 0, 0.2)",
        delay: "-2.2s",
      };
    }
    return {
      code: "K",
      name: t("toner.black"),
      main: "#1e2026",
      deep: "#07080a",
      bright: "#575c6a",
      crest: "#d4d8e2",
      glow: "rgba(24, 24, 27, 0.12)",
      delay: "-3.1s",
    };
  });

  const pct = $derived(Math.max(0, Math.min(100, supply.percent ?? 0)));
  const isLow = $derived(supply.percent != null && pct <= 20);
  const isWarning = $derived(supply.percent != null && pct > 20 && pct <= 30);
  const visualPct = $derived(pct >= 96 ? 94 : pct);

  const statusText = $derived.by(() => {
    if (supply.percent == null) return supply.status_label;
    if (pct <= 15) return t("toner.status_replace");
    if (pct <= 30) return t("toner.status_low");
    return t("common.ok");
  });
</script>

<article
  class={["vial-card", { compact, low: isLow, warn: isWarning }]}
  style:--ink-main={channel.main}
  style:--ink-deep={channel.deep}
  style:--ink-bright={channel.bright}
  style:--ink-crest={channel.crest}
  style:--ink-glow={channel.glow}
  style:--wave-delay={channel.delay}
  title={`${channel.name}: ${supply.percent != null ? `${pct}%` : supply.status_label}`}
>
  <!-- Ampolla cilindrica in vetro + tappo metallico + fluido animato GPU -->
  <div class="vial-shell" aria-hidden="true">
    <div class="vial-nozzle"></div>
    <div class="vial-collar">
      <span class="vial-chip"></span>
      <span class="vial-band"></span>
    </div>

    <div class="vial-chamber">
      {#if pct > 0}
        <div class="vial-fluid" style:height={`${visualPct}%`}>
          <!-- Onde fluide continue (solo translate3d su layer isolato: zero sfarfallio) -->
          <svg class="wave-svg wave-back" viewBox="0 0 120 12" preserveAspectRatio="none">
            <path
              d="M 0 6 Q 15 11 30 6 T 60 6 T 90 6 T 120 6 L 120 12 L 0 12 Z"
              fill={channel.bright}
              fill-opacity="0.52"
            />
          </svg>
          <svg class="wave-svg wave-front" viewBox="0 0 120 12" preserveAspectRatio="none">
            <path
              d="M 0 6 Q 15 1 30 6 T 60 6 T 90 6 T 120 6 L 120 12 L 0 12 Z"
              fill={channel.main}
            />
            <path
              d="M 0 6 Q 15 1 30 6 T 60 6 T 90 6 T 120 6"
              stroke={channel.crest}
              stroke-opacity="0.65"
              stroke-width="1.35"
              fill="none"
            />
          </svg>

          <div class="fluid-body">
            {#if pct > 16}
              <span class="bubble b1"></span>
              <span class="bubble b2"></span>
              <span class="bubble b3"></span>
            {/if}
          </div>
        </div>
      {/if}

      <!-- Ottica vetro fissa (riflesso speculare + curvatura + tacche incise) -->
      <div class="vial-glass-optics"></div>
      <div class="vial-ticks">
        <span></span>
        <span class="mid"></span>
        <span></span>
      </div>
    </div>

    <div class="vial-base"></div>
  </div>

  <div class="vial-meta">
    <div class="vial-top">
      <span class="vial-code mono">{channel.code}</span>
      <span class="vial-pct mono">{supply.percent != null ? `${pct}%` : "—"}</span>
    </div>
    <span class="vial-name">{channel.name}</span>
    {#if !compact || isLow || isWarning}
      <span class={["vial-state", { low: isLow, warn: isWarning }]}>{statusText}</span>
    {/if}
  </div>
</article>

<style>
  .vial-card {
    position: relative;
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 9px 12px 9px 10px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-alt);
    min-width: 0;
    transition: border-color 0.16s ease, background 0.16s ease, box-shadow 0.16s ease;
    overflow: hidden;
  }

  .vial-card:hover {
    border-color: var(--border-strong);
    background: #ffffff;
    box-shadow: var(--shadow-sm);
  }

  .vial-card.low {
    border-color: #f3b5b5;
    background: #fef5f5;
  }
  .vial-card.warn {
    border-color: #ebd08c;
    background: #fffcf0;
  }

  /* Struttura fisica dell'ampolla */
  .vial-shell {
    width: 34px;
    display: flex;
    flex-direction: column;
    align-items: center;
    flex-shrink: 0;
    transform: translateZ(0);
  }

  .vial-card:not(.compact) .vial-shell {
    width: 48px;
  }

  .vial-nozzle {
    width: 56%;
    height: 6px;
    border-radius: 3px 3px 1px 1px;
    background: linear-gradient(90deg, #16171a 0%, #4b4f59 35%, #23252c 72%, #111215 100%);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.22);
  }

  .vial-collar {
    position: relative;
    width: 82%;
    height: 8px;
    border-radius: 2px 2px 0 0;
    background: linear-gradient(90deg, #9ca3af 0%, #f3f4f6 32%, #d1d5db 70%, #8e95a2 100%);
    border: 0.5px solid rgba(15, 23, 42, 0.2);
    border-bottom: 0;
    overflow: hidden;
  }

  .vial-chip {
    position: absolute;
    right: 3px;
    top: 1.5px;
    width: 5px;
    height: 3px;
    border-radius: 0.6px;
    background: linear-gradient(90deg, #ca8a04, #fde047, #a16207);
  }

  .vial-band {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2.5px;
    background: var(--ink-main);
  }

  /* Camera cilindrica traslucida: overflow hidden isola il fluido -> zero sfarfallio */
  .vial-chamber {
    position: relative;
    width: 100%;
    height: 50px;
    border-radius: 7px;
    background: linear-gradient(90deg, #dcdde2 0%, #f6f7f9 28%, #eef0f4 76%, #cfd2da 100%);
    border: 1px solid rgba(24, 24, 27, 0.18);
    box-shadow:
      inset 2px 0 4px rgba(15, 23, 42, 0.12),
      inset -2px 0 4px rgba(15, 23, 42, 0.14),
      0 2px 5px rgba(15, 23, 42, 0.08);
    overflow: hidden;
    isolation: isolate;
    transform: translateZ(0);
  }

  .vial-card:not(.compact) .vial-chamber {
    height: 88px;
    border-radius: 9px;
  }

  .vial-fluid {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    transition: height 0.6s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .fluid-body {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      90deg,
      var(--ink-deep) 0%,
      var(--ink-main) 24%,
      var(--ink-bright) 42%,
      var(--ink-main) 66%,
      var(--ink-deep) 100%
    );
    box-shadow: inset 0 -5px 8px rgba(0, 0, 0, 0.22);
  }

  .wave-svg {
    position: absolute;
    left: 0;
    top: -6px;
    width: 200%;
    height: 8px;
    display: block;
    pointer-events: none;
    will-change: transform;
  }

  .wave-front {
    z-index: 2;
    animation: kp-fluid-fwd 3.4s linear infinite;
    animation-delay: var(--wave-delay, 0s);
  }

  .wave-back {
    z-index: 1;
    top: -7px;
    animation: kp-fluid-rev 5.2s linear infinite;
    animation-delay: var(--wave-delay, 0s);
  }

  .vial-card:hover .wave-front {
    animation-duration: 2.1s;
  }
  .vial-card:hover .wave-back {
    animation-duration: 3.2s;
  }

  @keyframes kp-fluid-fwd {
    0% { transform: translate3d(0%, 0, 0); }
    100% { transform: translate3d(-50%, 0, 0); }
  }

  @keyframes kp-fluid-rev {
    0% { transform: translate3d(-50%, 0, 0); }
    100% { transform: translate3d(0%, 0, 0); }
  }

  /* Micro-bollicine interne */
  .bubble {
    position: absolute;
    border-radius: 50%;
    background: var(--ink-crest);
    opacity: 0;
    animation: kp-bubble-rise 4.4s ease-in infinite;
    animation-delay: var(--wave-delay, 0s);
  }
  .bubble.b1 { left: 26%; bottom: 10%; width: 3px; height: 3px; }
  .bubble.b2 { left: 62%; bottom: 18%; width: 2.5px; height: 2.5px; animation-duration: 5.3s; animation-delay: -1.7s; }
  .bubble.b3 { left: 44%; bottom: 4%; width: 2px; height: 2px; animation-duration: 3.9s; animation-delay: -2.8s; }

  @keyframes kp-bubble-rise {
    0% { transform: translate3d(0, 0, 0); opacity: 0; }
    20% { opacity: 0.55; }
    85% { opacity: 0.4; }
    100% { transform: translate3d(0, -18px, 0); opacity: 0; }
  }

  /* Riflesso vetro cilindrico fisso sopra il liquido */
  .vial-glass-optics {
    position: absolute;
    inset: 0;
    z-index: 4;
    pointer-events: none;
    background: linear-gradient(
      90deg,
      rgba(15, 23, 42, 0.22) 0%,
      rgba(255, 255, 255, 0.04) 14%,
      rgba(255, 255, 255, 0.62) 23%,
      rgba(255, 255, 255, 0.12) 33%,
      rgba(255, 255, 255, 0) 60%,
      rgba(255, 255, 255, 0.18) 84%,
      rgba(15, 23, 42, 0.24) 100%
    );
  }

  .vial-ticks {
    position: absolute;
    left: 2px;
    top: 22%;
    bottom: 22%;
    z-index: 5;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    pointer-events: none;
  }
  .vial-ticks span {
    display: block;
    width: 4px;
    height: 1px;
    background: rgba(24, 24, 27, 0.45);
    box-shadow: 0 0.5px 0 rgba(255, 255, 255, 0.5);
  }
  .vial-ticks span.mid {
    width: 6.5px;
  }

  .vial-base {
    width: 84%;
    height: 6px;
    border-radius: 1px 1px 4px 4px;
    background: linear-gradient(90deg, #141518 0%, #3d414a 36%, #202228 74%, #0f1013 100%);
    box-shadow: 0 2px 3px rgba(15, 23, 42, 0.22);
  }

  /* Testo e percentuale */
  .vial-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .vial-top {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .vial-code {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    border-radius: 5px;
    background: var(--ink-main);
    color: #ffffff;
    font-size: 0.68rem;
    font-weight: 800;
    flex-shrink: 0;
  }

  .vial-pct {
    font-size: 1.02rem;
    font-weight: 800;
    letter-spacing: -0.02em;
    color: var(--text);
    line-height: 1;
  }

  .vial-name {
    font-size: 0.72rem;
    font-weight: 500;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .vial-state {
    font-size: 0.67rem;
    font-weight: 700;
    color: var(--muted);
  }
  .vial-state.warn { color: #b45309; }
  .vial-state.low { color: #b91c1c; }

  @media (prefers-reduced-motion: reduce) {
    .wave-front,
    .wave-back,
    .bubble {
      animation: none !important;
    }
  }
</style>