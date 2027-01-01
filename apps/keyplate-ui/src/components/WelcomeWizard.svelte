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
    discoverLanSpoolers,
    discoverPrintersInSubnet,
    getVirtualIppHostInfo,
    installVirtualIppPrinter,
    listPrinterCatalog,
    savePrinterProfile,
    testPrinterConnection,
    type ConnectionTestDto,
    type DiscoveredPrinterDto,
    type DiscoveredSpoolerDto,
    type PrinterModelSpecDto,
    type VirtualIppHostInfoDto,
  } from "../lib/settingsApi";
  import {
    getSpoolerConfig,
    saveSpoolerConfig,
    spoolerAuthBootstrap,
    spoolerAuthLogin,
    spoolerAuthLogout,
    spoolerAuthMe,
    spoolerAuthRegister,
    spoolerHealth,
    type SpoolAuthMeDto,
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
    isReconfigure = false,
    onDone,
    onStartTour,
    onConfigUpdated,
  }: {
    config: KeyplateConfig | null;
    isReconfigure?: boolean;
    onDone: () => void;
    onStartTour: () => void;
    onConfigUpdated: (next: KeyplateConfig, focusPrinterId?: string) => void;
  } = $props();

  let step = $state<WizardStep>(0);
  let navDir = $state<"fwd" | "back">("fwd");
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

  // Step 4B: Spooler + Discovery + Auth + Optional Virtual IPP
  let initialSpoolUrl = $state("");
  let spoolUrl = $state("http://192.168.1.205:8740");
  let spoolOrigin = $state("Keyplate Studio");
  let spoolToken = $state("");
  let activeSession = $state<SpoolAuthMeDto | null>(null);
  let spoolHealthRes = $state<SpoolHealthDto | null>(null);
  let testingSpool = $state(false);
  let scanningSpoolers = $state(false);
  let foundSpoolers = $state<DiscoveredSpoolerDto[]>([]);
  let spoolScanEmpty = $state(false);
  let authAction = $state<"keep_open" | "bootstrap" | "login" | "register">("keep_open");
  let authUser = $state("admin");
  let authDisplay = $state("Studio Admin");
  let authPass = $state("");
  let authAvatar = $state<string | null>(null);
  let hostInfo = $state<VirtualIppHostInfoDto | null>(null);
  let installIppOnSave = $state(false);

  let saving = $state(false);
  let errMsg = $state<string | null>(null);
  let okMsg = $state<string | null>(null);

  const locales = availableLocales();

  const railSteps = $derived([
    { num: 1 as WizardStep, code: "01", label: t("wizard.step_language") },
    { num: 2 as WizardStep, code: "02", label: t("wizard.step_profile") },
    { num: 3 as WizardStep, code: "03", label: t("wizard.step_mode") },
    { num: 4 as WizardStep, code: "04", label: t("wizard.step_setup") },
    { num: 5 as WizardStep, code: "05", label: t("wizard.step_ready") },
  ]);

  function goStep(target: WizardStep) {
    errMsg = null;
    navDir = target >= step ? "fwd" : "back";
    if (step === 2) setExperienceLevel(experience, true);
    step = target;
  }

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

  async function handleScanSpoolers() {
    scanningSpoolers = true;
    errMsg = null;
    spoolScanEmpty = false;
    try {
      const list = await discoverLanSpoolers(null, 8740);
      foundSpoolers = list;
      spoolScanEmpty = list.length === 0;
      if (list.length === 1) {
        applyDiscoveredSpooler(list[0]);
      }
    } catch (e) {
      errMsg = reportError("Wizard", e, false).summary;
    } finally {
      scanningSpoolers = false;
    }
  }

  function applyDiscoveredSpooler(sp: DiscoveredSpoolerDto) {
    if (sp.url !== spoolUrl.trim()) {
      spoolToken = "";
      activeSession = null;
    }
    spoolUrl = sp.url;
    spoolHealthRes = null;
    if (sp.auth_required) {
      authAction = "login";
    }
  }

  async function handleDisconnectExistingSession() {
    errMsg = null;
    await spoolerAuthLogout().catch(() => {});
    spoolToken = "";
    activeSession = null;
    authAction = "login";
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
    const targetUrl = spoolUrl.trim();
    const effectiveTok = targetUrl === initialSpoolUrl ? spoolToken : "";
    try {
      const h = await spoolerHealth(targetUrl, effectiveTok);
      spoolHealthRes = h;
      if (h.auth_mode === "multiuser" && !activeSession) authAction = "login";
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
        // Esce pulitamente dall'eventuale sessione Spooler precedente
        await spoolerAuthLogout().catch(() => {});
        spoolToken = "";
        activeSession = null;

        await saveSpoolerConfig({
          enabled: false,
          url: spoolUrl.trim(),
          token: "",
          origin_name: spoolOrigin.trim(),
        }).catch(() => {});

        if (printerName.trim() && printerIp.trim()) {
          const fallbackPpd = printerPpd.trim() || "tests/fixtures/bizhub-c224e.ppd";
          const updated = await savePrinterProfile(
            {
              id: printerId,
              name: printerName.trim(),
              ip: printerIp.trim(),
              raw_port: Number(printerPort) || 9100,
              snmp_community: "public",
              ppd_path: fallbackPpd,
              default_cmyk_icc: config?.printers[0]?.default_cmyk_icc ?? null,
              model_profile: printerModel || null,
            },
            true
          );
          onConfigUpdated(updated, updated.default_printer);
        }
      } else {
        const cleanUrl = spoolUrl.trim().replace(/\/+$/, "");
        const urlChanged = initialSpoolUrl.length > 0 && cleanUrl !== initialSpoolUrl;
        const tokenToKeep = urlChanged || authAction !== "keep_open" ? "" : spoolToken.trim();

        await saveSpoolerConfig({
          enabled: true,
          url: cleanUrl,
          token: tokenToKeep,
          origin_name: spoolOrigin.trim(),
        });

        const notices: string[] = [];

        if (authAction === "bootstrap" && authUser.trim() && authPass.length >= 6) {
          await spoolerAuthBootstrap({
            urlOverride: cleanUrl,
            username: authUser.trim(),
            displayName: authDisplay.trim() || authUser.trim(),
            password: authPass,
            avatarDataUrl: authAvatar,
          });
        } else if (authAction === "register" && authUser.trim() && authPass.length >= 6) {
          const reqUser = await spoolerAuthRegister({
            urlOverride: cleanUrl,
            username: authUser.trim(),
            displayName: authDisplay.trim() || authUser.trim(),
            password: authPass,
            avatarDataUrl: authAvatar,
          });
          notices.push(t("account.register_pending_ok", { user: reqUser.username }));
        } else if (authAction === "login" && authUser.trim() && authPass) {
          await spoolerAuthLogin({
            urlOverride: cleanUrl,
            username: authUser.trim(),
            password: authPass,
          });
        }

        if (installIppOnSave && hostInfo?.can_auto_install && cleanUrl) {
          const ippUrl = `${cleanUrl}/ipp/print`;
          const ippRes = await installVirtualIppPrinter("Keyplate Studio Hold", ippUrl).catch(
            () => null
          );
          if (ippRes?.ok) {
            notices.push(t("wizard.ipp_install_ok", { name: ippRes.queue_name }));
          } else {
            notices.push(t("wizard.ipp_install_warn"));
          }
        }

        if (notices.length > 0) okMsg = notices.join(" ");
      }
      goStep(5);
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
      const [cat, sp, hi] = await Promise.all([
        listPrinterCatalog().catch(() => []),
        getSpoolerConfig().catch(() => null),
        getVirtualIppHostInfo().catch(() => null),
      ]);
      catalog = cat;
      hostInfo = hi;
      if (sp) {
        mode = sp.enabled ? "spooler" : "standalone";
        if (sp.url) {
          spoolUrl = sp.url;
          initialSpoolUrl = sp.url.trim().replace(/\/+$/, "");
        }
        if (sp.origin_name) spoolOrigin = sp.origin_name;
        spoolToken = sp.token;
        if (sp.enabled && sp.url) {
          const me = await spoolerAuthMe(sp.url, sp.token).catch(() => null);
          if (me && me.auth_mode === "multiuser") {
            activeSession = me;
          }
        }
      }
    })();

    return () => clearInterval(timer);
  });
