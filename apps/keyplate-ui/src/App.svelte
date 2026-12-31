<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getConfig, getPrinterStatus, isTauriRuntime } from "./lib/api";
  import { attachDrawerSwipe } from "./lib/drawerSwipe";
  import { getErrorLog, reportError } from "./lib/errorCenter.svelte";
  import { t } from "./lib/i18n.svelte";
  import { takePendingOpenFile } from "./lib/printApi";
  import {
    getSpoolerConfig,
    spoolerAuthLogout,
    spoolerAuthMe,
    type SpoolAuthMeDto,
    type SpoolerConfigDto,
  } from "./lib/spoolerApi";
  import type { KeyplateConfig, NavTab, PrinterProfile, PrinterTelemetry } from "./lib/types";
  import AccountMenu, { type AccountModalTab } from "./components/AccountMenu.svelte";
  import AccountModal from "./components/AccountModal.svelte";
  import Dashboard from "./components/Dashboard.svelte";
  import ErrorToast from "./components/ErrorToast.svelte";
  import GuidedTour from "./components/GuidedTour.svelte";
  import KeyplateLoader from "./components/KeyplateLoader.svelte";
  import Maintenance from "./components/Maintenance.svelte";
  import PrintView from "./components/PrintView.svelte";
  import ScanView from "./components/ScanView.svelte";
  import SettingsView from "./components/SettingsView.svelte";
  import WelcomeWizard from "./components/WelcomeWizard.svelte";

  const ONBOARDING_KEY = "keyplate.onboarding.done";

  let activeTab = $state<NavTab>("dashboard");
  let config = $state<KeyplateConfig | null>(null);
  let selectedPrinterId = $state("");
  let telemetry = $state<PrinterTelemetry | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let drawerOpen = $state(false);
  let sidebarEl = $state<HTMLElement | null>(null);
  let drawerDragProgress = $state<number | null>(null);
  let dragActive = $state(false);
  let splashVisible = $state(true);
  let splashFading = $state(false);
  let bootStage = $state<"config" | "printer" | "ready">("config");

  // Account, Spooler & Welcome Wizard
  let spoolerCfg = $state<SpoolerConfigDto | null>(null);
  let authMe = $state<SpoolAuthMeDto | null>(null);
  let authRequired = $state(false);
  let spoolerEpoch = $state(0);
  let accountModalOpen = $state(false);
  let accountModalTab = $state<AccountModalTab>("profile");
  let accountSwitchMode = $state(false);
  let wizardOpen = $state(false);
  let tourOpen = $state(false);
  const errorCount = $derived(getErrorLog().length);

  let incomingFile = $state<{
    path: string;
    seq: number;
    spoolJobId?: string | null;
    spoolJobName?: string | null;
  } | null>(null);
  let droppedBatch = $state<{ paths: string[]; seq: number } | null>(null);

  const PRINTABLE_EXTS = [".pdf", ".png", ".jpg", ".jpeg", ".tif", ".tiff", ".webp", ".bmp"];

  function isPrintablePath(p: string): boolean {
    const low = p.toLowerCase();
    return PRINTABLE_EXTS.some((ext) => low.endsWith(ext));
  }

  function openExternalFile(path: string) {
    incomingFile = { path, seq: Date.now() };
    activeTab = "print";
    drawerOpen = false;
  }

  const printers = $derived<PrinterProfile[]>(config?.printers ?? []);

  const activePrinter = $derived<PrinterProfile | null>(
    printers.find((p) => p.id === selectedPrinterId) ?? printers[0] ?? null
  );

  const navItems = $derived<{ id: NavTab; label: string }[]>([
    { id: "dashboard", label: t("nav.dashboard") },
    { id: "print", label: t("nav.print") },
    { id: "scan", label: t("nav.scan") },
    { id: "maintenance", label: t("nav.maintenance") },
    { id: "settings", label: t("nav.settings") },
  ]);

  const splashStatus = $derived(
    bootStage === "config"
      ? t("loader.loading_config")
      : bootStage === "printer"
        ? t("loader.connecting_printer")
        : t("loader.ready")
  );

  const activeTabLabel = $derived(
    navItems.find((n) => n.id === activeTab)?.label ?? "Keyplate"
  );

  async function refreshAccountState(bumpDashboard = false) {
    try {
      const sp = await getSpoolerConfig();
      spoolerCfg = sp;
      if (!sp.enabled) {
        authMe = null;
        authRequired = false;
      } else {
        try {
          authMe = await spoolerAuthMe(sp.url, sp.token);
          authRequired = false;
        } catch (e) {
          authMe = null;
          authRequired = String(e).includes("401");
        }
      }
    } catch {
      authMe = null;
      authRequired = false;
    }
    if (bumpDashboard) {
      spoolerEpoch += 1;
    }
  }

  async function refreshFor(target: PrinterProfile | null) {
    if (!target) return;
    loading = true;
    error = null;
    try {
      telemetry = await getPrinterStatus(
        target.ip,
        target.snmp_community,
        target.model_profile ?? null
      );
    } catch (e) {
      telemetry = null;
      error = reportError("SNMP", e, false).summary;
    } finally {
      loading = false;
    }
  }

  function handleSelectPrinter(id: string) {
    selectedPrinterId = id;
    const next = printers.find((p) => p.id === id) ?? null;
    telemetry = null;
    refreshFor(next);
  }

  async function handleConfigUpdated(nextCfg: KeyplateConfig, focusPrinterId?: string) {
    config = nextCfg;
    const stillExists = nextCfg.printers.some((p) => p.id === selectedPrinterId);
    const targetId =
      focusPrinterId ??
      (stillExists
        ? selectedPrinterId
        : nextCfg.default_printer || nextCfg.printers[0]?.id || "");
    selectedPrinterId = targetId;
    const target =
      nextCfg.printers.find((p) => p.id === targetId) ?? nextCfg.printers[0] ?? null;
    telemetry = null;
    await refreshFor(target);
  }

  function goTab(tab: NavTab) {
    const leavingSettings = activeTab === "settings" && tab !== "settings";
    activeTab = tab;
    drawerOpen = false;
    if (leavingSettings) {
      refreshAccountState(true);
    }
  }

  function openAccountModal(tab: AccountModalTab, switchAccount = false) {
    accountModalTab = tab;
    accountSwitchMode = switchAccount;
    accountModalOpen = true;
  }

  async function handleLogout() {
    await spoolerAuthLogout().catch(() => {});
    await refreshAccountState(true);
  }

  function finishWizard() {
    wizardOpen = false;
    try {
      localStorage.setItem(ONBOARDING_KEY, "1");
    } catch {
      // ignore
    }
    refreshAccountState(true);
  }

  function startGuidedTour() {
    finishWizard();
    activeTab = "dashboard";
    drawerOpen = false;
    tourOpen = true;
  }

  function handleKeydown(e: KeyboardEvent) {
    if (drawerOpen && e.key === "Escape") {
      drawerOpen = false;
    }
  }

  onMount(() => {
    let unlistenDrop: (() => void) | null = null;
    let unlistenOpen: (() => void) | null = null;
    let disposed = false;

    const detachSwipe = attachDrawerSwipe({
      isOpen: () => drawerOpen,
      setOpen: (open) => {
        drawerOpen = open;
      },
      setProgress: (progress) => {
        drawerDragProgress = progress;
      },
      getDrawerWidth: () =>
        sidebarEl?.offsetWidth || Math.min(276, Math.round(window.innerWidth * 0.84)),
      isBlocked: () =>
        splashVisible ||
        wizardOpen ||
        tourOpen ||
        accountModalOpen ||
        Boolean(document.querySelector('[role="dialog"]')),
    });

    (async () => {
      const started = Date.now();
      const loaded = await getConfig();
      if (disposed) return;
      config = loaded;
      selectedPrinterId = loaded.default_printer || loaded.printers[0]?.id || "";
      const initial =
        loaded.printers.find((p) => p.id === selectedPrinterId) ?? loaded.printers[0] ?? null;

      const cliPath = await takePendingOpenFile();
      if (!disposed && cliPath) {
        openExternalFile(cliPath);
      }

      bootStage = "printer";
      await Promise.race([
        Promise.all([refreshFor(initial), refreshAccountState(false)]),
        new Promise<void>((resolve) => setTimeout(resolve, 1300)),
      ]);
      if (disposed) return;

      bootStage = "ready";
      const elapsed = Date.now() - started;
      const minHoldMs = 850;
      if (elapsed < minHoldMs) {
        await new Promise<void>((resolve) => setTimeout(resolve, minHoldMs - elapsed));
      }
      if (disposed) return;
      splashFading = true;
      setTimeout(() => {
        if (!disposed) {
          splashVisible = false;
          try {
            if (localStorage.getItem(ONBOARDING_KEY) !== "1") {
              wizardOpen = true;
            }
          } catch {
            // ignore
          }
        }
      }, 380);
    })();

    if (isTauriRuntime()) {
      getCurrentWebview()
        .onDragDropEvent((event) => {
          const evType = event.payload.type;
          if (evType === "enter" || evType === "over") {
            dragActive = true;
          } else if (evType === "leave") {
            dragActive = false;
          } else if (evType === "drop") {
            dragActive = false;
            const validPaths = event.payload.paths.filter(isPrintablePath);
            if (validPaths.length === 0) return;
            if (activeTab === "dashboard") {
              droppedBatch = { paths: validPaths, seq: Date.now() };
            } else {
              openExternalFile(validPaths[0]);
            }
          }
        })
        .then((fn) => {
          if (disposed) fn();
          else unlistenDrop = fn;
        })
        .catch(() => {});

      listen<string>("keyplate://open-file", (event) => {
        if (event.payload && isPrintablePath(event.payload)) {
          openExternalFile(event.payload);
        }
      })
        .then((fn) => {
          if (disposed) fn();
          else unlistenOpen = fn;
        })
        .catch(() => {});
    }

    return () => {
      disposed = true;
      detachSwipe();
      unlistenDrop?.();
      unlistenOpen?.();
    };
  });
