<script lang="ts">
  import { onMount } from "svelte";
  import { processAvatarFile } from "../lib/avatarUtils";
  import { reportError } from "../lib/errorCenter.svelte";
  import {
    getExperienceLevel,
    setExperienceLevel,
    type ExperienceLevel,
  } from "../lib/experienceProfile.svelte";
  import {
    availableLocales,
    getLocale,
    setLocalePreference,
    t,
  } from "../lib/i18n.svelte";
  import {
    discoverPrintersInSubnet,
    listPrinterCatalog,
    savePrinterProfile,
    testPrinterConnection,
    type ConnectionTestDto,
    type DiscoveredPrinterDto,
    type PrinterModelSpecDto,
  } from "../lib/settingsApi";
  import {
    getSpoolerConfig,
    saveSpoolerConfig,
    spoolerAuthBootstrap,
    spoolerAuthLogin,
    spoolerAuthRegister,
    spoolerHealth,
    type SpoolHealthDto,
  } from "../lib/spoolerApi";
  import type { KeyplateConfig } from "../lib/types";
  import KeyplateLoader from "./KeyplateLoader.svelte";

  type WizardStep = 0 | 1 | 2 | 3 | 4 | 5;

  const GREETINGS = [
    "Ciao",
    "Hello",
    "Bonjour",
    "Hallo",
    "Hola",
    "Olá",
    "こんにちは",
    "Salve",
  ];

  let {
    config,
    onDone,
    onStartTour,
    onConfigUpdated,
  }: {
    config: KeyplateConfig | null;
    onDone: () => void;
    onStartTour: () => void;
    onConfigUpdated: (next: KeyplateConfig, focusPrinterId?: string) => void;
  } = $props();

  let step = $state<WizardStep>(0);
  let greetIdx = $state(0);
  let experience = $state<ExperienceLevel>(getExperienceLevel());
  let mode = $state<"standalone" | "spooler">("standalone");

  // Step 4A: Standalone
  let catalog = $state<PrinterModelSpecDto[]>([]);
  let printerId = $state<string | null>(null);
  let printerName = $state("Konica Minolta bizhub C224e");
  let printerIp = $state("192.168.1.252");
  let printerPort = $state(9100);
  let printerPpd = $state("tests/fixtures/bizhub-c224e.ppd");
  let printerModel = $state("");
  let testingPrinter = $state(false);
  let printerTest = $state<ConnectionTestDto | null>(null);
  let scanningLan = $state(false);
  let lanFound = $state<DiscoveredPrinterDto[]>([]);
  let lanEmpty = $state(false);

  // Step 4B: Spooler + Auth
  let spoolUrl = $state("http://192.168.1.205:8740");
  let spoolOrigin = $state("Keyplate Studio");
  let spoolToken = $state("");
  let spoolHealthRes = $state<SpoolHealthDto | null>(null);
  let testingSpool = $state(false);
  let authAction = $state<"keep_open" | "bootstrap" | "login" | "register">("keep_open");
  let authUser = $state("admin");
  let authDisplay = $state("Studio Admin");
  let authPass = $state("");
  let authAvatar = $state<string | null>(null);

  let saving = $state(false);
  let errMsg = $state<string | null>(null);
  let okMsg = $state<string | null>(null);

  const locales = availableLocales();

  function pickExperience(next: ExperienceLevel) {
    experience = next;
    setExperienceLevel(next, true);
  }

  async function onPickWizardAvatar(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    try {
      authAvatar = await processAvatarFile(file);
    } catch (err) {
      errMsg = reportError("Wizard", err, false).summary;
    }
  }

  async function handleScanLan() {
    scanningLan = true;
    errMsg = null;
    lanEmpty = false;
    try {
      const list = await discoverPrintersInSubnet(null, "public");
      lanFound = list;
      lanEmpty = list.length === 0;
    } catch (e) {
      errMsg = reportError("Wizard", e, false).summary;
    } finally {
      scanningLan = false;
    }
  }

  function applyDiscovered(d: DiscoveredPrinterDto) {
    printerIp = d.ip;
    printerPort = d.port || 9100;
    printerName = d.model ?? d.sys_name ?? `Printer ${d.ip}`;
    printerTest = null;
  }

  async function handleTestPrinter() {
    testingPrinter = true;
    errMsg = null;
    printerTest = null;
    try {
      const res = await testPrinterConnection(printerIp, Number(printerPort) || 9100, "public");
      printerTest = res;
      if (res.model && !printerName.trim()) printerName = res.model;
    } catch (e) {
      errMsg = reportError("Wizard", e, false).summary;
    } finally {
      testingPrinter = false;
    }
  }

  async function handleTestSpooler() {
    testingSpool = true;
    errMsg = null;
    spoolHealthRes = null;
    try {
      const h = await spoolerHealth(spoolUrl, spoolToken);
      spoolHealthRes = h;
      if (h.auth_mode === "multiuser") authAction = "login";
    } catch (e) {
      const raw = String(e);
      if (raw.includes("401")) authAction = "login";
      errMsg = reportError("Wizard", e, false).summary;
    } finally {
      testingSpool = false;
    }
  }

  async function handleSaveSetup() {
    saving = true;
    errMsg = null;
    okMsg = null;
    setExperienceLevel(experience, true);
    try {
      if (mode === "standalone") {
        await saveSpoolerConfig({
          enabled: false,
          url: spoolUrl,
          token: spoolToken,
          origin_name: spoolOrigin,
        }).catch(() => {});

        if (printerName.trim() && printerIp.trim() && printerPpd.trim()) {
          const updated = await savePrinterProfile(
            {
              id: printerId,
              name: printerName.trim(),
              ip: printerIp.trim(),
              raw_port: Number(printerPort) || 9100,
              snmp_community: "public",
              ppd_path: printerPpd.trim(),
              default_cmyk_icc: config?.printers[0]?.default_cmyk_icc ?? null,
              model_profile: printerModel || null,
            },
            true
          );
          onConfigUpdated(updated, updated.default_printer);
        }
      } else {
        await saveSpoolerConfig({
          enabled: true,
          url: spoolUrl.trim(),
          token: spoolToken.trim(),
          origin_name: spoolOrigin.trim(),
        });

        if (authAction === "bootstrap" && authUser.trim() && authPass.length >= 6) {
          await spoolerAuthBootstrap({
            urlOverride: spoolUrl.trim(),
            username: authUser.trim(),
            displayName: authDisplay.trim() || authUser.trim(),
            password: authPass,
            avatarDataUrl: authAvatar,
          });
        } else if (authAction === "register" && authUser.trim() && authPass.length >= 6) {
          const reqUser = await spoolerAuthRegister({
            urlOverride: spoolUrl.trim(),
            username: authUser.trim(),
            displayName: authDisplay.trim() || authUser.trim(),
            password: authPass,
            avatarDataUrl: authAvatar,
          });
          okMsg = t("account.register_pending_ok", { user: reqUser.username });
          step = 5;
          return;
        } else if (authAction === "login" && authUser.trim() && authPass) {
          await spoolerAuthLogin({
            urlOverride: spoolUrl.trim(),
            username: authUser.trim(),
            password: authPass,
          });
        }
      }
      step = 5;
    } catch (e) {
      errMsg = reportError("Wizard", e, false).summary;
    } finally {
      saving = false;
    }
  }

  onMount(() => {
    const timer = setInterval(() => {
      if (step === 0) {
        greetIdx = (greetIdx + 1) % GREETINGS.length;
      }
    }, 2200);

    (async () => {
      const first = config?.printers[0];
      if (first) {
        printerId = first.id;
        printerName = first.name;
        printerIp = first.ip;
        printerPort = first.raw_port || 9100;
        printerPpd = first.ppd_path;
        printerModel = first.model_profile ?? "";
      }
      const [cat, sp] = await Promise.all([
        listPrinterCatalog().catch(() => []),
        getSpoolerConfig().catch(() => null),
      ]);
      catalog = cat;
      if (sp) {
        mode = sp.enabled ? "spooler" : "standalone";
        if (sp.url) spoolUrl = sp.url;
        if (sp.origin_name) spoolOrigin = sp.origin_name;
        spoolToken = sp.token;
      }
    })();

    return () => clearInterval(timer);
  });
