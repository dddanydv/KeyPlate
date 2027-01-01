<script lang="ts">
  import { onMount } from "svelte";
  import { reportError } from "../lib/errorCenter.svelte";
  import { getLocale, t } from "../lib/i18n.svelte";
  import {
    getExperienceLevel,
    isBasic,
    setExperienceLevel,
  } from "../lib/experienceProfile.svelte";
  import {
    getNotificationPrefs,
    notifyLocal,
    requestNotificationPermission,
    updateNotificationPrefs,
  } from "../lib/notifications.svelte";
  import { getPaperStandard, setPaperStandard } from "../lib/paperStandards.svelte";
  import {
    getAutoPreflight,
    getDefaultTacWarnPct,
    setAutoPreflight,
    setDefaultTacWarnPct,
  } from "../lib/prepressPrefs.svelte";
  import type { IccProfileInfo } from "../lib/printTypes";
  import type { KeyplateConfig, PrinterProfile, SettingsCategory } from "../lib/types";
  import {
    getSpoolerConfig,
    saveSpoolerConfig,
    spoolerHealth,
    type SpoolHealthDto,
  } from "../lib/spoolerApi";
  import {
    checkAppUpdate,
    clearJobHistory,
    deletePrinterProfile,
    discoverPrintersInSubnet,
    getAppDiagnostics,
    getJobHistory,
    getVirtualIppHostInfo,
    installVirtualIppPrinter,
    inspectPpdMeta,
    listIccProfiles,
    listPrinterCatalog,
    pickPpdFile,
    savePrinterProfile,
    setDefaultPrinter,
    testPrinterConnection,
    type AppDiagnosticsDto,
    type ConnectionTestDto,
    type DiscoveredPrinterDto,
    type JobRecordDto,
    type PpdMetaDto,
    type PrinterModelSpecDto,
    type UpdateCheckDto,
    type VirtualIppHostInfoDto,
    type VirtualIppInstallResultDto,
  } from "../lib/settingsApi";

  import { APP_VERSION } from "../lib/appVersion";
  import { openUpdateModal, probeSpoolerUpdateSafe } from "../lib/updater.svelte";
  const ADV_PREF_KEY = "keyplate.settings.advanced";

  let {
    config,
    selectedPrinterId,
    activeCat = $bindable<SettingsCategory>("printers"),
    onSelectPrinter,
    onConfigUpdated,
    onOpenWizard,
    onOpenTour,
  }: {
    config: KeyplateConfig | null;
    selectedPrinterId: string;
    activeCat?: SettingsCategory;
    onSelectPrinter: (id: string) => void;
    onConfigUpdated: (next: KeyplateConfig, focusPrinterId?: string) => void;
    onOpenWizard?: () => void;
    onOpenTour?: () => void;
  } = $props();
  let advancedMode = $state(false);
  const basicMode = $derived(isBasic());
  const effectiveAdvanced = $derived(!basicMode && advancedMode);

  $effect(() => {
    if (basicMode && activeCat === "color") {
      activeCat = "printers";
    }
  });

  const printers = $derived<PrinterProfile[]>(config?.printers ?? []);
  const defaultPrinterId = $derived(config?.default_printer ?? "");

  // Editor stampante
  let editingId = $state<string | null>(null);
  let formName = $state("");
  let formIp = $state("");
  let formProtocol = $state<"raw9100" | "ipp">("raw9100");
  let formPort = $state<number>(9100);
  let formIppPort = $state<number>(631);
  let formIppPath = $state("/ipp/print");
  let formCommunity = $state("public");
  let formPpd = $state("");
  let formIcc = $state("");
  let formModelProfile = $state("");
  let formSetDefault = $state(false);
  let printerCatalog = $state<PrinterModelSpecDto[]>([]);

  let saving = $state(false);
  let testing = $state(false);
  let testResult = $state<ConnectionTestDto | null>(null);
  let ppdMeta = $state<PpdMetaDto | null>(null);
  let formError = $state<string | null>(null);
  let formSuccess = $state<string | null>(null);

  // Discovery LAN
  let subnetInput = $state("");
  let discoveryCommunity = $state("public");
  let discovering = $state(false);
  let discovered = $state<DiscoveredPrinterDto[]>([]);
  let discoveryError = $state<string | null>(null);
  let discoveryRan = $state(false);

  // Spooler LAN
  let spoolEnabled = $state(false);
  let spoolUrl = $state("http://127.0.0.1:8740");
  let spoolToken = $state("");
  let spoolOrigin = $state("");
  let spoolBusy = $state(false);
  let spoolTestOk = $state<SpoolHealthDto | null>(null);
  let spoolMsg = $state<string | null>(null);
  let spoolErr = $state<string | null>(null);
  let ippUrlCopied = $state(false);
  let ippQueueName = $state("Keyplate Studio Hold");
  let ippHostInfo = $state<VirtualIppHostInfoDto>({
    os: "windows",
    os_label: "Windows",
    arch: "desktop",
    can_auto_install: false,
  });
  let ippGuideOs = $state<"windows" | "macos" | "linux" | "android">("windows");
  let ippInstalling = $state(false);
  let ippInstallRes = $state<VirtualIppInstallResultDto | null>(null);
  let ippCmdCopied = $state(false);

  const virtualIppUrl = $derived(
    `${(spoolUrl.trim() || "http://127.0.0.1:8740").replace(/\/+$/, "")}/ipp/print`
  );
  const virtualIppProtoUrl = $derived(
    virtualIppUrl.replace(/^https:\/\//i, "ipps://").replace(/^http:\/\//i, "ipp://")
  );
  const openApiUrl = $derived(
    `${(spoolUrl.trim() || "http://127.0.0.1:8740").replace(/\/+$/, "")}/api/openapi.json`
  );

  const ippQueueSlug = $derived.by(() => {
    const clean = (ippQueueName.trim() || "Keyplate Studio Hold")
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "_")
      .replace(/^_+|_+$/g, "");
    return clean || "keyplate_studio_hold";
  });

  const ippManualCmd = $derived.by(() => {
    const safeName = (ippQueueName.trim() || "Keyplate Studio Hold").replace(/"/g, "");
    if (ippGuideOs === "windows") {
      return `Add-Printer -Name "${safeName}" -PortName "${virtualIppUrl}" -DriverName "Microsoft IPP Class Driver"`;
    }
    if (ippGuideOs === "macos" || ippGuideOs === "linux") {
      return `lpadmin -p ${ippQueueSlug} -E -v "${virtualIppProtoUrl}" -m everywhere -D "${safeName}" -L "Keyplate LAN Spooler"`;
    }
    return virtualIppProtoUrl;
  });

  async function copyVirtualIppUrl() {
    try {
      await navigator.clipboard.writeText(virtualIppUrl);
      ippUrlCopied = true;
      setTimeout(() => (ippUrlCopied = false), 1800);
    } catch {
      // ignore
    }
  }

  async function copyIppManualCmd() {
    try {
      await navigator.clipboard.writeText(ippManualCmd);
      ippCmdCopied = true;
      setTimeout(() => (ippCmdCopied = false), 1800);
    } catch {
      // ignore
    }
  }

  async function handleInstallVirtualIpp() {
    ippInstalling = true;
    ippInstallRes = null;
    try {
      ippInstallRes = await installVirtualIppPrinter(
        ippQueueName.trim() || "Keyplate Studio Hold",
        virtualIppUrl
      );
    } catch (e) {
      ippInstallRes = {
        ok: false,
        os: ippHostInfo.os,
        queue_name: ippQueueName,
        ipp_url: virtualIppUrl,
        message: reportError("VirtualIPP", e, false).summary,
        manual_command: ippManualCmd,
      };
    } finally {
      ippInstalling = false;
    }
  }

  // Colore, Sistema, Aggiornamenti e Storico
  let iccProfiles = $state<IccProfileInfo[]>([]);
  let diagnostics = $state<AppDiagnosticsDto | null>(null);
  let historyRecords = $state<JobRecordDto[]>([]);
  let clearingHistory = $state(false);
  let checkingUpdate = $state(false);
  let updateResult = $state<UpdateCheckDto | null>(null);
  let updateErr = $state<string | null>(null);
  let notifTestStatus = $state<{ ok: boolean; msg: string } | null>(null);
  const notifPrefs = $derived(getNotificationPrefs());

  async function handleTestNotification() {
    notifTestStatus = null;
    const perm = await requestNotificationPermission();
    if (perm === "denied") {
      notifTestStatus = { ok: false, msg: t("settings_ui.notif_test_denied") };
      return;
    }
    const ok = await notifyLocal(
      "test",
      t("notifications.test_title"),
      t("notifications.test_body")
    );
    notifTestStatus = ok
      ? { ok: true, msg: t("settings_ui.notif_test_sent") }
      : { ok: false, msg: t("settings_ui.notif_test_denied") };
  }

  const cmykProfiles = $derived(
    iccProfiles.filter((p) => p.color_space === "Cmyk" && !!p.path)
  );

  const editingPrinter = $derived(
    editingId ? (printers.find((p) => p.id === editingId) ?? null) : null
  );

  const selectedCatalogSpec = $derived(
    printerCatalog.find((c) => c.id === formModelProfile) ?? null
  );

  const categories = $derived.by((): { id: SettingsCategory; label: string; sub: string }[] => {
    const all: { id: SettingsCategory; label: string; sub: string }[] = [
      { id: "printers", label: t("settings_ui.cat_printers"), sub: t("settings_ui.cat_printers_sub") },
      { id: "network", label: t("settings_ui.cat_network"), sub: t("settings_ui.cat_network_sub") },
      { id: "color", label: t("settings_ui.cat_color"), sub: t("settings_ui.cat_color_sub") },
      { id: "system", label: t("settings_ui.cat_system"), sub: t("settings_ui.cat_system_sub") },
      { id: "about", label: t("settings_ui.cat_about"), sub: t("settings_ui.cat_about_sub") },
    ];
    return basicMode ? all.filter((c) => c.id !== "color") : all;
  });

  const activeCategoryMeta = $derived(
    categories.find((c) => c.id === activeCat) ?? categories[0]
  );

  function setAdvanced(next: boolean) {
    advancedMode = next;
    try {
      localStorage.setItem(ADV_PREF_KEY, next ? "1" : "0");
    } catch {
      // ignore
    }
  }

  function matchCatalogId(raw: string | null | undefined): string {
    const hay = (raw ?? "").toLowerCase().trim();
    if (!hay) return "";
    for (const spec of printerCatalog) {
      if (spec.status === "generic") continue;
      if (
        spec.match_patterns.some((pat) => pat && hay.includes(pat.toLowerCase())) ||
        spec.models.some((m) => hay.includes(m.toLowerCase()))
      ) {
        return spec.id;
      }
    }
    return "";
  }

  function tierLabel(tier: PrinterModelSpecDto["status"]): string {
    if (tier === "verified") return t("settings.printers.catalog_tier_verified");
    if (tier === "community") return t("settings.printers.catalog_tier_community");
    return t("settings.printers.catalog_tier_generic");
  }

  function loadIntoEditor(p: PrinterProfile) {
    editingId = p.id;
    formName = p.name;
    formIp = p.ip;
    formProtocol = p.protocol === "ipp" ? "ipp" : "raw9100";
    formPort = p.raw_port || 9100;
    formIppPort = p.ipp_port || 631;
    formIppPath = p.ipp_path || "/ipp/print";
    formCommunity = p.snmp_community || "public";
    formPpd = p.ppd_path;
    formIcc = p.default_cmyk_icc ?? "";
    formModelProfile = p.model_profile ?? matchCatalogId(p.name);
    formSetDefault = p.id === defaultPrinterId;
    testResult = null;
    formError = null;
    formSuccess = null;
    refreshPpdMeta(p.ppd_path);
  }

  function startNewPrinter(prefill?: { name?: string; ip?: string; port?: number }) {
    const fallbackPpd = printers[0]?.ppd_path ?? "tests/fixtures/bizhub-c224e.ppd";
    editingId = null;
    formName = prefill?.name ?? "";
    formIp = prefill?.ip ?? "";
    formProtocol = "raw9100";
    formPort = prefill?.port ?? 9100;
    formIppPort = 631;
    formIppPath = "/ipp/print";
    formCommunity = discoveryCommunity || "public";
    formPpd = fallbackPpd;
    formIcc = printers[0]?.default_cmyk_icc ?? "";
    formModelProfile = matchCatalogId(prefill?.name);
    formSetDefault = printers.length === 0;
    testResult = null;
    formError = null;
    formSuccess = null;
    refreshPpdMeta(fallbackPpd);
  }

  async function refreshPpdMeta(path: string) {
    const clean = path.trim();
    if (!clean) {
      ppdMeta = null;
      return;
    }
    try {
      ppdMeta = await inspectPpdMeta(clean);
    } catch {
      ppdMeta = null;
    }
  }

  async function handlePickPpd() {
    const chosen = await pickPpdFile();
    if (!chosen) return;
    formPpd = chosen;
    await refreshPpdMeta(chosen);
    if (!formName.trim() && ppdMeta?.model_name) {
      formName = ppdMeta.model_name;
    }
  }

  async function handleTestConnection() {
    testing = true;
    testResult = null;
    formError = null;
    try {
      const res = await testPrinterConnection(
        formIp,
        Number(formPort) || 9100,
        formCommunity,
        formProtocol,
        Number(formIppPort) || 631,
        formIppPath
      );
      testResult = res;
      if (!formName.trim() && res.model) formName = res.model;
      if (!formModelProfile && res.model) formModelProfile = matchCatalogId(res.model);
    } catch (e) {
      formError = reportError("Printer", e).summary;
    } finally {
      testing = false;
    }
  }

  async function handleSavePrinter(e: SubmitEvent) {
    e.preventDefault();
    saving = true;
    formError = null;
    formSuccess = null;
    try {
      const next = await savePrinterProfile(
        {
          id: editingId,
          name: formName,
          ip: formIp,
          protocol: formProtocol,
          raw_port: Number(formPort) || 9100,
          ipp_port: Number(formIppPort) || 631,
          ipp_path: formIppPath.trim() || "/ipp/print",
          snmp_community: formCommunity,
          ppd_path: formProtocol === "ipp" ? formPpd.trim() : formPpd,
          default_cmyk_icc: formIcc.trim() ? formIcc.trim() : null,
          model_profile: formModelProfile.trim() ? formModelProfile.trim() : null,
        },
        formSetDefault
      );
      const saved =
        (editingId ? next.printers.find((p) => p.id === editingId) : null) ??
        next.printers[next.printers.length - 1];
      if (saved) editingId = saved.id;
      onConfigUpdated(next, saved?.id);
      diagnostics = await getAppDiagnostics();
      formSuccess = t("settings.printers.saved_ok");
    } catch (err) {
      formError = reportError("Printer", err).summary;
    } finally {
      saving = false;
    }
  }

  async function handleMakeDefault(id: string) {
    formError = null;
    formSuccess = null;
    try {
      const next = await setDefaultPrinter(id);
      if (editingId === id) formSetDefault = true;
      onConfigUpdated(next, id);
      formSuccess = t("settings.printers.default_updated");
    } catch (e) {
      formError = reportError("Printer", e).summary;
    }
  }

  async function handleDeletePrinter(p: PrinterProfile) {
    formError = null;
    formSuccess = null;
    try {
      const next = await deletePrinterProfile(p.id);
      onConfigUpdated(next);
      const first = next.printers[0];
      if (first && editingId === p.id) loadIntoEditor(first);
      diagnostics = await getAppDiagnostics();
      formSuccess = t("settings.printers.deleted_ok", { name: p.name });
    } catch (e) {
      formError = reportError("Printer", e).summary;
    }
  }

  async function handleRunDiscovery() {
    discovering = true;
    discoveryError = null;
    discoveryRan = false;
    try {
      discovered = await discoverPrintersInSubnet(
        subnetInput.trim() || null,
        discoveryCommunity.trim() || "public"
      );
      discoveryRan = true;
    } catch (e) {
      discoveryError = reportError("Discovery", e).summary;
    } finally {
      discovering = false;
    }
  }

  async function handleTestSpooler() {
    spoolBusy = true;
    spoolErr = null;
    spoolMsg = null;
    spoolTestOk = null;
    try {
      const h = await spoolerHealth(spoolUrl, spoolToken);
      spoolTestOk = h;
      spoolMsg = t("settings.spooler.connected_msg", {
        version: h.version,
        hold: h.hold_count,
        processed: h.processed_count,
      });
    } catch (e) {
      spoolErr = reportError("Spooler", e).summary;
    } finally {
      spoolBusy = false;
    }
  }

  async function handleSaveSpooler(e: SubmitEvent) {
    e.preventDefault();
    spoolBusy = true;
    spoolErr = null;
    spoolMsg = null;
    try {
      const saved = await saveSpoolerConfig({
        enabled: spoolEnabled,
        url: spoolUrl,
        token: spoolToken,
        origin_name: spoolOrigin,
      });
      spoolEnabled = saved.enabled;
      spoolUrl = saved.url;
      spoolToken = saved.token;
      spoolOrigin = saved.origin_name;
      spoolMsg = t("settings.spooler.saved_msg");
    } catch (err) {
      spoolErr = reportError("Spooler", err).summary;
    } finally {
      spoolBusy = false;
    }
  }

  async function handleClearHistory() {
    clearingHistory = true;
    try {
      const res = await clearJobHistory();
      historyRecords = res.records;
    } finally {
      clearingHistory = false;
    }
  }

  async function handleCheckUpdate() {
    checkingUpdate = true;
    updateErr = null;
    updateResult = null;
    try {
      const [appUpd, spUpd] = await Promise.all([
        checkAppUpdate(APP_VERSION),
        probeSpoolerUpdateSafe(),
      ]);
      updateResult = appUpd;
      if (appUpd.status === "update_available" || spUpd?.update_available) {
        openUpdateModal(
          appUpd.status === "update_available" ? appUpd : null,
          spUpd?.update_available ? spUpd : null
        );
      }
    } catch (e) {
      updateErr = reportError("Updates", e).summary;
    } finally {
      checkingUpdate = false;
    }
  }

  function formatTimestamp(unix: number): string {
    if (!unix) return "—";
    const loc = getLocale();
    return new Date(unix * 1000).toLocaleString(loc === "it" ? "it-IT" : loc, {
      day: "2-digit",
      month: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function formatKb(bytes: number): string {
    if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  function kindLabel(k: JobRecordDto["kind"]): string {
    if (k === "PrintImage") return t("settings.system.kind_image");
    if (k === "PrintPdf") return t("settings.system.kind_pdf");
    return t("settings.system.kind_scan");
  }

  function statusLabel(s: JobRecordDto["status"]): string {
    if (s === "Completed") return t("settings.system.status_completed");
    if (s === "DryRun") return t("settings.system.status_dryrun");
    return t("settings.system.status_failed");
  }

  function cleanFileName(path: string): string {
    const parts = path.split(/[\\/]/);
    const raw = parts[parts.length - 1] || path;
    return raw.replace(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}_/i, "");
  }

  onMount(async () => {
    try {
      advancedMode = localStorage.getItem(ADV_PREF_KEY) === "1";
    } catch {
      advancedMode = false;
    }

    const initial =
      printers.find((p) => p.id === selectedPrinterId) ?? printers[0] ?? null;
    if (initial) loadIntoEditor(initial);
    else startNewPrinter();

    const [iccs, diag, hist, sp, cat, hostInfo] = await Promise.all([
      listIccProfiles().catch(() => []),
      getAppDiagnostics().catch(() => null),
      getJobHistory().catch(() => ({ records: [] })),
      getSpoolerConfig().catch(() => null),
      listPrinterCatalog().catch(() => []),
      getVirtualIppHostInfo().catch(() => null),
    ]);
    if (hostInfo) {
      ippHostInfo = hostInfo;
      if (
        hostInfo.os === "windows" ||
        hostInfo.os === "macos" ||
        hostInfo.os === "linux" ||
        hostInfo.os === "android"
      ) {
        ippGuideOs = hostInfo.os;
      }
    }
    iccProfiles = iccs;
    diagnostics = diag;
    historyRecords = [...hist.records].reverse();
    printerCatalog = cat;
    if (!formModelProfile && formName) {
      formModelProfile = matchCatalogId(formName);
    }
    if (sp) {
      spoolEnabled = sp.enabled;
      spoolUrl = sp.url || "http://127.0.0.1:8740";
      spoolToken = sp.token;
      spoolOrigin = sp.origin_name;
    }
  });
</script>

<section class="page prefs-root">
  <div class="prefs-single">
    <!-- Selettore sezione rapido su mobile (affianca il sottomenu nel drawer laterale) -->
    <div class="mobile-cat-bar">
      <select
        class="mobile-cat-select"
        aria-label={t("settings.tabs.aria_label")}
        bind:value={activeCat}
      >
        {#each categories as cat (cat.id)}
          <option value={cat.id}>{cat.label}</option>
        {/each}
      </select>
    </div>

    <!-- Area contenuti principale -->
    <div class="prefs-main">
      <header class="prefs-head">
        <div class="prefs-head-text">
          <h1>{activeCategoryMeta.label}</h1>
          <p class="muted">{activeCategoryMeta.sub}</p>
        </div>

        {#if !basicMode}
          <div class="level-switch" role="group" aria-label="Settings detail level">
            <button
              type="button"
              class={["lvl-btn", { active: !advancedMode }]}
              onclick={() => setAdvanced(false)}
            >
              {t("settings_ui.mode_simple")}
            </button>
            <button
              type="button"
              class={["lvl-btn", { active: advancedMode }]}
              onclick={() => setAdvanced(true)}
            >
              {t("settings_ui.mode_advanced")}
            </button>
          </div>
        {/if}
      </header>

      <div class="prefs-body">
        <!-- ============================================================== -->
        <!-- 1. STAMPANTI & PROTOCOLLI                                      -->
        <!-- ============================================================== -->
        {#if activeCat === "printers"}
          <div class="group-card">
            <div class="group-head">
              <span class="sec-kicker">{t("settings.printers.devices")}</span>
              <button type="button" class="btn secondary sm" onclick={() => startNewPrinter()}>
                {t("settings.printers.add_short")}
              </button>
            </div>

            <div class="printer-chips">
              {#each printers as p (p.id)}
                <button
                  type="button"
                  class={["printer-chip", { selected: editingId === p.id }]}
                  onclick={() => {
                    loadIntoEditor(p);
                    onSelectPrinter(p.id);
                  }}
                >
                  <div class="chip-top">
                    <strong>{p.name}</strong>
                    {#if p.id === defaultPrinterId}
                      <span class="mini-tag">{t("settings.printers.default_badge")}</span>
                    {/if}
                  </div>
                  <span class="mono muted small">{p.protocol === "ipp" ? `IPP · ${p.ip}:${p.ipp_port ?? 631}` : `RAW · ${p.ip}:${p.raw_port}`}</span>
                </button>
              {/each}
            </div>

            <details class="lan-fold">
              <summary>{t("settings_ui.lan_scan_toggle")}</summary>
              <div class="lan-fold-body">
                <div class="grid-3-scan">
                  <label class="f-field">
                    <span>{t("settings.printers.subnet")}</span>
                    <input
                      type="text"
                      class="mono"
                      placeholder={t("settings.printers.subnet_placeholder")}
                      bind:value={subnetInput}
                    />
                  </label>
                  {#if effectiveAdvanced}
                    <label class="f-field">
                      <span>{t("settings.printers.snmp")}</span>
                      <input type="text" class="mono" bind:value={discoveryCommunity} />
                    </label>
                  {/if}
                  <div class="scan-btn-col">
                    <button
                      type="button"
                      class="btn secondary sm"
                      disabled={discovering}
                      onclick={handleRunDiscovery}
                    >
                      {discovering ? t("settings.printers.discovering") : t("settings.printers.discover")}
                    </button>
                  </div>
                </div>

                {#if discoveryError}
                  <div class="inline-msg err">{discoveryError}</div>
                {/if}
                {#if discovered.length > 0}
                  <div class="disc-list">
                    {#each discovered as d (d.ip)}
                      <div class="disc-item">
                        <div>
                          <strong>{d.model ?? d.sys_name ?? t("settings.printers.raw_printer_fallback")}</strong>
                          <div class="mono muted small">{d.ip}:{d.port}</div>
                        </div>
                        <button
                          type="button"
                          class="btn secondary sm"
                          onclick={() =>
                            startNewPrinter({
                              name:
                                d.model ??
                                d.sys_name ??
                                t("settings.printers.printer_ip_fallback", { ip: d.ip }),
                              ip: d.ip,
                              port: d.port,
                            })}
                        >
                          {t("settings.printers.use_discovered")}
                        </button>
                      </div>
                    {/each}
                  </div>
                {:else if discoveryRan}
                  <div class="inline-msg muted">{t("settings.printers.none_found")}</div>
                {/if}
              </div>
            </details>
          </div>

          <form class="group-card" onsubmit={handleSavePrinter}>
            <div class="group-head">
              <div>
                <strong>
                  {editingId
                    ? formName || t("settings.printers.profile_title")
                    : t("settings.printers.new_printer_title")}
                </strong>
                {#if editingId && effectiveAdvanced}
                  <span class="mono muted small"> · ID {editingId}</span>
                {/if}
              </div>
              {#if editingPrinter && editingPrinter.id !== defaultPrinterId}
                <button
                  type="button"
                  class="link-btn"
                  onclick={() => handleMakeDefault(editingPrinter.id)}
                >
                  {t("settings.printers.set_as_default_btn")}
                </button>
              {/if}
            </div>

            <div class="grid-2">
              <label class="f-field">
                <span>{t("settings.printers.display_name")}</span>
                <input
                  type="text"
                  placeholder={t("settings.printers.display_name_placeholder")}
                  required
                  bind:value={formName}
                />
              </label>

              <label class="f-field">
                <span>{t("settings.printers.ip_hostname")}</span>
                <input
                  type="text"
                  class="mono"
                  placeholder="192.168.1.252"
                  required
                  bind:value={formIp}
                />
              </label>

              {#if !basicMode && printerCatalog.length > 0}
                <label class="f-field span-2">
                  <span>{t("settings.printers.catalog_profile")}</span>
                  <select bind:value={formModelProfile}>
                    <option value="">{t("settings.printers.catalog_auto")}</option>
                    {#each printerCatalog as spec (spec.id)}
                      <option value={spec.id}>
                        {spec.vendor} — {spec.family} [{tierLabel(spec.status)}]
                      </option>
                    {/each}
                  </select>
                </label>
              {/if}
            </div>

            {#if !basicMode && selectedCatalogSpec}
              <div class="catalog-strip">
                <div class="catalog-strip-top">
                  <strong>{selectedCatalogSpec.vendor} · {selectedCatalogSpec.family}</strong>
                  <span class={["tier-pill", selectedCatalogSpec.status]}>
                    {tierLabel(selectedCatalogSpec.status)}
                  </span>
                </div>
                <div class="mono muted small">
                  {t("settings.printers.catalog_specs", {
                    paper: selectedCatalogSpec.capabilities.max_paper_size,
                    langs: selectedCatalogSpec.protocols.languages.join("/"),
                    gsm:
                      selectedCatalogSpec.capabilities.min_gsm &&
                      selectedCatalogSpec.capabilities.max_gsm
                        ? `${selectedCatalogSpec.capabilities.min_gsm}-${selectedCatalogSpec.capabilities.max_gsm} gsm`
                        : "—",
                  })}
                </div>
                {#if selectedCatalogSpec.ppd.notes && effectiveAdvanced}
                  <div class="small muted">
                    {t("settings.printers.catalog_ppd_note", { note: selectedCatalogSpec.ppd.notes })}
                  </div>
                {/if}
              </div>
            {/if}

            <!-- Protocollo di invio -->
            {#if !basicMode}
            <div class="proto-block">
              <span class="sec-kicker">{t("settings_ui.protocol_label")}</span>
              <div class="grid-2">
                <button
                  type="button"
                  class={["proto-card proto-btn", { active: formProtocol === "raw9100" }]}
                  onclick={() => {
                    formProtocol = "raw9100";
                    testResult = null;
                  }}
                >
                  <div class="proto-top">
                    <strong>{t("settings_ui.protocol_raw_title")}</strong>
                    <span class={formProtocol === "raw9100" ? "status-dot-ok" : "radio-ring"} aria-hidden="true"></span>
                  </div>
                  <p class="muted small">{t("settings_ui.protocol_raw_desc")}</p>
                </button>

                <button
                  type="button"
                  class={["proto-card proto-btn", { active: formProtocol === "ipp" }]}
                  onclick={() => {
                    formProtocol = "ipp";
                    testResult = null;
                  }}
                >
                  <div class="proto-top">
                    <strong>{t("settings_ui.protocol_ipp_title")}</strong>
                    <span class={formProtocol === "ipp" ? "status-dot-ok" : "radio-ring"} aria-hidden="true"></span>
                  </div>
                  <p class="muted small">{t("settings_ui.protocol_ipp_desc")}</p>
                </button>
              </div>
            </div>

            {/if}

            <div class="inline-actions">
              <button
                type="button"
                class="btn secondary sm"
                disabled={testing || !formIp.trim()}
                onclick={handleTestConnection}
              >
                {testing ? t("settings.printers.testing") : t("settings.printers.test_connection")}
              </button>
              {#if testResult}
                <span class={["inline-msg", testResult.tcp_ok ? "ok" : "err"]}>
                  {testResult.message}
                </span>
              {/if}
            </div>

            {#if effectiveAdvanced}
              <div class="adv-divider">
                <span class="sec-kicker">{t("settings_ui.mode_advanced")} · PPD / SNMP / ICC</span>
              </div>

              <div class="grid-2">
                {#if formProtocol === "ipp"}
                  <label class="f-field">
                    <span>{t("settings_ui.ipp_port_label")}</span>
                    <input type="number" min="1" max="65535" class="mono" bind:value={formIppPort} />
                  </label>
                  <label class="f-field">
                    <span>{t("settings_ui.ipp_path_label")}</span>
                    <input type="text" class="mono" placeholder="/ipp/print" bind:value={formIppPath} />
                  </label>
                {:else}
                  <label class="f-field">
                    <span>{t("settings.printers.raw_port")}</span>
                    <input type="number" min="1" max="65535" class="mono" bind:value={formPort} />
                  </label>
                {/if}

                <label class="f-field">
                  <span>{t("settings.printers.snmp_community")}</span>
                  <input type="text" class="mono" placeholder="public" bind:value={formCommunity} />
                </label>

                {#if formProtocol === "ipp"}
                  <p class="hint-line muted small span-2">{t("settings_ui.ipp_driverless_note")}</p>
                {/if}

                <label class="f-field span-2">
                  <span>{t("settings.printers.ppd_file")}</span>
                  <div class="path-row">
                    <input
                      type="text"
                      class="mono"
                      placeholder={t("settings.printers.ppd_placeholder")}
                      required={formProtocol === "raw9100"}
                      bind:value={formPpd}
                      onblur={() => refreshPpdMeta(formPpd)}
                    />
                    <button type="button" class="btn secondary sm" onclick={handlePickPpd}>
                      {t("common.browse")}
                    </button>
                  </div>
                </label>

                {#if ppdMeta}
                  <div class={["inline-msg span-2", ppdMeta.error ? "err" : "ok"]}>
                    {#if ppdMeta.error}
                      {t("settings.printers.ppd_invalid", { error: ppdMeta.error })}
                    {:else}
                      {t("settings.printers.ppd_valid")} <strong>{ppdMeta.model_name ?? "PostScript"}</strong> ·
                      <span class="mono">{t("settings.printers.ppd_options_count", { count: ppdMeta.options_count })}</span>
                    {/if}
                  </div>
                {/if}

                <label class="f-field span-2">
                  <span>{t("settings.printers.default_cmyk_icc", { count: cmykProfiles.length })}</span>
                  <select bind:value={formIcc}>
                    <option value="">{t("settings.printers.icc_none")}</option>
                    {#each cmykProfiles as p}
                      <option value={p.path}>{p.description ?? p.path}</option>
                    {/each}
                  </select>
                </label>
              </div>
            {:else if !basicMode}
              <p class="hint-line muted small">{t("settings_ui.advanced_hint_printers")}</p>
            {/if}

            <label class="check-row">
              <input type="checkbox" bind:checked={formSetDefault} />
              <span>{t("settings.printers.set_default")}</span>
            </label>

            {#if formError}
              <div class="banner err">{formError}</div>
            {/if}
            {#if formSuccess}
              <div class="banner ok">{formSuccess}</div>
            {/if}

            <div class="card-foot">
              {#if editingPrinter}
                <button
                  type="button"
                  class="btn danger-ghost sm"
                  disabled={printers.length <= 1}
                  title={printers.length <= 1
                    ? t("settings.printers.delete_disabled_title")
                    : t("settings.printers.delete_profile")}
                  onclick={() => handleDeletePrinter(editingPrinter)}
                >
                  {t("settings.printers.delete_profile")}
                </button>
              {:else}
                <span></span>
              {/if}

              <button type="submit" class="btn primary sm" disabled={saving}>
                {saving
                  ? t("settings.printers.saving")
                  : editingId
                    ? t("settings.printers.save_changes")
                    : t("settings.printers.add_new")}
              </button>
            </div>
          </form>

        <!-- ============================================================== -->
        <!-- 2. RETE & SPOOLER                                              -->
        <!-- ============================================================== -->
        {:else if activeCat === "network"}
          <form class="group-card" onsubmit={handleSaveSpooler}>
            <div class="mode-cards">
              <button
                type="button"
                class={["mode-opt", { selected: !spoolEnabled }]}
                onclick={() => (spoolEnabled = false)}
              >
                <div class="mode-opt-top">
                  <strong>{t("mode.standalone")}</strong>
                  <span class="radio-ring"></span>
                </div>
                <p class="muted small">{t("settings_ui.mode_standalone_desc")}</p>
              </button>

              <button
                type="button"
                class={["mode-opt", { selected: spoolEnabled }]}
                onclick={() => (spoolEnabled = true)}
              >
                <div class="mode-opt-top">
                  <strong>{t("mode.spooler")}</strong>
                  <span class="radio-ring"></span>
                </div>
                <p class="muted small">{t("settings_ui.mode_spooler_desc")}</p>
              </button>
            </div>

            {#if spoolEnabled}
              <div class="grid-2">
                <label class="f-field">
                  <span>{t("settings.spooler.url_label")}</span>
                  <input
                    type="text"
                    class="mono"
                    placeholder="http://192.168.1.205:8740"
                    bind:value={spoolUrl}
                  />
                </label>

                <label class="f-field">
                  <span>{t("settings.spooler.origin_label")}</span>
                  <input
                    type="text"
                    placeholder={t("settings.spooler.origin_placeholder")}
                    bind:value={spoolOrigin}
                  />
                </label>

                {#if effectiveAdvanced}
                  <label class="f-field span-2">
                    <span>{t("settings.spooler.token_label")}</span>
                    <input
                      type="password"
                      class="mono"
                      placeholder={t("settings.spooler.token_placeholder")}
                      bind:value={spoolToken}
                    />
                  </label>
                {/if}
              </div>
            {/if}

            {#if spoolErr}
              <div class="banner err">{spoolErr}</div>
            {/if}
            {#if spoolMsg}
              <div class="banner ok">{spoolMsg}</div>
            {/if}

            <div class="card-foot">
              {#if spoolEnabled}
                <button
                  type="button"
                  class="btn secondary sm"
                  disabled={spoolBusy || !spoolUrl.trim()}
                  onclick={handleTestSpooler}
                >
                  {spoolBusy ? t("settings.printers.testing") : t("settings.spooler.test_health")}
                </button>
              {:else}
                <span></span>
              {/if}

              <button type="submit" class="btn primary sm" disabled={spoolBusy}>
                {t("settings.spooler.save_btn")}
              </button>
            </div>
          </form>

          {#if spoolEnabled}
            <div class="group-card">
              <div class="ipp-wizard">
                <div class="ipp-wiz-head">
                  <div style="min-width:0;flex:1;">
                    <strong>{t("settings_ui.virtual_ipp_title")}</strong>
                    <p class="muted small">{t("settings_ui.virtual_ipp_desc")}</p>
                  </div>
                  <div class="ipp-badges">
                    <span class="active-badge">{t("settings_ui.ipp_mdns_badge")}</span>
                    <span class="soon-badge mono">
                      {t("settings_ui.ipp_detected_os", { os: ippHostInfo.os_label })}
                    </span>
                  </div>
                </div>

                <div class="ipp-wiz-controls">
                  <label class="f-field" style="flex:1 1 220px;">
                    <span>{t("settings_ui.ipp_queue_name_label")}</span>
                    <input
                      type="text"
                      placeholder={t("settings_ui.ipp_queue_name_ph")}
                      bind:value={ippQueueName}
                    />
                  </label>

                  {#if ippHostInfo.can_auto_install}
                    <button
                      type="button"
                      class="btn primary sm"
                      disabled={ippInstalling}
                      onclick={handleInstallVirtualIpp}
                    >
                      {ippInstalling
                        ? t("settings_ui.ipp_installing_btn")
                        : t("settings_ui.ipp_install_btn", { os: ippHostInfo.os_label })}
                    </button>
                  {/if}
                </div>

                <div class="ipp-url-box">
                  <code class="mono">{virtualIppUrl}</code>
                  <button type="button" class="btn secondary sm" onclick={copyVirtualIppUrl}>
                    {ippUrlCopied ? t("settings_ui.virtual_ipp_copied") : t("common.copy")}
                  </button>
                </div>

                {#if ippInstallRes}
                  <div class={["banner", ippInstallRes.ok ? "ok" : "err"]}>
                    {ippInstallRes.message}
                  </div>
                {/if}

                <details class="lan-fold">
                  <summary>{t("settings_ui.ipp_manual_summary")}</summary>
                  <div class="ipp-os-guide">
                    <div class="tag-pair">
                      {#each [
                        { id: "windows", label: "Windows" },
                        { id: "macos", label: "macOS" },
                        { id: "linux", label: "Linux" },
                        { id: "android", label: "Android" },
                      ] as target (target.id)}
                        <button
                          type="button"
                          class={["mini-pill pill-btn", { active: ippGuideOs === target.id }]}
                          onclick={() => {
                            ippGuideOs = target.id as "windows" | "macos" | "linux" | "android";
                            ippCmdCopied = false;
                          }}
                        >
                          {target.label}
                        </button>
                      {/each}
                    </div>

                    <p class="muted small no-m">
                      {#if ippGuideOs === "windows"}
                        {t("settings_ui.ipp_win_hint")}
                      {:else if ippGuideOs === "android"}
                        {t("settings_ui.ipp_android_hint")}
                      {:else}
                        {t("settings_ui.ipp_unix_hint")}
                      {/if}
                    </p>

                    <div class="ipp-url-box">
                      <code class="mono">{ippManualCmd}</code>
                      <button type="button" class="btn secondary sm" onclick={copyIppManualCmd}>
                        {ippCmdCopied ? t("settings_ui.ipp_cmd_copied") : t("settings_ui.ipp_copy_cmd")}
                      </button>
                    </div>
                  </div>
                </details>
              </div>
              <div class="setting-row">
                <div style="min-width:0;flex:1;">
                  <strong>{t("settings_ui.pwa_https_title")}</strong>
                  <p class="muted small">{t("settings_ui.pwa_https_desc")}</p>
                </div>
                <span class="soon-badge">{t("settings_ui.pwa_https_badge")}</span>
              </div>
            </div>
          {/if}

          {#if effectiveAdvanced}
            <div class="group-card">
              <div class="setting-row">
                <div>
                  <strong>{t("settings_ui.spooler_hotfolder_title")}</strong>
                  <p class="muted small">{t("settings_ui.spooler_hotfolder_desc")}</p>
                </div>
                <span class="active-badge">{t("settings_ui.active_badge")}</span>
              </div>
              <div class="setting-row">
                <div style="min-width:0;flex:1;">
                  <strong>{t("settings_ui.spooler_webhooks_title")}</strong>
                  <p class="muted small">{t("settings_ui.spooler_webhooks_desc")}</p>
                  <div class="ipp-url-box">
                    <code class="mono">{openApiUrl}</code>
                  </div>
                </div>
                <span class="active-badge">{t("settings_ui.active_badge")}</span>
              </div>
              <div class="setting-row">
                <div style="min-width:0;flex:1;">
                  <strong>{t("settings_ui.pwa_https_title")}</strong>
                  <p class="muted small">{t("settings_ui.pwa_https_desc")}</p>
                </div>
                <span class="soon-badge">{t("settings_ui.pwa_https_badge")}</span>
              </div>
            </div>
          {/if}

        <!-- ============================================================== -->
        <!-- 3. COLORE & PRESTAMPA                                          -->
        <!-- ============================================================== -->
        {:else if activeCat === "color"}
          <div class="group-card">
            <div class="group-head">
              <strong>{t("settings_ui.color_icc_title")}</strong>
              <span class="mono muted small">
                {t("settings_ui.color_icc_count", { count: cmykProfiles.length })}
              </span>
            </div>

            {#if cmykProfiles.length === 0}
              <p class="muted small no-m">{t("settings_ui.color_icc_empty")}</p>
            {:else}
              <div class="icc-list">
                {#each cmykProfiles.slice(0, effectiveAdvanced ? 50 : 6) as p (p.path)}
                  <div class="icc-row">
                    <strong>{p.description ?? cleanFileName(p.path)}</strong>
                    {#if effectiveAdvanced}
                      <span class="mono muted small break-all">{p.path}</span>
                    {/if}
                  </div>
                {/each}
              </div>
            {/if}
          </div>

          <div class="group-card">
            <div class="setting-row">
              <div>
                <strong>{t("settings_ui.color_units_title")}</strong>
                <p class="muted small">{t("settings_ui.color_units_desc")}</p>
                <div class="tag-pair">
                  <button
                    type="button"
                    class={["mini-pill pill-btn", { active: getPaperStandard() === "iso" }]}
                    onclick={() => setPaperStandard("iso")}
                  >
                    {t("settings_ui.color_units_iso")}
                  </button>
                  <button
                    type="button"
                    class={["mini-pill pill-btn", { active: getPaperStandard() === "ansi" }]}
                    onclick={() => setPaperStandard("ansi")}
                  >
                    {t("settings_ui.color_units_ansi")}
                  </button>
                </div>
              </div>
            </div>

            <div class="setting-row">
              <div>
                <strong>{t("settings_ui.color_preflight_title")}</strong>
                <p class="muted small">{t("settings_ui.color_preflight_desc")}</p>
              </div>
              <button
                type="button"
                class={["mini-pill pill-btn", { active: getAutoPreflight() }]}
                onclick={() => setAutoPreflight(!getAutoPreflight())}
              >
                {getAutoPreflight() ? t("preflight.enabled_label") : t("preflight.disabled_label")}
              </button>
            </div>

            <div class="setting-row">
              <div>
                <strong>{t("settings_ui.color_tac_warn_title")}</strong>
                <p class="muted small">{t("settings_ui.color_tac_warn_desc")}</p>
              </div>
              <div class="tac-pref-ctrl">
                <input
                  type="range"
                  min="240"
                  max="340"
                  step="5"
                  value={getDefaultTacWarnPct()}
                  oninput={(e) => setDefaultTacWarnPct(Number(e.currentTarget.value))}
                />
                <span class="mono small">{getDefaultTacWarnPct()}%</span>
              </div>
            </div>
          </div>

        <!-- ============================================================== -->
        <!-- 4. SISTEMA & AGGIORNAMENTI                                     -->
        <!-- ============================================================== -->
        {:else if activeCat === "system"}
          <div class="group-card">
            <div class="setting-row">
              <div>
                <strong>{t("settings_ui.sys_profile_title")}</strong>
                <p class="muted small">{t("settings_ui.sys_profile_desc")}</p>
              </div>
              <div class="level-switch" role="group" aria-label={t("settings_ui.sys_profile_title")}>
                <button
                  type="button"
                  class={["lvl-btn", { active: getExperienceLevel() === "basic" }]}
                  onclick={() => setExperienceLevel("basic", true)}
                >
                  {t("experience.basic_short")}
                </button>
                <button
                  type="button"
                  class={["lvl-btn", { active: getExperienceLevel() === "expert" }]}
                  onclick={() => setExperienceLevel("expert", true)}
                >
                  {t("experience.expert_short")}
                </button>
              </div>
            </div>

            {#if basicMode}
              <div class="setting-row">
                <div>
                  <strong>{t("settings_ui.color_units_title")}</strong>
                  <p class="muted small">{t("settings_ui.color_units_desc")}</p>
                  <div class="tag-pair">
                    <button
                      type="button"
                      class={["mini-pill pill-btn", { active: getPaperStandard() === "iso" }]}
                      onclick={() => setPaperStandard("iso")}
                    >
                      {t("settings_ui.color_units_iso")}
                    </button>
                    <button
                      type="button"
                      class={["mini-pill pill-btn", { active: getPaperStandard() === "ansi" }]}
                      onclick={() => setPaperStandard("ansi")}
                    >
                      {t("settings_ui.color_units_ansi")}
                    </button>
                  </div>
                </div>
              </div>
            {/if}

            <div class="setting-row">
              <div>
                <strong>{t("settings_ui.sys_updates_title")}</strong>
                <p class="muted small">{t("settings_ui.sys_updates_desc")}</p>
                {#if updateResult}
                  <div class={["inline-msg mt-6", updateResult.status === "update_available" ? "ok" : "muted"]}>
                    {#if updateResult.status === "update_available"}
                      {t("settings_ui.sys_updates_available", { version: updateResult.latestVersion ?? "" })}
                      {#if updateResult.releaseUrl}
                        · <a href={updateResult.releaseUrl} target="_blank" rel="noopener noreferrer">
                          {t("settings_ui.sys_updates_open_release")}
                        </a>
                      {/if}
                    {:else if updateResult.status === "no_releases"}
                      {t("settings_ui.sys_updates_none", { version: APP_VERSION })}
                    {:else}
                      {t("settings_ui.sys_updates_up_to_date", { version: APP_VERSION })}
                    {/if}
                  </div>
                {/if}
                {#if updateErr}
                  <div class="inline-msg err mt-6">{updateErr}</div>
                {/if}
              </div>
              <button
                type="button"
                class="btn secondary sm"
                disabled={checkingUpdate}
                onclick={handleCheckUpdate}
              >
                {checkingUpdate ? t("settings_ui.sys_updates_checking") : t("settings_ui.sys_updates_btn")}
              </button>
            </div>

            {#if onOpenWizard}
              <div class="setting-row">
                <div>
                  <strong>{t("settings_ui.sys_wizard_title")}</strong>
                  <p class="muted small">{t("settings_ui.sys_wizard_desc")}</p>
                </div>
                <button type="button" class="btn secondary sm" onclick={onOpenWizard}>
                  {t("settings_ui.sys_wizard_btn")}
                </button>
              </div>
            {/if}

            {#if onOpenTour}
              <div class="setting-row">
                <div>
                  <strong>{t("settings_ui.sys_tour_title")}</strong>
                  <p class="muted small">{t("settings_ui.sys_tour_desc")}</p>
                </div>
                <button type="button" class="btn secondary sm" onclick={onOpenTour}>
                  {t("settings_ui.sys_tour_btn")}
                </button>
              </div>
            {/if}

            <div class="hint-line muted small">{t("settings_ui.sys_lang_note")}</div>
          </div>

          <div class="group-card">
            <div class="setting-row">
              <div>
                <strong>{t("settings_ui.notif_section_title")}</strong>
                <p class="muted small">{t("settings_ui.notif_section_desc")}</p>
              </div>
              <button
                type="button"
                class={["mini-pill pill-btn", { active: notifPrefs.enabled }]}
                onclick={() => updateNotificationPrefs({ enabled: !notifPrefs.enabled })}
              >
                {notifPrefs.enabled ? t("common.enabled") : t("common.disabled")}
              </button>
            </div>

            {#if notifPrefs.enabled}
              <div class="notif-checks">
                <label class="check-row">
                  <input
                    type="checkbox"
                    checked={notifPrefs.onJobCompleted}
                    onchange={(e) =>
                      updateNotificationPrefs({ onJobCompleted: e.currentTarget.checked })}
                  />
                  <span>{t("settings_ui.notif_job_done")}</span>
                </label>

                <label class="check-row">
                  <input
                    type="checkbox"
                    checked={notifPrefs.onJobError}
                    onchange={(e) =>
                      updateNotificationPrefs({ onJobError: e.currentTarget.checked })}
                  />
                  <span>{t("settings_ui.notif_job_err")}</span>
                </label>

                <label class="check-row">
                  <input
                    type="checkbox"
                    checked={notifPrefs.onNewHold}
                    onchange={(e) =>
                      updateNotificationPrefs({ onNewHold: e.currentTarget.checked })}
                  />
                  <span>{t("settings_ui.notif_new_hold")}</span>
                </label>

                <label class="check-row">
                  <input
                    type="checkbox"
                    checked={notifPrefs.onSnmpAlerts}
                    onchange={(e) =>
                      updateNotificationPrefs({ onSnmpAlerts: e.currentTarget.checked })}
                  />
                  <span>{t("settings_ui.notif_snmp")}</span>
                </label>
              </div>

              <div class="inline-actions">
                <button type="button" class="btn secondary sm" onclick={handleTestNotification}>
                  {t("settings_ui.notif_test_btn")}
                </button>
                {#if notifTestStatus}
                  <span class={["inline-msg", notifTestStatus.ok ? "ok" : "err"]}>
                    {notifTestStatus.msg}
                  </span>
                {/if}
              </div>
            {/if}
          </div>

          {#if effectiveAdvanced && diagnostics}
            <div class="group-card">
              <span class="sec-kicker">{t("settings_ui.sys_diag_title")}</span>
              <div class="diag-grid">
                <div class="diag-box">
                  <span class="sec-kicker">{t("settings.system.pdfium_engine")}</span>
                  <strong class={diagnostics.pdfium_available ? "ok-txt" : "warn-txt"}>
                    {diagnostics.pdfium_available
                      ? t("settings.system.pdfium_ok")
                      : t("settings.system.pdfium_missing")}
                  </strong>
                </div>
                <div class="diag-box">
                  <span class="sec-kicker">{t("settings.system.icc_profiles")}</span>
                  <strong class="mono">{diagnostics.icc_profiles_count}</strong>
                </div>
                <div class="diag-box span-2">
                  <span class="sec-kicker">{t("settings.system.config_file")}</span>
                  <span class="mono small break-all">{diagnostics.config_path}</span>
                </div>
                <div class="diag-box span-2">
                  <span class="sec-kicker">{t("settings.system.history_file")}</span>
                  <span class="mono small break-all">{diagnostics.history_path}</span>
                </div>
              </div>
            </div>
          {/if}

          <div class="group-card">
            <div class="group-head">
              <span class="sec-kicker">
                {t("settings.system.local_history", { count: historyRecords.length })}
              </span>
              {#if historyRecords.length > 0}
                <button
                  type="button"
                  class="link-btn"
                  disabled={clearingHistory}
                  onclick={handleClearHistory}
                >
                  {t("settings.system.clear_history")}
                </button>
              {/if}
            </div>

            {#if historyRecords.length === 0}
              <p class="muted small no-m">{t("settings.system.no_history")}</p>
            {:else}
              <div class="sys-table-wrap">
                <table class="sys-table">
                  <thead>
                    <tr>
                      <th>{t("settings.system.col_date")}</th>
                      <th>{t("settings.system.col_type")}</th>
                      <th>{t("settings.system.col_doc")}</th>
                      <th>{t("settings.system.col_details")}</th>
                      <th>{t("settings.system.col_size")}</th>
                      <th>{t("settings.system.col_status")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each historyRecords.slice(0, 40) as rec, idx (`${rec.timestamp_unix}-${idx}`)}
                      <tr>
                        <td class="mono muted nowrap">{formatTimestamp(rec.timestamp_unix)}</td>
                        <td class="nowrap">{kindLabel(rec.kind)}</td>
                        <td class="doc-col" title={rec.target}>{cleanFileName(rec.target)}</td>
                        <td class="mono muted">{rec.summary}</td>
                        <td class="mono nowrap">{formatKb(rec.bytes)}</td>
                        <td class="nowrap">
                          <span class={["res-tag", rec.status === "Completed" ? "ok" : ""]}>
                            {statusLabel(rec.status)}
                          </span>
                        </td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
          </div>

        <!-- ============================================================== -->
        <!-- 5. INFORMAZIONI & COMMUNITY                                    -->
        <!-- ============================================================== -->
        {:else}
          <div class="group-card about-hero">
            <img src="/keyplate-icon.png" alt="" class="about-logo" />
            <div class="about-meta">
              <h2>Keyplate Studio Prepress</h2>
              <p class="muted small">{t("settings_ui.about_tagline")}</p>
              <div class="about-pills">
                <span class="mini-pill mono">{t("settings_ui.about_version")} v{APP_VERSION}</span>
                <span class="mini-pill mono">{t("settings_ui.about_license")}: {t("settings_ui.about_license_val")}</span>
              </div>
            </div>
          </div>

          <div class="group-card">
            <span class="sec-kicker">{t("settings_ui.about_story_title")}</span>
            <p class="story-body">{t("settings_ui.about_story_body")}</p>
          </div>

          <div class="group-card">
            <div class="setting-row">
              <div>
                <strong>{t("settings_ui.about_github_title")}</strong>
                <p class="muted small">{t("settings_ui.about_github_desc")}</p>
              </div>
              <a
                class="btn secondary sm link-as-btn"
                href="https://github.com/dddanydv/KeyPlate"
                target="_blank"
                rel="noopener noreferrer"
              >
                {t("settings_ui.about_github_btn")}
              </a>
            </div>

            <div class="setting-row">
              <div>
                <strong>{t("settings_ui.about_discord_title")}</strong>
                <p class="muted small">{t("settings_ui.about_discord_desc")}</p>
              </div>
              <a
                class="btn secondary sm link-as-btn"
                href="https://discord.gg/rDDYTrwrCa"
                target="_blank"
                rel="noopener noreferrer"
              >
                {t("settings_ui.about_discord_btn")}
              </a>
            </div>

            <div class="setting-row">
              <div>
                <strong>{t("settings_ui.about_support_title")}</strong>
                <p class="muted small">{t("settings_ui.about_support_desc")}</p>
              </div>
              <span class="soon-badge">{t("settings_ui.coming_soon")}</span>
            </div>
          </div>
        {/if}
      </div>
    </div>
  </div>
</section>

<style>
  .prefs-root {
    min-width: 0;
  }

  .prefs-single {
    width: 100%;
    max-width: 840px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }

  .mobile-cat-bar {
    display: none;
  }

  .mobile-cat-select {
    width: 100%;
    border: 1px solid var(--border-strong);
    border-radius: 9px;
    padding: 10px 12px;
    font-size: 0.88rem;
    font-weight: 600;
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow-sm);
  }

  .prefs-nav {
    position: sticky;
    top: 4px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 8px;
  }

  .cat-btn {
    appearance: none;
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    text-align: left;
    padding: 9px 10px;
    border-radius: 8px;
    font-size: 0.82rem;
    font-weight: 500;
    cursor: pointer;
    display: flex;
    align-items: center;
    gap: 9px;
    transition: background 0.14s ease, color 0.14s ease, border-color 0.14s ease;
  }

  .cat-btn:hover {
    background: var(--surface-alt);
    color: var(--text);
  }

  .cat-btn.active {
    background: var(--ink);
    color: #ffffff;
    font-weight: 600;
  }

  .cat-icon {
    width: 17px;
    height: 17px;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }
  .cat-icon svg {
    width: 16px;
    height: 16px;
  }

  .cat-label {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cat-badge {
    font-size: 0.67rem;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(24, 24, 27, 0.08);
    color: inherit;
  }
  .cat-btn.active .cat-badge {
    background: rgba(255, 255, 255, 0.18);
  }

  .net-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #a1a1aa;
    flex-shrink: 0;
  }
  .net-dot.on {
    background: #22c55e;
  }

  /* Area principale */
  .prefs-main {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }

  .prefs-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
    padding: 2px 2px 4px;
  }

  .prefs-head-text h1 {
    margin: 0;
    font-size: 1.18rem;
    letter-spacing: -0.02em;
  }
  .prefs-head-text p {
    margin: 3px 0 0;
    font-size: 0.81rem;
  }

  .level-switch {
    display: inline-flex;
    background: var(--surface);
    border: 1px solid var(--border);
    padding: 3px;
    border-radius: 9px;
    gap: 2px;
    flex-shrink: 0;
  }

  .lvl-btn {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 600;
    padding: 5px 12px;
    border-radius: 6px;
    cursor: pointer;
    transition: background 0.14s ease, color 0.14s ease;
  }
  .lvl-btn.active {
    background: var(--ink);
    color: #ffffff;
  }

  .prefs-body {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }

  .group-card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }

  .group-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .sec-kicker {
    font-size: 0.68rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  /* Chip stampanti */
  .printer-chips {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
    gap: 8px;
  }

  .printer-chip {
    appearance: none;
    text-align: left;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-alt);
    padding: 10px 12px;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 3px;
    color: var(--text);
    transition: border-color 0.14s ease, background 0.14s ease;
  }
  .printer-chip:hover {
    border-color: var(--border-strong);
  }
  .printer-chip.selected {
    background: var(--surface);
    border-color: var(--ink);
    box-shadow: 0 0 0 1px var(--ink);
  }

  .chip-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 0.83rem;
  }
  .chip-top strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mini-tag {
    font-size: 0.63rem;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--ink);
    color: #ffffff;
    flex-shrink: 0;
  }

  /* Scansione LAN collassabile */
  .lan-fold {
    border-top: 1px solid var(--border);
    padding-top: 10px;
  }
  .lan-fold summary {
    font-size: 0.78rem;
    font-weight: 600;
    color: var(--text);
    cursor: pointer;
  }
  .lan-fold-body {
    margin-top: 10px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .grid-3-scan {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    flex-wrap: wrap;
  }
  .grid-3-scan .f-field {
    flex: 1 1 160px;
  }
  .scan-btn-col {
    flex-shrink: 0;
  }

  .disc-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .disc-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--surface-alt);
    font-size: 0.8rem;
  }

  /* Campi form */
  .grid-2 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .span-2 {
    grid-column: 1 / -1;
  }

  .f-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .f-field span {
    font-size: 0.74rem;
    color: var(--muted);
    font-weight: 500;
  }
  .f-field input,
  .f-field select {
    width: 100%;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    padding: 8px 10px;
    font-size: 0.83rem;
    background: var(--surface);
    color: var(--text);
  }

  .path-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 8px;
  }

  .catalog-strip {
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-alt);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.8rem;
  }
  .catalog-strip-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .tier-pill {
    font-size: 0.65rem;
    font-weight: 700;
    padding: 2px 7px;
    border-radius: 999px;
    border: 1px solid var(--border-strong);
    color: var(--muted);
    background: var(--surface);
  }
  .tier-pill.verified {
    background: #f0fdf4;
    border-color: #bbf7d0;
    color: #166534;
  }
  .tier-pill.community {
    background: #f0f9ff;
    border-color: #bae6fd;
    color: #0369a1;
  }

  /* Protocolli */
  .proto-block {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .proto-card {
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 11px 13px;
    background: var(--surface-alt);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .proto-btn {
    appearance: none;
    text-align: left;
    color: var(--text);
    cursor: pointer;
    transition: border-color 0.14s ease, background 0.14s ease;
  }
  .proto-btn:hover { border-color: var(--border-strong); }
  .proto-card.active {
    background: var(--surface);
    border-color: var(--ink);
    box-shadow: 0 0 0 1px var(--ink);
  }
  .proto-card.soon {
    opacity: 0.72;
  }
  .proto-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 0.8rem;
  }
  .proto-card p {
    margin: 0;
    line-height: 1.38;
  }
  .status-dot-ok {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #16a34a;
    flex-shrink: 0;
  }

  .active-badge {
    font-size: 0.66rem;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 999px;
    background: #f0fdf4;
    border: 1px solid #bbf7d0;
    color: #166534;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .ipp-wizard {
    display: flex;
    flex-direction: column;
    gap: 11px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border);
  }
  .ipp-wiz-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .ipp-wiz-head p {
    margin: 3px 0 0;
    line-height: 1.4;
  }
  .ipp-badges {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    flex-shrink: 0;
  }
  .ipp-wiz-controls {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    flex-wrap: wrap;
  }
  .ipp-os-guide {
    margin-top: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ipp-url-box {
    margin-top: 2px;
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .ipp-url-box code {
    padding: 5px 9px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface-alt);
    font-size: 0.76rem;
    word-break: break-all;
  }
  .soon-badge {
    font-size: 0.66rem;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--surface-alt);
    border: 1px solid var(--border-strong);
    color: var(--muted);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .adv-divider {
    border-top: 1px dashed var(--border-strong);
    padding-top: 12px;
  }

  .hint-line {
    margin: 0;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--surface-alt);
    border: 1px solid var(--border);
    line-height: 1.4;
  }

  .inline-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .inline-msg {
    font-size: 0.77rem;
    line-height: 1.38;
  }
  .inline-msg.ok { color: #166534; }
  .inline-msg.err { color: #991b1b; }

  .banner {
    padding: 9px 12px;
    border-radius: 8px;
    font-size: 0.78rem;
  }
  .banner.ok { background: #f0fdf4; border: 1px solid #bbf7d0; color: #166534; }
  .banner.err { background: #fef2f2; border: 1px solid #fecaca; color: #991b1b; }

  .check-row {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 0.81rem;
    cursor: pointer;
  }

  .notif-checks {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 9px 14px;
  }

  .card-foot {
    padding-top: 12px;
    border-top: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  /* Mode cards (Standalone vs Spooler) */
  .mode-cards {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .mode-opt {
    appearance: none;
    text-align: left;
    border: 1.5px solid var(--border);
    border-radius: 10px;
    background: var(--surface-alt);
    padding: 13px 14px;
    cursor: pointer;
    color: var(--text);
    display: flex;
    flex-direction: column;
    gap: 4px;
    transition: border-color 0.14s ease, background 0.14s ease;
  }
  .mode-opt.selected {
    background: var(--surface);
    border-color: var(--ink);
    box-shadow: 0 0 0 1px var(--ink);
  }
  .mode-opt-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 0.86rem;
  }
  .mode-opt p { margin: 0; line-height: 1.4; }
  .radio-ring {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid var(--border-strong);
    flex-shrink: 0;
  }
  .mode-opt.selected .radio-ring {
    border-color: var(--ink);
    background: radial-gradient(circle, var(--ink) 45%, transparent 50%);
  }

  /* Righe impostazioni pulite */
  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border);
    font-size: 0.84rem;
    min-width: 0;
    max-width: 100%;
  }
  .setting-row > div {
    min-width: 0;
    max-width: 100%;
    overflow-wrap: break-word;
  }
  .setting-row:last-child {
    padding-bottom: 0;
    border-bottom: 0;
  }
  .setting-row p {
    margin: 3px 0 0;
    line-height: 1.4;
  }

  .tag-pair,
  .about-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 7px;
  }
  .mini-pill {
    font-size: 0.7rem;
    font-weight: 600;
    padding: 3px 8px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface-alt);
    color: var(--muted);
  }
  .mini-pill.active {
    border-color: var(--ink);
    background: var(--ink);
    color: #ffffff;
  }
  .pill-btn {
    appearance: none;
    cursor: pointer;
    transition: background 0.14s ease, color 0.14s ease, border-color 0.14s ease;
  }
  .tac-pref-ctrl {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .tac-pref-ctrl input {
    width: 110px;
    accent-color: var(--ink);
  }
  .pill-btn:hover:not(.active) {
    border-color: var(--border-strong);
    color: var(--text);
  }

  .icc-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .icc-row {
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--surface-alt);
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 0.8rem;
  }

  /* Diagnostica & Storico */
  .diag-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .diag-box {
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-alt);
    padding: 9px 11px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.8rem;
  }
  .ok-txt { color: #166534; }
  .warn-txt { color: #92400e; }
  .break-all { word-break: break-all; }
  .mt-6 { margin-top: 6px; }
  .no-m { margin: 0; }

  .sys-table-wrap {
    width: 100%;
    max-width: 100%;
    min-width: 0;
    overflow-x: auto;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 9px;
    max-height: 320px;
  }
  .sys-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.77rem;
  }
  .sys-table th {
    text-align: left;
    font-size: 0.66rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
    background: var(--surface-alt);
    padding: 7px 10px;
    border-bottom: 1px solid var(--border);
    white-space: nowrap;
  }
  .sys-table td {
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
    vertical-align: middle;
  }
  .doc-col {
    font-weight: 600;
    max-width: 210px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .nowrap { white-space: nowrap; }
  .res-tag {
    font-size: 0.69rem;
    font-weight: 700;
    padding: 2px 6px;
    border-radius: 4px;
    border: 1px solid var(--border-strong);
    color: var(--muted);
  }
  .res-tag.ok {
    background: #f0fdf4;
    border-color: #bbf7d0;
    color: #166534;
  }

  /* Chi siamo */
  .about-hero {
    flex-direction: row;
    align-items: center;
    gap: 16px;
  }
  .about-logo {
    width: 56px;
    height: 56px;
    border-radius: 14px;
    flex-shrink: 0;
  }
  .about-meta h2 {
    margin: 0;
    font-size: 1.05rem;
    letter-spacing: -0.02em;
  }
  .about-meta p {
    margin: 3px 0 0;
  }
  .story-body {
    margin: 0;
    font-size: 0.84rem;
    line-height: 1.55;
    color: var(--text);
  }
  .link-as-btn {
    text-decoration: none;
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
  }

  @media (max-width: 820px) {
    .mobile-cat-bar {
      display: block;
    }
  }

  @media (max-width: 620px) {
    .group-card {
      padding: 14px;
    }
    .prefs-head-text {
      min-width: 0;
      max-width: 100%;
    }
    .grid-2,
    .mode-cards,
    .diag-grid,
    .notif-checks {
      grid-template-columns: 1fr;
    }
    .setting-row {
      flex-direction: column;
      align-items: flex-start;
    }
    .about-hero {
      flex-direction: column;
      align-items: flex-start;
    }
  }
</style>