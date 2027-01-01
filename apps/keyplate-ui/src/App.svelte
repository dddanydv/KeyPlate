<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getConfig, getPrinterStatus, isTauriRuntime } from "./lib/api";
  import { APP_VERSION } from "./lib/appVersion";
  import { attachDrawerSwipe } from "./lib/drawerSwipe";
  import { getErrorLog, reportError } from "./lib/errorCenter.svelte";
  import { isBasic, syncExperienceWithRole } from "./lib/experienceProfile.svelte";
  import { translateAlert } from "./lib/formatters";
  import { t } from "./lib/i18n.svelte";
  import { notifyLocal } from "./lib/notifications.svelte";
  import {
    checkForStartupUpdate,
    closeUpdateModal,
    getActiveSpoolerUpdate,
    getActiveUpdate,
    getUpdateModalOpen,
  } from "./lib/updater.svelte";
  import { takePendingSharedFiles } from "./lib/printApi";
  import { takeAndroidSharedFiles } from "./lib/settingsApi";
  import {
    getSpoolerConfig,
    spoolerAuthLogout,
    spoolerAuthMe,
    type SpoolAuthMeDto,
    type SpoolerConfigDto,
  } from "./lib/spoolerApi";
  import type {
    KeyplateConfig,
    MaintFilter,
    NavTab,
    PrinterProfile,
    PrinterTelemetry,
    PrintSubView,
    SettingsCategory,
  } from "./lib/types";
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
  import UpdateModal from "./components/UpdateModal.svelte";
  import WelcomeWizard from "./components/WelcomeWizard.svelte";

  const ONBOARDING_KEY = "keyplate.onboarding.done";

  interface SidebarSubItem {
    id: string;
    label: string;
    badge?: string | number;
    dot?: boolean;
  }

  let activeTab = $state<NavTab>("dashboard");
  let settingsCat = $state<SettingsCategory>("printers");
  let maintFilter = $state<MaintFilter>("all");
  let printSubView = $state<PrintSubView>("simple");
  let expandedGroups = $state<Partial<Record<NavTab, boolean>>>({ settings: false });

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
  let wizardSeq = $state(0);
  let wizardIsReconfigure = $state(false);
  let tourOpen = $state(false);
  const updateModalOpen = $derived(getUpdateModalOpen());
  const activeUpdateInfo = $derived(getActiveUpdate());
  const activeSpoolerUpdate = $derived(getActiveSpoolerUpdate());

  function openWizard(reconfigure = true) {
    wizardIsReconfigure = reconfigure;
    wizardSeq += 1;
    wizardOpen = true;
  }
  const errorCount = $derived(getErrorLog().length);
  const basicMode = $derived(isBasic());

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

  let consumingShared = false;

  async function consumeSharedFiles() {
    if (consumingShared) return;
    consumingShared = true;
    try {
      const fromAndroid = takeAndroidSharedFiles();
      const fromTauri = await takePendingSharedFiles().catch(() => []);
      const files = Array.from(new Set([...fromAndroid, ...fromTauri]));
      if (!files.length) return;
      const valid = files.filter(isPrintablePath);
      const ready = valid.length > 0 ? valid : files;
      if (ready.length > 1) {
        let spEnabled = Boolean(spoolerCfg?.enabled);
        if (!spoolerCfg) {
          const sp = await getSpoolerConfig().catch(() => null);
          spEnabled = Boolean(sp?.enabled);
        }
        if (spEnabled) {
          activeTab = "dashboard";
          drawerOpen = false;
          droppedBatch = { paths: ready, seq: Date.now() };
          return;
        }
      }
      openExternalFile(ready[0]);
    } finally {
      consumingShared = false;
    }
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

  const maintSubItems = $derived.by((): SidebarSubItem[] => {
    const units = (telemetry?.supplies ?? []).filter((s) => s.supply_type !== "Toner");
    if (units.length === 0) return [];
    const drums = units.filter((s) => `${s.supply_type} ${s.name}`.toLowerCase().match(/drum|opc|tamburo/));
    const devs = units.filter((s) => `${s.supply_type} ${s.name}`.toLowerCase().match(/developer|svilupp/));
    const mech = units.filter((s) => !drums.includes(s) && !devs.includes(s));

    const out: SidebarSubItem[] = [
      { id: "all", label: t("maintenance_grid.tab_all"), badge: units.length },
    ];
    if (drums.length > 0) {
      out.push({ id: "drums", label: t("maintenance_grid.tab_drums"), badge: drums.length });
    }
    if (devs.length > 0) {
      out.push({ id: "developers", label: t("maintenance_grid.tab_developers"), badge: devs.length });
    }
    if (mech.length > 0) {
      out.push({ id: "mechanical", label: t("maintenance_grid.tab_mechanical"), badge: mech.length });
    }
    return out;
  });

  const printSubItems = $derived.by((): SidebarSubItem[] => {
    if (basicMode) return [];
    return [
      { id: "simple", label: t("print_ctrl.mode_simple") },
      { id: "sheet", label: t("print_ctrl.tab_sheet") },
      { id: "impose", label: t("print_ctrl.tab_impose") },
      { id: "color", label: t("print_ctrl.tab_color") },
      { id: "hardware", label: t("print_ctrl.tab_hardware") },
    ];
  });

  const settingsSubItems = $derived.by((): SidebarSubItem[] => {
    const all: SidebarSubItem[] = [
      { id: "printers", label: t("settings_ui.cat_printers"), badge: printers.length },
      { id: "network", label: t("settings_ui.cat_network"), dot: Boolean(spoolerCfg?.enabled) },
      { id: "color", label: t("settings_ui.cat_color") },
      { id: "system", label: t("settings_ui.cat_system") },
      { id: "about", label: t("settings_ui.cat_about") },
    ];
    return basicMode ? all.filter((item) => item.id !== "color") : all;
  });

  function subItemsFor(tab: NavTab): SidebarSubItem[] {
    if (tab === "settings") return settingsSubItems;
    if (tab === "print") return printSubItems;
    if (tab === "maintenance") return maintSubItems;
    return [];
  }

  const navEntries = $derived(
    navItems.map((item) => ({
      ...item,
      subs: subItemsFor(item.id),
      isExpanded: Boolean(expandedGroups[item.id]),
    }))
  );

  function isSubActive(tab: NavTab, subId: string): boolean {
    if (activeTab !== tab) return false;
    if (tab === "settings") return settingsCat === subId;
    if (tab === "print") return printSubView === subId;
    if (tab === "maintenance") return maintFilter === subId;
    return false;
  }

  function toggleGroup(tab: NavTab, e: MouseEvent) {
    e.stopPropagation();
    expandedGroups = { ...expandedGroups, [tab]: !expandedGroups[tab] };
  }

  function goSubItem(tab: NavTab, subId: string) {
    const leavingSettings = activeTab === "settings" && tab !== "settings";
    if (tab === "settings") settingsCat = subId as SettingsCategory;
    else if (tab === "print") printSubView = subId as PrintSubView;
    else if (tab === "maintenance") maintFilter = subId as MaintFilter;
    activeTab = tab;
    expandedGroups = { ...expandedGroups, [tab]: true };
    drawerOpen = false;
    if (leavingSettings) {
      refreshAccountState(true);
    }
  }

  $effect(() => {
    if (basicMode && settingsCat === "color") {
      settingsCat = "printers";
    }
  });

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

  const activeSubLabel = $derived.by(() => {
    if (activeTab === "settings") {
      return settingsSubItems.find((s) => s.id === settingsCat)?.label ?? "";
    }
    if (activeTab === "maintenance" && maintFilter !== "all") {
      return maintSubItems.find((s) => s.id === maintFilter)?.label ?? "";
    }
    if (activeTab === "print" && !basicMode && printSubView !== "simple") {
      return printSubItems.find((s) => s.id === printSubView)?.label ?? "";
    }
    return "";
  });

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
          syncExperienceWithRole(authMe?.user?.role);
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

  const snmpAlertHistory = new Map<string, Set<string>>();

  async function refreshFor(target: PrinterProfile | null) {
    if (!target) return;
    loading = true;
    error = null;
    const hadBaseline = snmpAlertHistory.has(target.id);
    const prevSet = snmpAlertHistory.get(target.id) ?? new Set<string>();
    try {
      const nextTel = await getPrinterStatus(
        target.ip,
        target.snmp_community,
        target.model_profile ?? null
      );
      telemetry = nextTel;

      const currentAlerts = (nextTel.alerts ?? [])
        .filter((a) => !a.description.toLowerCase().includes("sleep"))
        .map((a) => ({ raw: a.description, ...translateAlert(a) }));
      const nextSet = new Set(currentAlerts.map((a) => a.raw));
      snmpAlertHistory.set(target.id, nextSet);

      if (hadBaseline) {
        for (const al of currentAlerts) {
          if ((al.tone === "err" || al.tone === "warn") && !prevSet.has(al.raw)) {
            void notifyLocal(
              "snmp_alert",
              t("notifications.snmp_alert_title", { printer: target.name }),
              al.label,
              `snmp:${target.id}:${al.raw}`
            );
          }
        }
      }
    } catch (e) {
      telemetry = null;
      error = reportError("SNMP", e, false).summary;
      if (hadBaseline && !prevSet.has("__offline__")) {
        prevSet.add("__offline__");
        snmpAlertHistory.set(target.id, prevSet);
        void notifyLocal(
          "snmp_alert",
          t("notifications.snmp_offline_title"),
          t("notifications.snmp_offline_body", { printer: target.name, ip: target.ip }),
          `snmp:${target.id}:offline`
        );
      } else if (!hadBaseline) {
        snmpAlertHistory.set(target.id, new Set(["__offline__"]));
      }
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
    const hasSubs = subItemsFor(tab).length > 0;
    const sameTab = activeTab === tab;

    if (sameTab && hasSubs) {
      expandedGroups = { ...expandedGroups, [tab]: !expandedGroups[tab] };
      return;
    }

    activeTab = tab;
    if (hasSubs) {
      expandedGroups = { [tab]: true };
    } else {
      expandedGroups = {};
    }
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

  async function finishWizard() {
    wizardOpen = false;
    try {
      localStorage.setItem(ONBOARDING_KEY, "1");
    } catch {
      // ignore
    }
    const freshCfg = await getConfig().catch(() => null);
    if (freshCfg) {
      await handleConfigUpdated(freshCfg, freshCfg.default_printer);
    }
    await refreshAccountState(true);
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

      if (!disposed) {
        await consumeSharedFiles();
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
          let openedWiz = false;
          try {
            if (localStorage.getItem(ONBOARDING_KEY) !== "1") {
              openWizard(false);
              openedWiz = true;
            }
          } catch {
            // ignore
          }
          if (!openedWiz) {
            setTimeout(() => {
              if (!disposed && !wizardOpen) {
                void checkForStartupUpdate();
              }
            }, 3500);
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

    const onSharedInbox = () => {
      if (!disposed) void consumeSharedFiles();
    };
    const onShareError = (ev: Event) => {
      if (disposed) return;
      const detail = (ev as CustomEvent<{ message?: string }>).detail;
      reportError("Share", detail?.message || "Impossibile importare il file condiviso.", true);
    };
    const onPermissionsUpdated = () => {
      if (!disposed) {
        void refreshAccountState(true);
        void refreshFor(activePrinter);
      }
    };
    const onVisibility = () => {
      if (!disposed && document.visibilityState === "visible") {
        consumeSharedFiles();
      }
    };
    window.addEventListener("keyplate-shared-inbox", onSharedInbox);
    window.addEventListener("keyplate-share-error", onShareError);
    window.addEventListener("keyplate-permissions-updated", onPermissionsUpdated);
    document.addEventListener("visibilitychange", onVisibility);

    return () => {
      disposed = true;
      detachSwipe();
      window.removeEventListener("keyplate-shared-inbox", onSharedInbox);
      window.removeEventListener("keyplate-share-error", onShareError);
      window.removeEventListener("keyplate-permissions-updated", onPermissionsUpdated);
      document.removeEventListener("visibilitychange", onVisibility);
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
  {#key wizardSeq}
    <WelcomeWizard
      {config}
      isReconfigure={wizardIsReconfigure}
      onDone={finishWizard}
      onStartTour={startGuidedTour}
      onConfigUpdated={handleConfigUpdated}
    />
  {/key}
{/if}

{#if updateModalOpen && (activeUpdateInfo || activeSpoolerUpdate)}
  <UpdateModal
    info={activeUpdateInfo}
    spoolerUpdate={activeSpoolerUpdate}
    onClose={closeUpdateModal}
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
    onGoSettings={() => goSubItem("settings", "network")}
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
      <img src="/keyplate-icon.png" alt="" class="mobile-logo-img" />
      <span class="mobile-brand">Keyplate</span>
      <span class="mobile-sep">/</span>
      <span class="mobile-tab">{activeSubLabel || activeTabLabel}</span>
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
        onOpenWizard={() => openWizard(true)}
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
          <img src="/keyplate-icon.png" alt="" class="brand-logo-img" />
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
      {#each navEntries as item (item.id)}
        <div class="nav-group">
          <div class="nav-row">
            <button
              type="button"
              data-tour={`nav-${item.id}`}
              class={["nav-btn", { active: activeTab === item.id, "has-sub": item.subs.length > 0 }]}
              onclick={() => goTab(item.id)}
            >
              <span class="nav-ico" aria-hidden="true">
                {#if item.id === "dashboard"}
                  <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linejoin="round">
                    <rect x="3" y="3" width="6" height="6" rx="1.4" />
                    <rect x="11" y="3" width="6" height="6" rx="1.4" />
                    <rect x="3" y="11" width="6" height="6" rx="1.4" />
                    <rect x="11" y="11" width="6" height="6" rx="1.4" />
                  </svg>
                {:else if item.id === "print"}
                  <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linejoin="round">
                    <path d="M5.5 7V3.5h9V7M5.5 14H4a1.5 1.5 0 0 1-1.5-1.5v-4A1.5 1.5 0 0 1 4 7h12a1.5 1.5 0 0 1 1.5 1.5v4A1.5 1.5 0 0 1 16 14h-1.5" />
                    <rect x="5.5" y="11.5" width="9" height="5" rx="0.9" />
                  </svg>
                {:else if item.id === "scan"}
                  <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M4 6.5V5a1.5 1.5 0 0 1 1.5-1.5H7M13 3.5h1.5A1.5 1.5 0 0 1 16 5v1.5M16 13.5V15a1.5 1.5 0 0 1-1.5 1.5H13M7 16.5H5.5A1.5 1.5 0 0 1 4 15v-1.5" />
                    <line x1="3" y1="10" x2="17" y2="10" />
                  </svg>
                {:else if item.id === "maintenance"}
                  <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M3 10h3.2l1.8-4.5 3.4 9 1.8-4.5H17" />
                  </svg>
                {:else}
                  <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round">
                    <circle cx="10" cy="10" r="2.6" />
                    <path d="M10 3v2M10 15v2M3 10h2M15 10h2M5.1 5.1l1.4 1.4M13.5 13.5l1.4 1.4M14.9 5.1l-1.4 1.4M6.5 13.5l-1.4 1.4" />
                  </svg>
                {/if}
              </span>
              <span class="nav-label">{item.label}</span>
            </button>

            {#if item.subs.length > 0}
              <button
                type="button"
                class={["nav-chev", { open: item.isExpanded }]}
                aria-label={item.label}
                aria-expanded={item.isExpanded}
                onclick={(e) => toggleGroup(item.id, e)}
              >
                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true">
                  <path d="M4.5 6.2 8 9.8l3.5-3.6" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
            {/if}
          </div>

          {#if item.subs.length > 0 && item.isExpanded}
            <div class="nav-sublist">
              {#each item.subs as sub (sub.id)}
                <button
                  type="button"
                  class={["nav-subbtn", { active: isSubActive(item.id, sub.id) }]}
                  onclick={() => goSubItem(item.id, sub.id)}
                >
                  <span class="nav-sublabel">{sub.label}</span>
                  {#if sub.badge !== undefined}
                    <span class="nav-subbadge mono">{sub.badge}</span>
                  {:else if sub.dot}
                    <i class="nav-subdot" aria-hidden="true"></i>
                  {/if}
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {/each}
    </nav>

    <div class="sidebar-footer">
      <div class="conn-row">
        <span class={["dot", { ok: !!telemetry && !error, err: !telemetry && !!error }]}></span>
        <div class="conn-meta">
          <div class="conn-head">
            <span class="conn-status">
              {telemetry && !error
                ? t("app.status_connected")
                : loading
                  ? t("app.status_connecting")
                  : t("app.status_disconnected")}
            </span>
            <button
              type="button"
              class={["sidebar-refresh", { spinning: loading }]}
              disabled={loading || !activePrinter}
              title={t("dashboard.refresh_snmp_title")}
              aria-label={t("dashboard.refresh_snmp_title")}
              onclick={() => refreshFor(activePrinter)}
            >
              <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
                <path d="M13 8a5 5 0 1 1-1.4-3.5M13 3.2v2.4h-2.4" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            </button>
          </div>
          {#if printers.length > 1}
            <select
              class="sidebar-printer-select"
              aria-label={t("dashboard.active_printer_aria")}
              value={selectedPrinterId}
              onchange={(e) => handleSelectPrinter(e.currentTarget.value)}
            >
              {#each printers as p (p.id)}
                <option value={p.id}>{p.name}</option>
              {/each}
            </select>
          {:else}
            <div class="conn-printer" title={activePrinter?.name ?? ""}>
              {activePrinter?.name ?? t("app.no_printer")}
            </div>
          {/if}
          <div class="conn-ip mono">{activePrinter?.ip ?? "—"}</div>
        </div>
      </div>
      <div class="version mono">
        Keyplate v{APP_VERSION} {!isTauriRuntime() ? `· ${t("app.preview_badge")}` : ""}
      </div>
    </div>
  </aside>

  <div class="main-col">
    <div class="cmyk-hairline" aria-hidden="true">
      <i class="c"></i><i class="m"></i><i class="y"></i><i class="k"></i>
    </div>
    <header class="desktop-topbar">
      <div class="desktop-topbar-left">
        <span class="desktop-tab-title">{activeTabLabel}</span>
        {#if activeSubLabel}
          <span class="desktop-crumb-sep">/</span>
          <span class="desktop-sub-title">{activeSubLabel}</span>
        {/if}
        {#if spoolerCfg?.enabled}
          <span class="top-mode-tag mono">{t("mode.spooler")}</span>
        {:else}
          <span class="top-mode-tag mono">{t("mode.standalone")}</span>
        {/if}
        {#if basicMode}
          <span class="top-mode-tag">{t("experience.basic_short")}</span>
        {/if}
      </div>

      <div data-tour="account-desktop">
        <AccountMenu
          {spoolerCfg}
          {authMe}
          {authRequired}
          {errorCount}
          onOpenModal={openAccountModal}
          onOpenWizard={() => openWizard(true)}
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
            onGoSettings={() => goSubItem("settings", "network")}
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
        <Maintenance {telemetry} bind:activeFilter={maintFilter} />
      {:else if activeTab === "print"}
        {#key activePrinter?.id}
          <PrintView printer={activePrinter} {incomingFile} bind:activeSubView={printSubView} />
        {/key}
      {:else if activeTab === "scan"}
        {#key activePrinter?.id}
          <ScanView printer={activePrinter} />
        {/key}
      {:else}
        <SettingsView
          {config}
          {selectedPrinterId}
          bind:activeCat={settingsCat}
          onSelectPrinter={handleSelectPrinter}
          onConfigUpdated={handleConfigUpdated}
          onOpenWizard={() => openWizard(true)}
          onOpenTour={startGuidedTour}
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