</script>

<div class="onboard-backdrop" role="dialog" aria-modal="true" aria-label={t("wizard.step1_title")}>
  <span class="crop-mark tl" aria-hidden="true"></span>
  <span class="crop-mark tr" aria-hidden="true"></span>
  <span class="crop-mark bl" aria-hidden="true"></span>
  <span class="crop-mark br" aria-hidden="true"></span>

  {#if step === 0}
    <div class="hello-stage">
      <button type="button" class="hello-skip" onclick={onDone}>{t("wizard.skip")}</button>

      <div class="hello-center">
        <div class="hello-logo">
          <KeyplateLoader variant="inline" size={92} />
        </div>

        <div class="hello-word-box" aria-live="polite">
          {#key greetIdx}
            <h1 class="hello-word">{GREETINGS[greetIdx]}</h1>
          {/key}
        </div>

        <div class="hello-brand">
          <span class="hello-name">Keyplate</span>
          <span class="hello-dot" aria-hidden="true">·</span>
          <span class="hello-tag">{t("wizard.hello_sub")}</span>
        </div>

        <div class="hello-cta">
          <button type="button" class="btn-hero" onclick={() => (step = 1)}>
            <span>{t("wizard.start_btn")}</span>
            <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">
              <path d="M4.5 10h11m-4.2-4.2L15.5 10l-4.2 4.2" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
        </div>

        <div class="hello-langs">
          {#each locales as loc (loc.code)}
            <button
              type="button"
              class={["hello-lang-pill", { active: getLocale() === loc.code }]}
              onclick={() => setLocalePreference(loc.code)}
            >
              {loc.native_name}
            </button>
          {/each}
        </div>
      </div>

      <div class="hello-cmyk-bar" aria-hidden="true">
        <i class="c"></i><i class="m"></i><i class="y"></i><i class="k"></i>
      </div>
    </div>
  {:else}
    <div class="wiz-card">
      <header class="wiz-top">
        <div class="wiz-brand-mini">
          <img src="/keyplate-icon.png" alt="" class="wiz-mini-logo" />
          <strong>Keyplate</strong>
        </div>

        <div class="wiz-progress" aria-hidden="true">
          <span class={["pbar", { active: step >= 1 }]}></span>
          <span class={["pbar", { active: step >= 2 }]}></span>
          <span class={["pbar", { active: step >= 3 }]}></span>
          <span class={["pbar", { active: step >= 4 }]}></span>
          <span class={["pbar", { active: step >= 5 }]}></span>
        </div>

        <button type="button" class="wiz-skip-btn" onclick={onDone}>{t("wizard.skip")}</button>
      </header>

      <div class="wiz-stage">
        {#key step}
          <div class="wiz-pane">
            {#if step === 1}
              <span class="wiz-kicker mono">{t("wizard.step_language")} · 01 / 05</span>
              <h2>{t("wizard.step1_title")}</h2>
              <p class="muted">{t("wizard.step1_subtitle")}</p>

              <div class="choice-grid">
                {#each locales as loc (loc.code)}
                  <button
                    type="button"
                    class={["choice-tile", { selected: getLocale() === loc.code }]}
                    onclick={() => setLocalePreference(loc.code)}
                  >
                    <span class="tile-code mono">{loc.code.toUpperCase()}</span>
                    <strong>{loc.native_name}</strong>
                    <span class="muted small">{loc.name}</span>
                  </button>
                {/each}
              </div>
            {:else if step === 2}
              <span class="wiz-kicker mono">{t("wizard.step_profile")} · 02 / 05</span>
              <h2>{t("wizard.step_profile_title")}</h2>
              <p class="muted">{t("wizard.step_profile_subtitle")}</p>

              <div class="choice-grid">
                <button
                  type="button"
                  class={["mode-tile", { selected: experience === "basic" }]}
                  onclick={() => pickExperience("basic")}
                >
                  <div class="mode-tile-head">
                    <strong>{t("experience.basic_title")}</strong>
                    <span class="radio-ring"></span>
                  </div>
                  <p class="muted small">{t("experience.basic_hint")}</p>
                  <ul class="exp-list">
                    <li>{t("experience.basic_b1")}</li>
                    <li>{t("experience.basic_b2")}</li>
                    <li>{t("experience.basic_b3")}</li>
                  </ul>
                </button>

                <button
                  type="button"
                  class={["mode-tile", { selected: experience === "expert" }]}
                  onclick={() => pickExperience("expert")}
                >
                  <div class="mode-tile-head">
                    <strong>{t("experience.expert_title")}</strong>
                    <span class="radio-ring"></span>
                  </div>
                  <p class="muted small">{t("experience.expert_hint")}</p>
                  <ul class="exp-list">
                    <li>{t("experience.expert_b1")}</li>
                    <li>{t("experience.expert_b2")}</li>
                    <li>{t("experience.expert_b3")}</li>
                  </ul>
                </button>
              </div>
            {:else if step === 3}
              <span class="wiz-kicker mono">{t("wizard.step_mode")} · 03 / 05</span>
              <h2>{t("wizard.step2_title")}</h2>
              <p class="muted">{t("wizard.step2_subtitle")}</p>

              <div class="choice-grid">
                <button
                  type="button"
                  class={["mode-tile", { selected: mode === "standalone" }]}
                  onclick={() => (mode = "standalone")}
                >
                  <div class="mode-tile-head">
                    <strong>{t("wizard.mode_standalone_title")}</strong>
                    <span class="radio-ring"></span>
                  </div>
                  <p class="muted small">{t("wizard.mode_standalone_hint")}</p>
                </button>

                <button
                  type="button"
                  class={["mode-tile", { selected: mode === "spooler" }]}
                  onclick={() => (mode = "spooler")}
                >
                  <div class="mode-tile-head">
                    <strong>{t("wizard.mode_spooler_title")}</strong>
                    <span class="radio-ring"></span>
                  </div>
                  <p class="muted small">{t("wizard.mode_spooler_hint")}</p>
                </button>
              </div>
            {:else if step === 4 && mode === "standalone"}
              <span class="wiz-kicker mono">{t("wizard.step_setup")} · 04 / 05</span>
              <h2>{t("wizard.step3_standalone_title")}</h2>
              <p class="muted">{t("wizard.step3_standalone_subtitle")}</p>

              <div class="wiz-form">
                <div class="inline-row">
                  <button
                    type="button"
                    class="btn secondary sm"
                    disabled={scanningLan}
                    onclick={handleScanLan}
                  >
                    {scanningLan ? t("wizard.scan_lan_busy") : t("wizard.scan_lan_btn")}
                  </button>
                  {#if lanEmpty}
                    <span class="small muted">{t("wizard.scan_lan_none")}</span>
                  {/if}
                </div>

                {#if lanFound.length > 0}
                  <div class="wiz-disc-list">
                    {#each lanFound as d (d.ip)}
                      <button
                        type="button"
                        class={["wiz-disc-chip", { active: printerIp === d.ip }]}
                        onclick={() => applyDiscovered(d)}
                      >
                        <strong>{d.model ?? d.sys_name ?? d.ip}</strong>
                        <span class="mono muted">{d.ip}</span>
                      </button>
                    {/each}
                  </div>
                {/if}

                <label class="w-field">
                  <span>{t("settings.printers.display_name")}</span>
                  <input type="text" bind:value={printerName} />
                </label>

                <div class={experience === "expert" ? "w-grid-2" : ""}>
                  <label class="w-field">
                    <span>{t("settings.printers.ip_hostname")}</span>
                    <input type="text" class="mono" bind:value={printerIp} />
                  </label>
                  {#if experience === "expert"}
                    <label class="w-field">
                      <span>{t("settings.printers.raw_port")}</span>
                      <input type="number" class="mono" bind:value={printerPort} />
                    </label>
                  {/if}
                </div>

                {#if experience === "expert" && catalog.length > 0}
                  <label class="w-field">
                    <span>{t("settings.printers.catalog_profile")}</span>
                    <select bind:value={printerModel}>
                      <option value="">{t("settings.printers.catalog_auto")}</option>
                      {#each catalog as spec (spec.id)}
                        <option value={spec.id}>{spec.vendor} — {spec.family}</option>
                      {/each}
                    </select>
                  </label>
                {/if}

                <div class="inline-row">
                  <button
                    type="button"
                    class="btn secondary sm"
                    disabled={testingPrinter || !printerIp.trim()}
                    onclick={handleTestPrinter}
                  >
                    {testingPrinter ? t("settings.printers.testing") : t("settings.printers.test_connection")}
                  </button>
                  {#if printerTest}
                    <span class={["small", printerTest.tcp_ok ? "ok-txt" : "err-txt"]}>
                      {printerTest.message}
                    </span>
                  {/if}
                </div>
              </div>
            {:else if step === 4}
              <span class="wiz-kicker mono">{t("wizard.step_setup")} · 04 / 05</span>
              <h2>{t("wizard.step3_spooler_title")}</h2>
              <p class="muted">{t("wizard.step3_spooler_subtitle")}</p>

              <div class="wiz-form">
                <div class="w-grid-2">
                  <label class="w-field">
                    <span>{t("settings.spooler.url_label")}</span>
                    <input type="text" class="mono" placeholder="http://192.168.1.205:8740" bind:value={spoolUrl} />
                  </label>
                  <label class="w-field">
                    <span>{t("settings.spooler.origin_label")}</span>
                    <input type="text" placeholder={t("settings.spooler.origin_placeholder")} bind:value={spoolOrigin} />
                  </label>
                </div>

                <div class="inline-row">
                  <button
                    type="button"
                    class="btn secondary sm"
                    disabled={testingSpool || !spoolUrl.trim()}
                    onclick={handleTestSpooler}
                  >
                    {testingSpool ? t("settings.printers.testing") : t("settings.spooler.test_health")}
                  </button>
                  {#if spoolHealthRes}
                    <span class="small ok-txt">
                      {t("wizard.spooler_test_ok", {
                        version: spoolHealthRes.version,
                        mode: spoolHealthRes.auth_mode || "open",
                      })}
                    </span>
                  {/if}
                </div>

                <div class="auth-seg">
                  <button
                    type="button"
                    class={["seg-btn", { active: authAction === "keep_open" }]}
                    onclick={() => (authAction = "keep_open")}
                  >
                    {t("wizard.spooler_auth_keep_open")}
                  </button>
                  <button
                    type="button"
                    class={["seg-btn", { active: authAction === "bootstrap" }]}
                    onclick={() => (authAction = "bootstrap")}
                  >
                    {t("wizard.spooler_auth_open")}
                  </button>
                  <button
                    type="button"
                    class={["seg-btn", { active: authAction === "login" }]}
                    onclick={() => (authAction = "login")}
                  >
                    {t("wizard.spooler_auth_login")}
                  </button>
                  <button
                    type="button"
                    class={["seg-btn", { active: authAction === "register" }]}
                    onclick={() => (authAction = "register")}
                  >
                    {t("wizard.spooler_auth_register")}
                  </button>
                </div>

                {#if authAction === "bootstrap" || authAction === "login" || authAction === "register"}
                  {#if authAction === "bootstrap" || authAction === "register"}
                    <div class="inline-row">
                      <div class="wiz-avatar-preview">
                        {#if authAvatar}
                          <img src={authAvatar} alt="" />
                        {:else}
                          <span>{(authDisplay || authUser || "K").slice(0, 2).toUpperCase()}</span>
                        {/if}
                      </div>
                      <label class="btn secondary sm" style="cursor:pointer;">
                        <span>{t("account.avatar_pick")}</span>
                        <input type="file" accept="image/png,image/jpeg,image/webp" style="display:none;" onchange={onPickWizardAvatar} />
                      </label>
                      {#if authAvatar}
                        <button type="button" class="link-btn small" onclick={() => (authAvatar = null)}>
                          {t("account.avatar_remove")}
                        </button>
                      {/if}
                    </div>
                  {/if}

                  <div class="w-grid-2">
                    <label class="w-field">
                      <span>{t("account.username")}</span>
                      <input type="text" bind:value={authUser} />
                    </label>
                    {#if authAction === "bootstrap" || authAction === "register"}
                      <label class="w-field">
                        <span>{t("account.display_name")}</span>
                        <input type="text" bind:value={authDisplay} />
                      </label>
                    {/if}
                    <label class="w-field span-2">
                      <span>{t("account.password")}</span>
                      <input type="password" bind:value={authPass} />
                    </label>
                  </div>
                {/if}
              </div>
            {:else}
              <div class="ready-center">
                <div class="ready-badge" aria-hidden="true">
                  <svg viewBox="0 0 28 28" fill="none" stroke="currentColor" stroke-width="2.2">
                    <circle cx="14" cy="14" r="11" />
                    <path d="M9.5 14.3 12.6 17.4 18.8 11.2" stroke-linecap="round" stroke-linejoin="round" />
                  </svg>
                </div>
                <span class="wiz-kicker mono">{t("wizard.step_ready")} · 05 / 05</span>
                <h2>{t("wizard.ready_title")}</h2>
                <span class="ready-pill mono">
                  {t("wizard.ready_summary", {
                    profile: experience === "basic" ? t("experience.basic_short") : t("experience.expert_short"),
                    mode: mode === "spooler" ? t("mode.spooler") : t("mode.standalone"),
                  })}
                </span>
                <p class="muted ready-sub">{t("wizard.ready_subtitle")}</p>

                {#if okMsg}
                  <div class="wiz-ok">{okMsg}</div>
                {/if}

                <div class="ready-actions">
                  <button type="button" class="btn-hero" onclick={onStartTour}>
                    <span>{t("wizard.start_tour_btn")}</span>
                  </button>
                  <button type="button" class="btn secondary" onclick={onDone}>
                    {t("wizard.enter_directly_btn")}
                  </button>
                </div>
              </div>
            {/if}

            {#if errMsg}
              <div class="wiz-err">{errMsg}</div>
            {/if}
          </div>
        {/key}
      </div>

      {#if step < 5}
        <footer class="wiz-foot">
          <button
            type="button"
            class="btn secondary sm"
            onclick={() => {
              errMsg = null;
              step = (step - 1) as WizardStep;
            }}
          >
            {t("wizard.back")}
          </button>

          {#if step < 4}
            <button
              type="button"
              class="btn primary sm"
              onclick={() => {
                errMsg = null;
                if (step === 2) setExperienceLevel(experience, true);
                step = (step + 1) as WizardStep;
              }}
            >
              {t("wizard.next")}
            </button>
          {:else}
            <button type="button" class="btn primary sm" disabled={saving} onclick={handleSaveSetup}>
              {saving ? t("settings.printers.saving") : t("wizard.next")}
            </button>
          {/if}
        </footer>
      {/if}
    </div>
  {/if}
</div>

<style>
  .onboard-backdrop {
    position: fixed;
    inset: 0;
    z-index: 9000;
    display: grid;
    place-items: center;
    padding: max(20px, env(safe-area-inset-top)) max(18px, env(safe-area-inset-right))
      max(20px, env(safe-area-inset-bottom)) max(18px, env(safe-area-inset-left));
    background:
      radial-gradient(circle at 22% 24%, rgba(0, 168, 232, 0.055), transparent 42%),
      radial-gradient(circle at 78% 76%, rgba(230, 0, 126, 0.045), transparent 42%),
      linear-gradient(180deg, #faf9f6 0%, #f1efe9 100%);
    animation: ob-fade 0.3s ease;
  }

  @keyframes ob-fade {
    from { opacity: 0; }
    to { opacity: 1; }
  }

  .crop-mark {
    position: fixed;
    width: 18px;
    height: 18px;
    pointer-events: none;
    opacity: 0.25;
  }
  .crop-mark.tl { top: 20px; left: 20px; border-top: 1.5px solid #152033; border-left: 1.5px solid #152033; }
  .crop-mark.tr { top: 20px; right: 20px; border-top: 1.5px solid #152033; border-right: 1.5px solid #152033; }
  .crop-mark.bl { bottom: 20px; left: 20px; border-bottom: 1.5px solid #152033; border-left: 1.5px solid #152033; }
  .crop-mark.br { bottom: 20px; right: 20px; border-bottom: 1.5px solid #152033; border-right: 1.5px solid #152033; }

  .hello-stage {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
  }

  .hello-skip {
    position: fixed;
    top: max(22px, env(safe-area-inset-top));
    right: max(28px, env(safe-area-inset-right));
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 0.82rem;
    font-weight: 600;
    cursor: pointer;
    padding: 6px 10px;
    border-radius: 8px;
  }
  .hello-skip:hover { background: rgba(24, 24, 27, 0.06); color: var(--text); }

  .hello-center {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    max-width: 480px;
    width: 100%;
  }

  .hello-word-box {
    height: 76px;
    display: grid;
    place-items: center;
    overflow: hidden;
  }

  .hello-word {
    margin: 0;
    font-size: clamp(2.6rem, 7vw, 4rem);
    font-weight: 800;
    letter-spacing: -0.04em;
    color: #151618;
    line-height: 1;
    animation: hello-word-in 0.55s cubic-bezier(0.22, 1, 0.36, 1);
  }

  @keyframes hello-word-in {
    from { opacity: 0; transform: translateY(14px); filter: blur(6px); }
    to { opacity: 1; transform: translateY(0); filter: blur(0); }
  }

  .hello-brand {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: center;
    font-size: 0.86rem;
    color: var(--muted);
  }
  .hello-name { font-weight: 700; color: var(--text); }

  .hello-cta { margin-top: 10px; }

  .btn-hero {
    appearance: none;
    border: 0;
    background: #151618;
    color: #ffffff;
    border-radius: 999px;
    padding: 12px 26px;
    font-size: 0.9rem;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 9px;
    cursor: pointer;
    box-shadow: 0 12px 28px -8px rgba(21, 22, 24, 0.38);
    transition: transform 0.16s ease, background 0.16s ease, box-shadow 0.16s ease;
  }
  .btn-hero:hover {
    background: #272930;
    transform: translateY(-1px);
    box-shadow: 0 16px 34px -8px rgba(21, 22, 24, 0.44);
  }
  .btn-hero svg { width: 17px; height: 17px; }

  .hello-langs {
    margin-top: 12px;
    display: inline-flex;
    gap: 6px;
    flex-wrap: wrap;
    justify-content: center;
  }

  .hello-lang-pill {
    appearance: none;
    border: 1px solid rgba(24, 24, 27, 0.12);
    background: rgba(255, 255, 255, 0.65);
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 600;
    padding: 5px 12px;
    border-radius: 999px;
    cursor: pointer;
    transition: background 0.14s ease, color 0.14s ease, border-color 0.14s ease;
  }
  .hello-lang-pill.active {
    background: #ffffff;
    border-color: var(--ink);
    color: var(--ink);
    box-shadow: 0 2px 8px rgba(15, 23, 42, 0.08);
  }

  .hello-cmyk-bar {
    position: fixed;
    bottom: max(22px, env(safe-area-inset-bottom));
    display: inline-flex;
    gap: 6px;
  }
  .hello-cmyk-bar i { width: 18px; height: 3px; border-radius: 999px; }
  .hello-cmyk-bar .c { background: #00a8e8; }
  .hello-cmyk-bar .m { background: #e6007e; }
  .hello-cmyk-bar .y { background: #f7dc00; }
  .hello-cmyk-bar .k { background: #152033; }

  .wiz-card {
    width: min(680px, 100%);
    max-height: min(88vh, 690px);
    background: rgba(255, 255, 255, 0.92);
    backdrop-filter: blur(22px) saturate(160%);
    -webkit-backdrop-filter: blur(22px) saturate(160%);
    border: 1px solid rgba(24, 24, 27, 0.11);
    border-radius: 18px;
    box-shadow:
      0 28px 72px -18px rgba(15, 23, 42, 0.24),
      0 4px 16px -4px rgba(15, 23, 42, 0.08),
      inset 0 1px 0 rgba(255, 255, 255, 0.85);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    animation: card-enter 0.28s cubic-bezier(0.22, 1, 0.36, 1);
  }

  @keyframes card-enter {
    from { opacity: 0; transform: translateY(12px) scale(0.985); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }

  .wiz-top {
    padding: 14px 20px;
    border-bottom: 1px solid rgba(24, 24, 27, 0.08);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
  }

  .wiz-brand-mini {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 0.88rem;
  }
  .wiz-mini-logo { width: 22px; height: 22px; display: block; }

  .wiz-progress {
    display: inline-flex;
    gap: 6px;
  }
  .pbar {
    width: 24px;
    height: 3.5px;
    border-radius: 999px;
    background: rgba(24, 24, 27, 0.12);
    transition: background 0.24s ease;
  }
  .pbar.active { background: var(--ink); }

  .wiz-skip-btn {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
    cursor: pointer;
  }
  .wiz-skip-btn:hover { color: var(--text); }

  .wiz-stage {
    flex: 1;
    overflow-y: auto;
    padding: 24px 26px;
  }

  .wiz-pane {
    display: flex;
    flex-direction: column;
    gap: 14px;
    animation: pane-slide 0.24s cubic-bezier(0.22, 1, 0.36, 1);
  }

  @keyframes pane-slide {
    from { opacity: 0; transform: translateX(10px); }
    to { opacity: 1; transform: translateX(0); }
  }

  .wiz-kicker {
    font-size: 0.68rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--muted);
  }

  .wiz-pane h2 {
    margin: -4px 0 0;
    font-size: 1.32rem;
    letter-spacing: -0.025em;
  }

  .wiz-pane > p {
    margin: -6px 0 4px;
    font-size: 0.85rem;
    line-height: 1.48;
  }

  .choice-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 11px;
  }

  .choice-tile,
  .mode-tile {
    appearance: none;
    text-align: left;
    border: 1.5px solid rgba(24, 24, 27, 0.13);
    border-radius: 12px;
    background: rgba(250, 249, 246, 0.75);
    padding: 15px 16px;
    cursor: pointer;
    color: var(--text);
    display: flex;
    flex-direction: column;
    gap: 4px;
    transition: border-color 0.15s ease, background 0.15s ease, box-shadow 0.15s ease;
  }
  .choice-tile:hover,
  .mode-tile:hover { border-color: rgba(24, 24, 27, 0.38); }
  .choice-tile.selected,
  .mode-tile.selected {
    background: #ffffff;
    border-color: var(--ink);
    box-shadow: 0 0 0 1px var(--ink), 0 8px 20px -12px rgba(15, 23, 42, 0.22);
  }

  .tile-code { font-size: 0.69rem; font-weight: 800; color: var(--muted); }
  .mode-tile-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .mode-tile p { margin: 4px 0 0; line-height: 1.42; }

  .exp-list {
    margin: 8px 0 0;
    padding: 8px 0 0 16px;
    border-top: 1px solid rgba(24, 24, 27, 0.08);
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.75rem;
    line-height: 1.38;
    color: var(--muted);
  }

  .radio-ring {
    width: 15px;
    height: 15px;
    border-radius: 50%;
    border: 2px solid var(--border-strong);
    flex-shrink: 0;
  }
  .mode-tile.selected .radio-ring {
    border-color: var(--ink);
    background: radial-gradient(circle, var(--ink) 45%, transparent 50%);
  }

  .wiz-form { display: flex; flex-direction: column; gap: 11px; }
  .w-grid-2 { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .span-2 { grid-column: 1 / -1; }

  .wiz-disc-list {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .wiz-disc-chip {
    appearance: none;
    border: 1px solid var(--border-strong);
    background: var(--surface-alt);
    color: var(--text);
    border-radius: 8px;
    padding: 6px 10px;
    font-size: 0.76rem;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }
  .wiz-disc-chip.active {
    border-color: var(--ink);
    background: #ffffff;
    box-shadow: 0 0 0 1px var(--ink);
  }

  .w-field { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .w-field span { font-size: 0.74rem; color: var(--muted); font-weight: 500; }
  .w-field input,
  .w-field select {
    width: 100%;
    border: 1px solid rgba(24, 24, 27, 0.16);
    border-radius: 8px;
    padding: 8px 10px;
    font-size: 0.83rem;
    background: #ffffff;
    color: var(--text);
  }

  .inline-row { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }

  .auth-seg { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px; }
  .seg-btn {
    appearance: none;
    border: 1px solid rgba(24, 24, 27, 0.14);
    background: rgba(250, 249, 246, 0.8);
    color: var(--text);
    border-radius: 8px;
    padding: 7px 9px;
    font-size: 0.73rem;
    font-weight: 600;
    cursor: pointer;
  }
  .seg-btn.active { background: var(--ink); border-color: var(--ink); color: #ffffff; }

  .wiz-avatar-preview {
    width: 38px;
    height: 38px;
    border-radius: 50%;
    background: #151618;
    color: #fff;
    display: grid;
    place-items: center;
    font-size: 0.74rem;
    font-weight: 700;
    overflow: hidden;
  }
  .wiz-avatar-preview img { width: 100%; height: 100%; object-fit: cover; display: block; }

  .ready-center {
    padding: 18px 8px 8px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
  }
  .ready-badge {
    width: 54px;
    height: 54px;
    border-radius: 50%;
    background: #f0fdf4;
    border: 1px solid #bbf7d0;
    color: #166534;
    display: grid;
    place-items: center;
    margin-bottom: 4px;
  }
  .ready-badge svg { width: 28px; height: 28px; }
  .ready-pill {
    font-size: 0.73rem;
    padding: 4px 10px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--surface-alt);
    color: var(--text);
  }
  .ready-sub { max-width: 440px; }
  .ready-actions {
    margin-top: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .ok-txt { color: #166534; }
  .err-txt { color: #991b1b; }
  .wiz-err {
    padding: 9px 12px;
    border-radius: 8px;
    background: #fef2f2;
    border: 1px solid #fecaca;
    color: #991b1b;
    font-size: 0.78rem;
  }
  .wiz-ok {
    padding: 9px 12px;
    border-radius: 8px;
    background: #f0fdf4;
    border: 1px solid #bbf7d0;
    color: #166534;
    font-size: 0.78rem;
  }

  .wiz-foot {
    padding: 13px 20px;
    background: rgba(250, 249, 246, 0.72);
    border-top: 1px solid rgba(24, 24, 27, 0.08);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  @media (max-width: 640px) {
    .crop-mark { display: none; }
    .wiz-stage { padding: 18px 16px; }
    .choice-grid,
    .w-grid-2,
    .auth-seg { grid-template-columns: 1fr; }
    .pbar { width: 16px; }
  }
</style>