</script>

<svelte:window onkeydown={handleKeydown} />

{#if splashVisible}
  <KeyplateLoader variant="splash" statusText={splashStatus} fadingOut={splashFading} />
{/if}

{#if wizardOpen}
  <WelcomeWizard
    {config}
    onDone={finishWizard}
    onStartTour={startGuidedTour}
    onConfigUpdated={handleConfigUpdated}
  />
{/if}

{#if tourOpen}
  <GuidedTour onClose={() => (tourOpen = false)} onSetDrawer={(open) => (drawerOpen = open)} />
{/if}

{#if accountModalOpen}
  <AccountModal
    initialTab={accountModalTab}
    initialSwitchAccount={accountSwitchMode}
    {spoolerCfg}
    {authMe}
    {authRequired}
    onClose={() => {
      accountModalOpen = false;
      accountSwitchMode = false;
    }}
    onAuthChanged={() => refreshAccountState(true)}
    onGoSettings={() => goTab("settings")}
  />
{/if}

<ErrorToast onOpenLog={() => openAccountModal("errors")} />

<div class={["shell", { "drawer-open": drawerOpen, "drawer-dragging": drawerDragProgress !== null }]}>
  <header class="mobile-header">
    <button
      type="button"
      data-tour="mobile-menu"
      class={["menu-btn", { open: drawerOpen }]}
      aria-label={t("app.open_nav_menu")}
      aria-expanded={drawerOpen}
      onclick={() => (drawerOpen = !drawerOpen)}
    >
      <span class="menu-bars" aria-hidden="true">
        <span class="bar"></span>
        <span class="bar"></span>
        <span class="bar"></span>
      </span>
    </button>

    <div class="mobile-title">
      <img src="/keyplate-icon.svg" alt="" class="mobile-logo-img" />
      <span class="mobile-brand">Keyplate</span>
      <span class="mobile-sep">/</span>
      <span class="mobile-tab">{activeTabLabel}</span>
    </div>

    <div class="mobile-right" data-tour="account-mobile">
      <span
        class={["dot", { ok: !!telemetry && !error, err: !!error }]}
        title={telemetry ? t("app.printer_connected") : t("app.printer_disconnected")}
      ></span>
      <AccountMenu
        compact={true}
        {spoolerCfg}
        {authMe}
        {authRequired}
        {errorCount}
        onOpenModal={openAccountModal}
        onOpenWizard={() => (wizardOpen = true)}
        onOpenTour={startGuidedTour}
        onLogout={handleLogout}
      />
    </div>
  </header>

  {#if drawerOpen || drawerDragProgress !== null}
    <button
      type="button"
      class={["drawer-backdrop", { dragging: drawerDragProgress !== null }]}
      style:opacity={drawerDragProgress !== null ? drawerDragProgress : undefined}
      aria-label={t("app.close_menu")}
      onclick={() => (drawerOpen = false)}
    ></button>
  {/if}

  <aside
    bind:this={sidebarEl}
    class={["sidebar", { open: drawerOpen, dragging: drawerDragProgress !== null }]}
    style:transform={drawerDragProgress !== null
      ? `translate3d(${(drawerDragProgress - 1) * 100}%, 0, 0)`
      : undefined}
  >
    <div class="brand-row">
      <div class="brand">
        <div class="brand-mark" aria-hidden="true">
          <img src="/keyplate-icon.svg" alt="" class="brand-logo-img" />
        </div>
        <div>
          <span class="brand-name">Keyplate</span>
          <span class="brand-sub">{t("app.studio_subtitle")}</span>
        </div>
      </div>

      <button
        type="button"
        class="drawer-close"
        aria-label={t("app.close_menu")}
        onclick={() => (drawerOpen = false)}
      >
        ✕
      </button>
    </div>

    <nav class="nav" data-tour="nav" aria-label={t("app.main_menu")}>
      {#each navItems as item}
        <button
          type="button"
          data-tour={`nav-${item.id}`}
          class={["nav-btn", { active: activeTab === item.id }]}
          onclick={() => goTab(item.id)}
        >
          {item.label}
        </button>
      {/each}
    </nav>

    <div class="sidebar-footer">
      <div class="conn-row">
        <span class={["dot", { ok: !!telemetry && !error, err: !telemetry && !!error }]}></span>
        <div class="conn-meta">
          <div class="conn-status">
            {telemetry && !error
              ? t("app.status_connected")
              : loading
                ? t("app.status_connecting")
                : t("app.status_disconnected")}
          </div>
          <div class="conn-printer" title={activePrinter?.name ?? ""}>
            {activePrinter?.name ?? t("app.no_printer")}
          </div>
          <div class="conn-ip mono">{activePrinter?.ip ?? "—"}</div>
        </div>
      </div>
      <div class="version mono">
        Keyplate v1.0.0 {!isTauriRuntime() ? `· ${t("app.preview_badge")}` : ""}
      </div>
    </div>
  </aside>

  <div class="main-col">
    <header class="desktop-topbar">
      <div class="desktop-topbar-left">
        <span class="desktop-tab-title">{activeTabLabel}</span>
        {#if spoolerCfg?.enabled}
          <span class="top-mode-tag mono">{t("mode.spooler")}</span>
        {:else}
          <span class="top-mode-tag mono">{t("mode.standalone")}</span>
        {/if}
      </div>

      <div data-tour="account-desktop">
        <AccountMenu
          {spoolerCfg}
          {authMe}
          {authRequired}
          {errorCount}
          onOpenModal={openAccountModal}
          onOpenWizard={() => (wizardOpen = true)}
          onOpenTour={startGuidedTour}
          onLogout={handleLogout}
        />
      </div>
    </header>

    <main class="workspace" data-tour="workspace">
      {#if activeTab === "dashboard"}
        {#key spoolerEpoch}
          <Dashboard
            {printers}
            {selectedPrinterId}
            {activePrinter}
            {telemetry}
            {loading}
            {error}
            {droppedBatch}
            onSelectPrinter={handleSelectPrinter}
            onRefresh={() => refreshFor(activePrinter)}
            onGoPrint={() => goTab("print")}
            onGoScan={() => goTab("scan")}
            onGoSettings={() => goTab("settings")}
            onOpenSpoolJob={(localPath, job) => {
              incomingFile = {
                path: localPath,
                seq: Date.now(),
                spoolJobId: job.id,
                spoolJobName: job.file_name,
              };
              activeTab = "print";
            }}
          />
        {/key}
      {:else if activeTab === "maintenance"}
        <Maintenance {telemetry} />
      {:else if activeTab === "print"}
        {#key activePrinter?.id}
          <PrintView printer={activePrinter} {incomingFile} />
        {/key}
      {:else if activeTab === "scan"}
        {#key activePrinter?.id}
          <ScanView printer={activePrinter} />
        {/key}
      {:else}
        <SettingsView
          {config}
          {selectedPrinterId}
          onSelectPrinter={handleSelectPrinter}
          onConfigUpdated={handleConfigUpdated}
        />
      {/if}
    </main>
  </div>

  {#if dragActive}
    <div class="drop-overlay" aria-hidden="true">
      <div class="drop-overlay-box">
        <strong>{t("app.drop_title")}</strong>
        <span class="muted small">{t("app.drop_formats")}</span>
      </div>
    </div>
  {/if}
</div>