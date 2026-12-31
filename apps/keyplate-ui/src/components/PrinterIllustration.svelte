<script lang="ts">
  let {
    online,
    sleeping,
    tray1Low,
    tray2Low,
  }: {
    online: boolean;
    sleeping: boolean;
    tray1Low: boolean;
    tray2Low: boolean;
  } = $props();

  let photoFailed = $state(false);

  const ledColor = $derived(!online ? "#dc2626" : sleeping ? "#d97706" : "#16a34a");
</script>

<div class="machine-figure" aria-hidden="true">
  {#if !photoFailed}
    <img
      src="/printers/c224e.png"
      alt=""
      class="machine-photo"
      onerror={() => (photoFailed = true)}
    />
  {:else}
    <svg class="machine-svg" viewBox="0 0 156 144" fill="none">
      <!-- Ombra a terra -->
      <ellipse cx="74" cy="136" rx="54" ry="5" fill="#18181b" fill-opacity="0.1" />

      <!-- Coperchio ADF superiore -->
      <path d="M24 22 C24 18 28 16 32 16 H104 C109 16 112 19 113 24 L116 34 H20 Z" fill="#f4f3ef" stroke="#c8c4bc" stroke-width="1.3" />
      <rect x="34" y="11" width="44" height="5" rx="2" fill="#e4e2dc" stroke="#c8c4bc" stroke-width="1.1" />
      <rect x="24" y="29" width="88" height="5" rx="1.5" fill="#27272a" />

      <!-- Corpo superiore scuro bizhub (scanner + vano uscita) -->
      <rect x="18" y="34" width="102" height="44" rx="4" fill="#23252a" />
      <!-- Vano di uscita fogli interno -->
      <path d="M26 42 H88 L82 62 H26 Z" fill="#121316" />
      <rect x="32" y="56" width="42" height="3.5" rx="1.5" fill="#e7e5e0" fill-opacity="0.82" />

      <!-- Pannello touchscreen inclinato a destra -->
      <rect x="94" y="38" width="28" height="20" rx="3" fill="#111215" stroke="#52525b" stroke-width="1.2" />
      <rect x="97" y="41" width="18" height="12" rx="1.5" fill={online ? "#1e3a5f" : "#27272a"} />
      <circle cx="118.5" cy="44" r="2" fill={ledColor} />
      <rect x="116.5" y="49" width="4" height="5" rx="1" fill="#3f3f46" />

      <!-- Fascia firma argento Konica Minolta -->
      <rect x="18" y="75" width="102" height="3.5" fill="#d4d2cc" />

      <!-- Piedistallo inferiore chiaro + 2 cassetti carta -->
      <rect x="20" y="78.5" width="98" height="54" rx="3" fill="#f7f6f2" stroke="#ccc8bf" stroke-width="1.3" />

      <!-- Cassetto 1 (A4) -->
      <rect x="25" y="84" width="88" height="19" rx="2.5" fill="#ffffff" stroke="#d6d3cb" stroke-width="1.1" />
      <rect x="57" y="90" width="24" height="4" rx="2" fill="#a8a49b" />
      <circle cx="105" cy="93.5" r="2.6" fill={tray1Low ? "#d97706" : "#16a34a"} />

      <!-- Cassetto 2 (A3) -->
      <rect x="25" y="107" width="88" height="20" rx="2.5" fill="#ffffff" stroke="#d6d3cb" stroke-width="1.1" />
      <rect x="57" y="113.5" width="24" height="4" rx="2" fill="#a8a49b" />
      <circle cx="105" cy="117" r="2.6" fill={tray2Low ? "#d97706" : "#16a34a"} />

      <!-- Vassoio Bypass laterale destro -->
      <path d="M120 68 L142 62 L144 66 L120 75 Z" fill="#e5e3dd" stroke="#b9b5ac" stroke-width="1.2" />
      <rect x="120" y="74" width="5" height="24" rx="1.5" fill="#d6d3cb" />

      <!-- Ruote base -->
      <rect x="28" y="132" width="10" height="4" rx="1.5" fill="#27272a" />
      <rect x="100" y="132" width="10" height="4" rx="1.5" fill="#27272a" />
    </svg>
  {/if}
</div>