</script>

<div class="onboard-backdrop" role="dialog" aria-modal="true" aria-label={t("wizard.step1_title")}>
  <div class="ob-cmyk-top" aria-hidden="true">
    <i class="c"></i><i class="m"></i><i class="y"></i><i class="k"></i>
  </div>

  <span class="crop-mark tl" aria-hidden="true"></span>
  <span class="crop-mark tr" aria-hidden="true"></span>
  <span class="crop-mark bl" aria-hidden="true"></span>
  <span class="crop-mark br" aria-hidden="true"></span>

  {#if step === 0}
    <div class="hello-stage">
      <button type="button" class="hello-skip" onclick={onDone}>{t("wizard.skip")}</button>

      <div class="hello-center">
        <div class="hello-logo">
          <KeyplateLoader variant="inline" size={96} />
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
          <button type="button" class="btn-hero" onclick={() => goStep(1)}>
            <span>{isReconfigure ? t("wizard.reconfigure_btn") : t("wizard.start_btn")}</span>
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
    <div class="wiz-shell">
      <div class="wiz-hairline" aria-hidden="true">
        <i class="c"></i><i class="m"></i><i class="y"></i><i class="k"></i>
      </div>

      <div class="wiz-grid">
        <aside class="wiz-rail">
          <div class="rail-brand">
            <img src="/keyplate-icon.png" alt="" class="rail-logo" />
            <div>
              <strong>Keyplate</strong>
              <span>{t("app.studio_subtitle")}</span>
            </div>
          </div>

          <ol class="rail-steps">
            {#each railSteps as rs (rs.num)}
              {@const done = step > rs.num}
              {@const active = step === rs.num}
              <li>
                <button
                  type="button"
                  class={["rail-step", { done, active }]}
                  disabled={rs.num > step}
                  onclick={() => rs.num < step && goStep(rs.num)}
                >
                  <span class="rail-dot mono">
                    {#if done}
                      <svg viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                        <path d="M3 7.3 5.8 10 11 4.3" stroke-linecap="round" stroke-linejoin="round" />
                      </svg>
                    {:else}
                      {rs.code}
                    {/if}
                  </span>
                  <span class="rail-lbl">{rs.label}</span>
                </button>
              </li>
            {/each}
          </ol>

          <div class="rail-summary">
            <span class="rail-sum-kicker">{t("wizard.rail_summary_label")}</span>
            <div class="rail-pills mono">
              <span>{getLocale().toUpperCase()}</span>
              <span>{experience === "basic" ? t("experience.basic_short") : t("experience.expert_short")}</span>
              <span>{mode === "spooler" ? t("mode.spooler") : t("mode.standalone")}</span>
            </div>
          </div>
        </aside>

        <div class="wiz-main">
          <header class="wiz-top">
            <div class="wiz-mobile-brand">
              <img src="/keyplate-icon.png" alt="" class="wiz-mini-logo" />
              <strong>Keyplate</strong>
            </div>

            <div class="wiz-progress" aria-hidden="true">
              {#each railSteps as rs (rs.num)}
                <span class={["pbar", { active: step >= rs.num }]}></span>
              {/each}
            </div>

            <button type="button" class="wiz-skip-btn" onclick={onDone}>{t("wizard.skip")}</button>
          </header>

          <div class="wiz-stage">
            {#key step}
              <div class={["wiz-pane", navDir]}>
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
                        <div class="mode-tile-head">
                          <span class="tile-code mono">{loc.code.toUpperCase()}</span>
                          <span class="radio-ring"></span>
                        </div>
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

                  <div class={["live-preview-box", experience]}>
                    <div class="lp-bar">
                      <span class="lp-title mono">{t("wizard.preview_label")}</span>
                      <span class="lp-cap">
                        {experience === "basic"
                          ? t("wizard.preview_basic_caption")
                          : t("wizard.preview_expert_caption")}
                      </span>
                    </div>
                    <div class="lp-frame" aria-hidden="true">
                      <div class="lp-side">
                        <i class="on"></i><i></i><i></i><i></i>
                      </div>
                      <div class="lp-ctrl">
                        <div class="lp-tabs">
                          <span class="active"></span>
                          {#if experience === "expert"}
                            <span></span><span></span><span></span>
                          {/if}
                        </div>
                        <div class="lp-row"></div>
                        <div class="lp-row short"></div>
                        {#if experience === "expert"}
                          <div class="lp-row"></div>
                          <div class="lp-sliders"><i></i><i></i></div>
                        {/if}
                        <div class="lp-cta"></div>
                      </div>
                      <div class="lp-stage">
                        {#if experience === "expert"}
                          <div class="lp-plates">
                            <i class="c">C</i><i class="m">M</i><i class="y">Y</i><i class="k">K</i>
                            <span class="lp-tac">TAC</span>
                          </div>
                        {/if}
                        <div class={["lp-sheet", { expert: experience === "expert" }]}>
                          <div class="lp-art"></div>
                        </div>
                      </div>
                    </div>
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

                  <div class="topo-strip" aria-hidden="true">
                    {#if mode === "standalone"}
                      <div class="topo-node"><strong>{t("wizard.topo_device")}</strong></div>
                      <div class="topo-wire"><i class="pulse"></i></div>
                      <div class="topo-node accent"><strong>{t("wizard.topo_printer")}</strong></div>
                    {:else}
                      <div class="topo-node"><strong>{t("wizard.topo_devices")}</strong></div>
                      <div class="topo-wire"><i class="pulse"></i></div>
                      <div class="topo-node accent"><strong>{t("wizard.topo_spooler")}</strong></div>
                      <div class="topo-wire"><i class="pulse p2"></i></div>
                      <div class="topo-node"><strong>{t("wizard.topo_printer")}</strong></div>
                    {/if}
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
                    <div class="inline-row">
                      <button
                        type="button"
                        class="btn secondary sm"
                        disabled={scanningSpoolers}
                        onclick={handleScanSpoolers}
                      >
                        {scanningSpoolers ? t("wizard.scan_spooler_busy") : t("wizard.scan_spooler_btn")}
                      </button>
                      {#if spoolScanEmpty}
                        <span class="small muted">{t("wizard.scan_spooler_none")}</span>
                      {/if}
                    </div>

                    {#if foundSpoolers.length > 0}
                      <div class="wiz-disc-list">
                        {#each foundSpoolers as sp (sp.url)}
                          <button
                            type="button"
                            class={["wiz-disc-chip", { active: spoolUrl.trim() === sp.url }]}
                            onclick={() => applyDiscoveredSpooler(sp)}
                          >
                            <strong>{sp.ip}:{sp.port}</strong>
                            <span class="mono muted">
                              {sp.version ? `v${sp.version}` : "Spooler"} · {sp.auth_mode}
                            </span>
                          </button>
                        {/each}
                      </div>
                    {/if}

                    {#if activeSession}
                      <div class="session-strip">
                        <span>
                          {t("wizard.active_session_note", {
                            user: activeSession.user.display_name || activeSession.user.username,
                          })}
                        </span>
                        <button
                          type="button"
                          class="btn secondary sm"
                          onclick={handleDisconnectExistingSession}
                        >
                          {t("wizard.disconnect_session")}
                        </button>
                      </div>
                    {/if}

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

                    {#if hostInfo?.can_auto_install}
                      <label class="ipp-opt-row">
                        <input type="checkbox" bind:checked={installIppOnSave} />
                        <span>{t("wizard.ipp_install_opt", { os: hostInfo.os_label })}</span>
                      </label>
                    {/if}
                  </div>
                {:else}
                  <div class="ready-center">
                    <div class="ready-seal" aria-hidden="true">
                      <svg viewBox="0 0 64 64" fill="none">
                        <circle cx="32" cy="32" r="26" class="seal-ring" />
                        <path d="M 21 33 L 28.5 40.5 L 44 24.5" class="seal-check" />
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
                onclick={() => goStep((step - 1) as WizardStep)}
              >
                {t("wizard.back")}
              </button>

              {#if step < 4}
                <button
                  type="button"
                  class="btn primary sm"
                  onclick={() => goStep((step + 1) as WizardStep)}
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
      </div>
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
    background: #f2f3f6;
    animation: ob-fade 0.28s ease;
  }

  .ob-cmyk-top {
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    height: 3px;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    z-index: 9005;
  }
  .ob-cmyk-top .c, .wiz-hairline .c, .hello-cmyk-bar .c { background: #0095d9; }
  .ob-cmyk-top .m, .wiz-hairline .m, .hello-cmyk-bar .m { background: #d11572; }
  .ob-cmyk-top .y, .wiz-hairline .y, .hello-cmyk-bar .y { background: #e5b400; }
  .ob-cmyk-top .k, .wiz-hairline .k, .hello-cmyk-bar .k { background: #181a1f; }

  @keyframes ob-fade {
    from { opacity: 0; }
    to { opacity: 1; }
  }

  .crop-mark {
    position: fixed;
    width: 18px;
    height: 18px;
    pointer-events: none;
    opacity: 0.26;
  }
  .crop-mark.tl { top: 22px; left: 22px; border-top: 1.5px solid #152033; border-left: 1.5px solid #152033; }
  .crop-mark.tr { top: 22px; right: 22px; border-top: 1.5px solid #152033; border-right: 1.5px solid #152033; }
  .crop-mark.bl { bottom: 22px; left: 22px; border-bottom: 1.5px solid #152033; border-left: 1.5px solid #152033; }
  .crop-mark.br { bottom: 22px; right: 22px; border-bottom: 1.5px solid #152033; border-right: 1.5px solid #152033; }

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
    color: #131417;
    line-height: 1;
    animation: hello-word-in 0.52s cubic-bezier(0.22, 1, 0.36, 1);
  }

  @keyframes hello-word-in {
    from { opacity: 0; transform: translateY(18px); }
    to { opacity: 1; transform: translateY(0); }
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
    background: #131417;
    color: #ffffff;
    border-radius: 999px;
    padding: 12px 26px;
    font-size: 0.9rem;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 9px;
    cursor: pointer;
    box-shadow: 0 12px 28px -8px rgba(19, 20, 23, 0.38);
    transition: transform 0.16s ease, background 0.16s ease, box-shadow 0.16s ease;
  }
  .btn-hero:hover {
    background: #252830;
    transform: translateY(-1px);
    box-shadow: 0 16px 34px -8px rgba(19, 20, 23, 0.44);
  }
  .btn-hero svg { width: 17px; height: 17px; transition: transform 0.18s ease; }
  .btn-hero:hover svg { transform: translateX(3px); }

  .hello-langs {
    margin-top: 10px;
    display: inline-flex;
    gap: 6px;
    flex-wrap: wrap;
    justify-content: center;
  }

  .hello-lang-pill {
    appearance: none;
    border: 1px solid var(--border-strong);
    background: #ffffff;
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 600;
    padding: 5px 13px;
    border-radius: 999px;
    cursor: pointer;
  }
  .hello-lang-pill.active {
    border-color: var(--ink);
    color: var(--ink);
    box-shadow: 0 0 0 1px var(--ink);
  }

  .hello-cmyk-bar {
    position: fixed;
    bottom: max(22px, env(safe-area-inset-bottom));
    display: inline-flex;
    gap: 6px;
  }
  .hello-cmyk-bar i { width: 20px; height: 3px; border-radius: 999px; }

  .wiz-shell {
    width: min(860px, 100%);
    max-height: min(88vh, 660px);
    background: #ffffff;
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    box-shadow: 0 28px 72px -18px rgba(15, 23, 42, 0.24), 0 4px 16px -4px rgba(15, 23, 42, 0.08);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    animation: card-enter 0.28s cubic-bezier(0.22, 1, 0.36, 1);
  }

  @keyframes card-enter {
    from { opacity: 0; transform: translateY(12px) scale(0.985); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }

  .wiz-hairline {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    height: 2px;
    flex-shrink: 0;
  }

  .wiz-grid {
    display: grid;
    grid-template-columns: 236px minmax(0, 1fr);
    flex: 1;
    min-height: 0;
  }

  .wiz-rail {
    background: #131417;
    color: #d4d6dc;
    padding: 22px 18px 18px;
    display: flex;
    flex-direction: column;
    gap: 24px;
    border-right: 1px solid #24262d;
  }

  .rail-brand { display: flex; align-items: center; gap: 10px; }
  .rail-logo { width: 32px; height: 32px; display: block; flex-shrink: 0; }
  .rail-brand strong { display: block; font-size: 0.98rem; color: #ffffff; line-height: 1.1; }
  .rail-brand span {
    display: block;
    font-size: 0.64rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #878b96;
    margin-top: 2px;
  }

  .rail-steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
  }

  .rail-step {
    appearance: none;
    width: 100%;
    border: 1px solid transparent;
    background: transparent;
    color: #878b96;
    padding: 8px 10px;
    border-radius: 8px;
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 0.82rem;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
  }
  .rail-step:disabled { cursor: default; }
  .rail-step.done { color: #d4d6dc; }
  .rail-step.done:hover { background: rgba(255, 255, 255, 0.06); }
  .rail-step.active {
    background: #202227;
    border-color: rgba(255, 255, 255, 0.1);
    color: #ffffff;
    font-weight: 600;
  }

  .rail-dot {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.06);
    color: #878b96;
    font-size: 0.66rem;
    font-weight: 700;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }
  .rail-dot svg { width: 13px; height: 13px; }
  .rail-step.active .rail-dot { background: #0095d9; color: #ffffff; }
  .rail-step.done .rail-dot { background: rgba(34, 197, 94, 0.18); color: #4ade80; }

  .rail-summary {
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    padding-top: 12px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .rail-sum-kicker {
    font-size: 0.64rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: #7c808c;
  }
  .rail-pills { display: flex; flex-wrap: wrap; gap: 5px; }
  .rail-pills span {
    font-size: 0.66rem;
    padding: 2px 7px;
    border-radius: 5px;
    background: rgba(255, 255, 255, 0.07);
    color: #e4e6ec;
  }

  .wiz-main { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .wiz-top {
    padding: 12px 22px;
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    flex-shrink: 0;
  }

  .wiz-mobile-brand { display: none; align-items: center; gap: 8px; font-size: 0.88rem; }
  .wiz-mini-logo { width: 22px; height: 22px; display: block; }
  .wiz-progress { display: inline-flex; gap: 5px; }
  .pbar { width: 24px; height: 3px; border-radius: 999px; background: var(--border); transition: background 0.24s ease; }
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

  .wiz-stage { flex: 1; overflow-y: auto; padding: 22px 26px; }
  .wiz-pane { display: flex; flex-direction: column; gap: 13px; }
  .wiz-pane.fwd { animation: pane-fwd 0.24s cubic-bezier(0.22, 1, 0.36, 1); }
  .wiz-pane.back { animation: pane-back 0.24s cubic-bezier(0.22, 1, 0.36, 1); }

  @keyframes pane-fwd { from { opacity: 0; transform: translateX(14px); } to { opacity: 1; transform: translateX(0); } }
  @keyframes pane-back { from { opacity: 0; transform: translateX(-14px); } to { opacity: 1; transform: translateX(0); } }

  .wiz-kicker { font-size: 0.67rem; font-weight: 700; text-transform: uppercase; letter-spacing: 0.08em; color: var(--muted); }
  .wiz-pane h2 { margin: -4px 0 0; font-size: 1.28rem; letter-spacing: -0.025em; }
  .wiz-pane > p { margin: -6px 0 2px; font-size: 0.84rem; line-height: 1.45; }

  .choice-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .choice-tile,
  .mode-tile {
    appearance: none;
    text-align: left;
    border: 1.5px solid var(--border);
    border-radius: 10px;
    background: var(--surface-alt);
    padding: 13px 15px;
    cursor: pointer;
    color: var(--text);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .choice-tile:hover, .mode-tile:hover { border-color: var(--border-strong); }
  .choice-tile.selected, .mode-tile.selected {
    background: #ffffff;
    border-color: var(--ink);
    box-shadow: 0 0 0 1px var(--ink), var(--shadow-sm);
  }

  .tile-code { font-size: 0.68rem; font-weight: 800; color: var(--muted); }
  .mode-tile-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .mode-tile p { margin: 3px 0 0; line-height: 1.38; }

  .exp-list {
    margin: 7px 0 0;
    padding: 7px 0 0 15px;
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.73rem;
    line-height: 1.35;
    color: var(--muted);
  }

  .radio-ring {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid var(--border-strong);
    flex-shrink: 0;
  }
  .choice-tile.selected .radio-ring,
  .mode-tile.selected .radio-ring {
    border-color: var(--ink);
    background: radial-gradient(circle, var(--ink) 45%, transparent 50%);
  }

  .live-preview-box {
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-alt);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .lp-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 7px 12px;
    border-bottom: 1px solid var(--border);
    background: #ffffff;
  }
  .lp-title { font-size: 0.64rem; font-weight: 700; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); }
  .lp-cap { font-size: 0.72rem; color: var(--text); font-weight: 500; }

  .lp-frame { display: grid; grid-template-columns: 34px 168px minmax(0, 1fr); height: 112px; background: #eef0f4; }
  .lp-side { background: #131417; padding: 10px 8px; display: flex; flex-direction: column; gap: 7px; }
  .lp-side i { display: block; height: 5px; border-radius: 3px; background: rgba(255, 255, 255, 0.18); }
  .lp-side i.on { background: #0095d9; }
  .lp-ctrl { background: #ffffff; border-right: 1px solid var(--border); padding: 9px 10px; display: flex; flex-direction: column; gap: 6px; }
  .lp-tabs { display: flex; gap: 4px; }
  .lp-tabs span { height: 7px; flex: 1; border-radius: 3px; background: #e2e4ea; }
  .lp-tabs span.active { background: #14161b; }
  .lp-row { height: 10px; border-radius: 4px; background: #eceef2; }
  .lp-row.short { width: 68%; }
  .lp-sliders { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  .lp-sliders i { display: block; height: 5px; border-radius: 99px; background: #cbd2df; }
  .lp-cta { margin-top: auto; height: 14px; border-radius: 5px; background: #14161b; width: 60%; }

  .lp-stage { padding: 8px 12px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; background: #dfe1e7; }
  .lp-plates { display: inline-flex; align-items: center; gap: 4px; }
  .lp-plates i { font-style: normal; width: 14px; height: 14px; border-radius: 3px; font-size: 0.56rem; font-weight: 800; color: #ffffff; display: grid; place-items: center; }
  .lp-plates .c { background: #0095d9; }
  .lp-plates .m { background: #d11572; }
  .lp-plates .y { background: #d49b00; }
  .lp-plates .k { background: #181a1f; }
  .lp-tac { font-size: 0.56rem; font-weight: 700; padding: 1px 5px; border-radius: 3px; background: #fef2f2; color: #b91c1c; border: 1px solid #fecaca; }

  .lp-sheet { width: 58px; height: 74px; background: #ffffff; border: 1px solid #c4c9d4; box-shadow: 0 3px 10px rgba(15, 23, 42, 0.12); padding: 7px; display: flex; align-items: center; justify-content: center; }
  .lp-sheet.expert { width: 52px; height: 62px; outline: 1px dashed #0095d9; outline-offset: -4px; }
  .lp-art { width: 100%; height: 100%; border-radius: 2px; background: linear-gradient(135deg, rgba(0, 149, 217, 0.28), rgba(209, 21, 114, 0.24), rgba(229, 180, 0, 0.26)); }

  .topo-strip { display: flex; align-items: center; gap: 8px; padding: 12px 14px; border: 1px solid var(--border); border-radius: 10px; background: var(--surface-alt); }
  .topo-node { padding: 6px 11px; border-radius: 7px; border: 1px solid var(--border-strong); background: #ffffff; font-size: 0.74rem; color: var(--text); white-space: nowrap; }
  .topo-node.accent { border-color: var(--ink); background: #131417; color: #ffffff; }
  .topo-wire { position: relative; flex: 1; height: 2px; background: #cbd2df; border-radius: 99px; overflow: hidden; }
  .topo-wire .pulse { position: absolute; top: -1px; left: 0; width: 28%; height: 4px; border-radius: 99px; background: #0095d9; animation: kp-wire-run 1.8s linear infinite; }
  .topo-wire .pulse.p2 { animation-delay: 0.9s; background: #d11572; }
  @keyframes kp-wire-run { 0% { transform: translateX(-100%); } 100% { transform: translateX(420%); } }

  .session-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 9px 12px;
    border-radius: 8px;
    background: #eff6ff;
    border: 1px solid #bfdbfe;
    color: #1e3a8a;
    font-size: 0.77rem;
    font-weight: 500;
  }

  .wiz-form { display: flex; flex-direction: column; gap: 11px; }
  .w-grid-2 { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .span-2 { grid-column: 1 / -1; }

  .wiz-disc-list { display: flex; flex-wrap: wrap; gap: 6px; }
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
  .wiz-disc-chip.active { border-color: var(--ink); background: #ffffff; box-shadow: 0 0 0 1px var(--ink); }

  .w-field { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .w-field span { font-size: 0.74rem; color: var(--muted); font-weight: 500; }
  .w-field input, .w-field select {
    width: 100%;
    border: 1px solid var(--border-strong);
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
    border: 1px solid var(--border-strong);
    background: var(--surface-alt);
    color: var(--text);
    border-radius: 8px;
    padding: 7px 9px;
    font-size: 0.73rem;
    font-weight: 600;
    cursor: pointer;
  }
  .seg-btn.active { background: var(--ink); border-color: var(--ink); color: #ffffff; }

  .ipp-opt-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 11px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--surface-alt);
    font-size: 0.78rem;
    font-weight: 500;
    cursor: pointer;
  }
  .ipp-opt-row input { accent-color: var(--ink); }

  .wiz-avatar-preview {
    width: 38px;
    height: 38px;
    border-radius: 50%;
    background: #131417;
    color: #fff;
    display: grid;
    place-items: center;
    font-size: 0.74rem;
    font-weight: 700;
    overflow: hidden;
  }
  .wiz-avatar-preview img { width: 100%; height: 100%; object-fit: cover; display: block; }

  .ready-center { padding: 16px 8px 8px; display: flex; flex-direction: column; align-items: center; text-align: center; gap: 10px; }
  .ready-seal { width: 64px; height: 64px; margin-bottom: 2px; }
  .ready-seal svg { width: 100%; height: 100%; display: block; }
  .seal-ring {
    stroke: #16a34a;
    stroke-width: 2.5;
    fill: #f0fdf4;
    stroke-dasharray: 164;
    stroke-dashoffset: 164;
    animation: kp-draw-ring 0.55s cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }
  .seal-check {
    stroke: #15803d;
    stroke-width: 3.2;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 42;
    stroke-dashoffset: 42;
    animation: kp-draw-check 0.38s 0.28s cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }
  @keyframes kp-draw-ring { to { stroke-dashoffset: 0; } }
  @keyframes kp-draw-check { to { stroke-dashoffset: 0; } }

  .ready-pill { font-size: 0.73rem; padding: 4px 11px; border-radius: 999px; border: 1px solid var(--border); background: var(--surface-alt); color: var(--text); }
  .ready-sub { max-width: 440px; }
  .ready-actions { margin-top: 8px; display: flex; align-items: center; justify-content: center; gap: 10px; flex-wrap: wrap; }

  .ok-txt { color: #166534; }
  .err-txt { color: #991b1b; }
  .wiz-err { padding: 9px 12px; border-radius: 8px; background: #fef2f2; border: 1px solid #fecaca; color: #991b1b; font-size: 0.78rem; }
  .wiz-ok { padding: 9px 12px; border-radius: 8px; background: #f0fdf4; border: 1px solid #bbf7d0; color: #166534; font-size: 0.78rem; }

  .wiz-foot {
    padding: 13px 22px;
    background: var(--surface-alt);
    border-top: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-shrink: 0;
  }

  @media (max-width: 780px) {
    .crop-mark { display: none; }
    .wiz-grid { grid-template-columns: 1fr; }
    .wiz-rail { display: none; }
    .wiz-mobile-brand { display: inline-flex; }
    .wiz-stage { padding: 18px 16px; }
    .choice-grid, .w-grid-2, .auth-seg { grid-template-columns: 1fr; }
    .lp-frame { grid-template-columns: 24px 124px minmax(0, 1fr); }
    .topo-strip { flex-wrap: wrap; justify-content: center; }
    .topo-wire { min-width: 28px; }
  }
</style>