<script lang="ts">
  import { onMount } from "svelte";
  import { processAvatarFile } from "../lib/avatarUtils";
  import {
    clearErrorLog,
    getErrorLog,
    humanizeError,
    reportError,
  } from "../lib/errorCenter.svelte";
  import { getLocale, t } from "../lib/i18n.svelte";
  import {
    spoolerApproveUser,
    spoolerAuthBootstrap,
    spoolerAuthLogin,
    spoolerAuthLogout,
    spoolerAuthRegister,
    spoolerChangePassword,
    spoolerCreateUser,
    spoolerDeleteUser,
    spoolerExportAccountingCsv,
    spoolerGetAccounting,
    spoolerListUsers,
    spoolerResetUserPassword,
    spoolerRotateApiKey,
    spoolerUpdateAvatar,
    spoolerUpdateProfile,
    spoolerUpdateUserRole,
    type SpoolAccountingReportDto,
    type SpoolAuthMeDto,
    type SpoolerConfigDto,
    type SpoolRole,
    type SpoolUserDto,
  } from "../lib/spoolerApi";
  import type { AccountModalTab } from "./AccountMenu.svelte";

  let {
    initialTab = "profile",
    initialSwitchAccount = false,
    spoolerCfg,
    authMe,
    authRequired = false,
    onClose,
    onAuthChanged,
    onGoSettings,
  }: {
    initialTab?: AccountModalTab;
    initialSwitchAccount?: boolean;
    spoolerCfg: SpoolerConfigDto | null;
    authMe: SpoolAuthMeDto | null;
    authRequired?: boolean;
    onClose: () => void;
    onAuthChanged: () => Promise<void> | void;
    onGoSettings: () => void;
  } = $props();

  let tab = $state<AccountModalTab>("profile");
  let showSwitcher = $state(false);
  let authSubTab = $state<"login" | "register">("login");

  let busy = $state(false);
  let errSummary = $state<string | null>(null);
  let okMsg = $state<string | null>(null);

  // Login / Register / Bootstrap
  let loginUser = $state("");
  let loginPass = $state("");
  let regUser = $state("");
  let regDisplay = $state("");
  let regPass = $state("");
  let regAvatar = $state<string | null>(null);

  let bootUser = $state("admin");
  let bootDisplay = $state("Studio Admin");
  let bootPass = $state("");
  let bootAvatar = $state<string | null>(null);

  // Team & Utenti
  let users = $state<SpoolUserDto[]>([]);
  let pendingRoles = $state<Record<string, SpoolRole>>({});
  let newUser = $state("");
  let newDisplay = $state("");
  let newPass = $state("");
  let newRole = $state<SpoolRole>("operator");
  let generatedKey = $state<{ user: string; key: string } | null>(null);
  let keyCopied = $state(false);
  let generatedTempPass = $state<{ user: string; pass: string } | null>(null);
  let tempPassCopied = $state(false);

  // Modifica profilo e cambio password personale
  let editProfileOpen = $state(false);
  let editUser = $state("");
  let editDisplay = $state("");
  let changePassOpen = $state(false);
  let curPass = $state("");
  let nextPass = $state("");
  let confirmPass = $state("");

  // Accounting
  let report = $state<SpoolAccountingReportDto | null>(null);
  let acctLoading = $state(false);

  // Log Errori
  let copiedErrId = $state<string | null>(null);
  let avatarInputEl = $state<HTMLInputElement | null>(null);

  const isSpooler = $derived(Boolean(spoolerCfg?.enabled));
  const isAdmin = $derived(authMe?.user?.role === "admin");
  const authMode = $derived(authMe?.auth_mode ?? (authRequired ? "multiuser" : "open"));
  const canEditMyAvatar = $derived(Boolean(authMe?.user?.user_id));
  const pendingUsers = $derived(users.filter((u) => u.status === "pending"));
  const activeUsers = $derived(users.filter((u) => u.status !== "pending"));
  const errorLog = $derived(getErrorLog());

  function initialsFor(name: string): string {
    const raw = name.trim();
    if (!raw) return "?";
    const parts = raw.split(/\s+/).filter(Boolean);
    return parts.length >= 2
      ? (parts[0][0] + parts[1][0]).toUpperCase()
      : raw.slice(0, 2).toUpperCase();
  }

  function roleLabel(role: string): string {
    switch (role) {
      case "admin": return t("account.role_admin");
      case "operator": return t("account.role_operator");
      case "submitter": return t("account.role_submitter");
      case "viewer": return t("account.role_viewer");
      default: return role;
    }
  }

  function fmtDate(unix: number): string {
    if (!unix) return "—";
    const loc = getLocale();
    return new Date(unix * 1000).toLocaleString(loc === "it" ? "it-IT" : loc, {
      day: "2-digit",
      month: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function failWith(source: string, raw: unknown) {
    const entry = reportError(source, raw, false);
    errSummary = entry.summary;
  }

  async function loadUsers() {
    if (!isSpooler || !isAdmin) return;
    try {
      const list = await spoolerListUsers();
      users = list;
      const nextRoles: Record<string, SpoolRole> = { ...pendingRoles };
      for (const u of list) {
        if (u.status === "pending" && !nextRoles[u.id]) nextRoles[u.id] = "operator";
      }
      pendingRoles = nextRoles;
    } catch (e) {
      failWith("Team", e);
    }
  }

  async function loadAccounting() {
    if (!isSpooler || authRequired) return;
    acctLoading = true;
    try {
      report = await spoolerGetAccounting();
    } catch (e) {
      failWith("Accounting", e);
    } finally {
      acctLoading = false;
    }
  }

  async function onPickAvatarFile(e: Event, target: "self" | "register" | "bootstrap") {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    errSummary = null;
    okMsg = null;
    try {
      const dataUrl = await processAvatarFile(file);
      if (target === "register") {
        regAvatar = dataUrl;
      } else if (target === "bootstrap") {
        bootAvatar = dataUrl;
      } else {
        busy = true;
        await spoolerUpdateAvatar(dataUrl);
        okMsg = t("account.avatar_updated");
        await onAuthChanged();
      }
    } catch (err) {
      failWith("Avatar", err);
    } finally {
      busy = false;
    }
  }

  function toggleEditProfile() {
    editProfileOpen = !editProfileOpen;
    if (editProfileOpen && authMe?.user) {
      changePassOpen = false;
      showSwitcher = false;
      editUser = authMe.user.username;
      editDisplay = authMe.user.display_name;
    }
  }

  function toggleChangePassword() {
    changePassOpen = !changePassOpen;
    if (changePassOpen) {
      editProfileOpen = false;
      showSwitcher = false;
      curPass = "";
      nextPass = "";
      confirmPass = "";
    }
  }

  async function handleSaveProfile(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    errSummary = null;
    okMsg = null;
    try {
      await spoolerUpdateProfile({
        username: editUser.trim(),
        displayName: editDisplay.trim(),
      });
      editProfileOpen = false;
      okMsg = t("account.profile_updated");
      await onAuthChanged();
    } catch (err) {
      failWith("Profile", err);
    } finally {
      busy = false;
    }
  }

  async function handleChangePassword(e: SubmitEvent) {
    e.preventDefault();
    errSummary = null;
    okMsg = null;
    if (nextPass !== confirmPass) {
      errSummary = t("account.password_mismatch");
      return;
    }
    busy = true;
    try {
      await spoolerChangePassword({
        currentPassword: curPass,
        newPassword: nextPass,
      });
      curPass = "";
      nextPass = "";
      confirmPass = "";
      changePassOpen = false;
      okMsg = t("account.password_updated");
    } catch (err) {
      failWith("Password", err);
    } finally {
      busy = false;
    }
  }

  async function handleAdminResetPass(u: SpoolUserDto) {
    busy = true;
    errSummary = null;
    tempPassCopied = false;
    try {
      const pass = await spoolerResetUserPassword(u.id);
      generatedTempPass = { user: u.username, pass };
    } catch (err) {
      failWith("Team", err);
    } finally {
      busy = false;
    }
  }

  async function handleCopyTempPass() {
    if (!generatedTempPass) return;
    try {
      await navigator.clipboard.writeText(generatedTempPass.pass);
      tempPassCopied = true;
    } catch {
      // ignore
    }
  }

  async function handleRemoveMyAvatar() {
    busy = true;
    errSummary = null;
    try {
      await spoolerUpdateAvatar(null);
      okMsg = t("account.avatar_updated");
      await onAuthChanged();
    } catch (err) {
      failWith("Avatar", err);
    } finally {
      busy = false;
    }
  }

  async function handleLogin(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    errSummary = null;
    okMsg = null;
    try {
      const res = await spoolerAuthLogin({
        urlOverride: spoolerCfg?.url ?? null,
        username: loginUser,
        password: loginPass,
      });
      loginPass = "";
      showSwitcher = false;
      okMsg = t("account.login_ok", { name: res.user.display_name || res.user.username });
      await onAuthChanged();
    } catch (err) {
      failWith("Auth", err);
    } finally {
      busy = false;
    }
  }

  async function handleRegister(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    errSummary = null;
    okMsg = null;
    try {
      const created = await spoolerAuthRegister({
        urlOverride: spoolerCfg?.url ?? null,
        username: regUser,
        displayName: regDisplay,
        password: regPass,
        avatarDataUrl: regAvatar,
      });
      regUser = "";
      regDisplay = "";
      regPass = "";
      regAvatar = null;
      okMsg = t("account.register_pending_ok", { user: created.username });
      authSubTab = "login";
    } catch (err) {
      failWith("Auth", err);
    } finally {
      busy = false;
    }
  }

  async function handleBootstrap(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    errSummary = null;
    okMsg = null;
    try {
      const res = await spoolerAuthBootstrap({
        urlOverride: spoolerCfg?.url ?? null,
        username: bootUser,
        displayName: bootDisplay,
        password: bootPass,
        avatarDataUrl: bootAvatar,
      });
      bootPass = "";
      okMsg = t("account.login_ok", { name: res.user.display_name || res.user.username });
      await onAuthChanged();
      await loadUsers();
    } catch (err) {
      failWith("Auth", err);
    } finally {
      busy = false;
    }
  }

  async function handleLogout() {
    busy = true;
    errSummary = null;
    okMsg = null;
    try {
      await spoolerAuthLogout();
      showSwitcher = true;
      okMsg = t("account.logged_out");
      await onAuthChanged();
    } catch (err) {
      failWith("Auth", err);
    } finally {
      busy = false;
    }
  }

  async function handleCreateUser(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    errSummary = null;
    okMsg = null;
    try {
      await spoolerCreateUser({
        username: newUser,
        displayName: newDisplay,
        password: newPass,
        role: newRole,
      });
      newUser = "";
      newDisplay = "";
      newPass = "";
      await loadUsers();
    } catch (err) {
      failWith("Team", err);
    } finally {
      busy = false;
    }
  }

  async function handleApprove(u: SpoolUserDto) {
    busy = true;
    errSummary = null;
    okMsg = null;
    try {
      const role = pendingRoles[u.id] ?? "operator";
      await spoolerApproveUser(u.id, role);
      okMsg = t("account.approved_ok", { user: u.username });
      await loadUsers();
    } catch (err) {
      failWith("Team", err);
    } finally {
      busy = false;
    }
  }

  async function handleRoleChange(u: SpoolUserDto, nextRole: SpoolRole) {
    busy = true;
    errSummary = null;
    okMsg = null;
    try {
      await spoolerUpdateUserRole(u.id, nextRole);
      okMsg = t("account.role_updated", { user: u.username });
      await loadUsers();
      await onAuthChanged();
    } catch (err) {
      failWith("Team", err);
      await loadUsers();
    } finally {
      busy = false;
    }
  }

  async function handleDeleteUser(u: SpoolUserDto) {
    busy = true;
    errSummary = null;
    try {
      await spoolerDeleteUser(u.id);
      await loadUsers();
    } catch (err) {
      failWith("Team", err);
    } finally {
      busy = false;
    }
  }

  async function handleRotateKey(u: SpoolUserDto) {
    busy = true;
    errSummary = null;
    keyCopied = false;
    try {
      const key = await spoolerRotateApiKey(u.id);
      generatedKey = { user: u.username, key };
      await loadUsers();
    } catch (err) {
      failWith("Team", err);
    } finally {
      busy = false;
    }
  }

  async function handleCopyKey() {
    if (!generatedKey) return;
    try {
      await navigator.clipboard.writeText(generatedKey.key);
      keyCopied = true;
    } catch {
      // ignore
    }
  }

  async function handleExportCsv() {
    busy = true;
    errSummary = null;
    okMsg = null;
    try {
      const saved = await spoolerExportAccountingCsv();
      if (saved) okMsg = t("account.acct_exported", { path: saved });
    } catch (err) {
      failWith("Accounting", err);
    } finally {
      busy = false;
    }
  }

  async function copyErrDetail(id: string, text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copiedErrId = id;
      setTimeout(() => {
        if (copiedErrId === id) copiedErrId = null;
      }, 1800);
    } catch {
      // ignore
    }
  }

  function switchTab(next: AccountModalTab) {
    tab = next;
    errSummary = null;
    okMsg = null;
    if (next === "users") loadUsers();
    if (next === "accounting") loadAccounting();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") onClose();
  }

  onMount(() => {
    tab = initialTab;
    showSwitcher = initialSwitchAccount || authRequired;
    if (tab === "users") loadUsers();
    if (tab === "accounting") loadAccounting();
  });

  // riferimento innocuo a humanizeError per tenere l'import allineato
  void humanizeError;
</script>

<svelte:window onkeydown={handleKeydown} />

<div class="modal-backdrop-layer">
  <button type="button" class="modal-scrim" aria-label={t("common.close")} onclick={onClose}></button>

  <div class="acct-dialog" role="dialog" aria-modal="true" aria-label={t("account.modal_title")}>
    <header class="dlg-head">
      <div class="dlg-title-group">
        <span class="dlg-cmyk" aria-hidden="true">
          <i class="c"></i><i class="m"></i><i class="y"></i><i class="k"></i>
        </span>
        <strong>{t("account.modal_title")}</strong>
      </div>
      <button type="button" class="dlg-close-btn" aria-label={t("common.close")} onclick={onClose}>
        ✕
      </button>
    </header>

    <div class="dlg-tabs" role="tablist">
      <button
        type="button"
        role="tab"
        aria-selected={tab === "profile"}
        class={["dlg-tab", { active: tab === "profile" }]}
        onclick={() => switchTab("profile")}
      >
        {t("account.tab_profile")}
      </button>
      {#if isSpooler && isAdmin}
        <button
          type="button"
          role="tab"
          aria-selected={tab === "users"}
          class={["dlg-tab", { active: tab === "users" }]}
          onclick={() => switchTab("users")}
        >
          {t("account.tab_users")}
          {#if pendingUsers.length > 0}
            <span class="tab-badge warn mono">{pendingUsers.length}</span>
          {/if}
        </button>
      {/if}
      {#if isSpooler && authMe && !authRequired}
        <button
          type="button"
          role="tab"
          aria-selected={tab === "accounting"}
          class={["dlg-tab", { active: tab === "accounting" }]}
          onclick={() => switchTab("accounting")}
        >
          {t("account.tab_accounting")}
        </button>
      {/if}
      <button
        type="button"
        role="tab"
        aria-selected={tab === "errors"}
        class={["dlg-tab", { active: tab === "errors" }]}
        onclick={() => switchTab("errors")}
      >
        {t("account.tab_errors")}
        {#if errorLog.length > 0}
          <span class="tab-badge err mono">{errorLog.length}</span>
        {/if}
      </button>
    </div>

    {#if errSummary}
      <div class="dlg-banner err">
        <span>{errSummary}</span>
        {#if tab !== "errors"}
          <button type="button" class="banner-link" onclick={() => switchTab("errors")}>
            {t("errors.details_btn")}
          </button>
        {/if}
      </div>
    {/if}
    {#if okMsg}
      <div class="dlg-banner ok">{okMsg}</div>
    {/if}

    <div class="dlg-body">
      {#if tab === "errors"}
        <div class="acct-head-bar">
          <span class="sec-kicker">{t("account.tab_errors")} ({errorLog.length})</span>
          {#if errorLog.length > 0}
            <button type="button" class="btn secondary sm" onclick={clearErrorLog}>
              {t("errors.clear_log")}
            </button>
          {/if}
        </div>

        {#if errorLog.length === 0}
          <div class="empty-block">
            <p>{t("errors.log_empty")}</p>
          </div>
        {:else}
          <div class="err-list">
            {#each errorLog as item (item.id)}
              <article class="err-card">
                <div class="err-card-top">
                  <span class="err-src mono">{item.source}</span>
                  <span class="mono muted small">{fmtDate(item.timestamp)}</span>
                </div>
                <div class="err-summary">{item.summary}</div>
                <details class="err-tech">
                  <summary>{t("errors.technical_details")}</summary>
                  <pre class="mono">{item.detail}</pre>
                  <button
                    type="button"
                    class="btn secondary sm"
                    onclick={() => copyErrDetail(item.id, item.detail)}
                  >
                    {copiedErrId === item.id ? t("errors.copied") : t("errors.copy_detail")}
                  </button>
                </details>
              </article>
            {/each}
          </div>
        {/if}
      {:else if !isSpooler}
        <div class="empty-block">
          <p>{t("account.standalone_notice")}</p>
          <button
            type="button"
            class="btn primary sm"
            onclick={() => {
              onClose();
              onGoSettings();
            }}
          >
            {t("account.go_spooler_settings")}
          </button>
        </div>
      {:else if tab === "profile"}
        {#if authMe && !authRequired}
          <div class="profile-hero">
            <div class="hero-avatar-wrap">
              <button
                type="button"
                class={["hero-avatar-btn", { editable: canEditMyAvatar }]}
                disabled={!canEditMyAvatar || busy}
                title={canEditMyAvatar ? t("account.avatar_change") : undefined}
                onclick={() => avatarInputEl?.click()}
              >
                {#if authMe.user.avatar_data_url}
                  <img src={authMe.user.avatar_data_url} alt="" class="hero-avatar-img" />
                {:else}
                  <span class="hero-avatar-init">
                    {initialsFor(authMe.user.display_name || authMe.user.username)}
                  </span>
                {/if}
                {#if canEditMyAvatar}
                  <span class="avatar-edit-overlay">{t("account.avatar_change")}</span>
                {/if}
              </button>
              <input
                bind:this={avatarInputEl}
                type="file"
                accept="image/png,image/jpeg,image/webp"
                class="sr-input"
                onchange={(e) => onPickAvatarFile(e, "self")}
              />
            </div>

            <div class="hero-identity">
              <h2>{authMe.user.display_name}</h2>
              <div class="hero-sub mono">
                @{authMe.user.username} · {roleLabel(authMe.user.role)}
              </div>
              <div class="hero-server mono muted">{spoolerCfg?.url}</div>

              <div class="hero-actions">
                {#if canEditMyAvatar}
                  <button type="button" class="btn secondary sm" disabled={busy} onclick={toggleEditProfile}>
                    {t("account.edit_profile_btn")}
                  </button>
                  <button type="button" class="btn secondary sm" disabled={busy} onclick={toggleChangePassword}>
                    {t("account.change_pass_btn")}
                  </button>
                {/if}
                {#if authMode === "multiuser"}
                  <button
                    type="button"
                    class="btn secondary sm"
                    disabled={busy}
                    onclick={() => {
                      showSwitcher = !showSwitcher;
                      if (showSwitcher) {
                        editProfileOpen = false;
                        changePassOpen = false;
                      }
                    }}
                  >
                    {showSwitcher ? t("account.switch_account_cancel") : t("account.switch_account")}
                  </button>
                  <button type="button" class="btn secondary sm" disabled={busy} onclick={handleLogout}>
                    {t("account.sign_out")}
                  </button>
                {/if}
                {#if canEditMyAvatar && authMe.user.avatar_data_url}
                  <button type="button" class="link-btn small" disabled={busy} onclick={handleRemoveMyAvatar}>
                    {t("account.avatar_remove")}
                  </button>
                {/if}
              </div>
            </div>
          </div>

          {#if canEditMyAvatar && editProfileOpen}
            <form class="auth-sheet" onsubmit={handleSaveProfile}>
              <div class="sec-kicker">{t("account.edit_profile_title")}</div>
              <div class="grid-2">
                <label class="f-field">
                  <span>{t("account.display_name")}</span>
                  <input type="text" required bind:value={editDisplay} />
                </label>
                <label class="f-field">
                  <span>{t("account.username")}</span>
                  <input type="text" required bind:value={editUser} />
                </label>
              </div>
              <div class="form-end">
                <button type="submit" class="btn primary sm" disabled={busy}>
                  {t("account.edit_profile_save")}
                </button>
              </div>
            </form>
          {/if}

          {#if canEditMyAvatar && changePassOpen}
            <form class="auth-sheet" onsubmit={handleChangePassword}>
              <div class="sec-kicker">{t("account.change_pass_title")}</div>
              <div class="grid-2">
                <label class="f-field span-2">
                  <span>{t("account.current_password")}</span>
                  <input type="password" required autocomplete="current-password" bind:value={curPass} />
                </label>
                <label class="f-field">
                  <span>{t("account.new_password")}</span>
                  <input type="password" minlength="6" required autocomplete="new-password" bind:value={nextPass} />
                </label>
                <label class="f-field">
                  <span>{t("account.confirm_password")}</span>
                  <input type="password" minlength="6" required autocomplete="new-password" bind:value={confirmPass} />
                </label>
              </div>
              <div class="form-end">
                <button type="submit" class="btn primary sm" disabled={busy}>
                  {t("account.change_pass_save")}
                </button>
              </div>
            </form>
          {/if}
        {/if}

        {#if authMode === "open" && !authRequired}
          <form class="auth-sheet" onsubmit={handleBootstrap}>
            <div class="sec-kicker">{t("account.bootstrap_title")}</div>
            <p class="muted small no-m">{t("account.bootstrap_desc")}</p>

            <div class="avatar-picker-row">
              <div class="mini-avatar">
                {#if bootAvatar}
                  <img src={bootAvatar} alt="" class="hero-avatar-img" />
                {:else}
                  <span>{initialsFor(bootDisplay || bootUser || "AD")}</span>
                {/if}
              </div>
              <label class="btn secondary sm file-btn">
                <span>{t("account.avatar_pick")}</span>
                <input
                  type="file"
                  accept="image/png,image/jpeg,image/webp"
                  class="sr-input"
                  onchange={(e) => onPickAvatarFile(e, "bootstrap")}
                />
              </label>
              {#if bootAvatar}
                <button type="button" class="link-btn small" onclick={() => (bootAvatar = null)}>
                  {t("account.avatar_remove")}
                </button>
              {/if}
            </div>

            <div class="grid-2">
              <label class="f-field">
                <span>{t("account.username")}</span>
                <input type="text" required bind:value={bootUser} />
              </label>
              <label class="f-field">
                <span>{t("account.display_name")}</span>
                <input type="text" bind:value={bootDisplay} />
              </label>
              <label class="f-field span-2">
                <span>{t("account.password")}</span>
                <input type="password" minlength="6" required bind:value={bootPass} />
              </label>
            </div>
            <div class="form-end">
              <button type="submit" class="btn primary sm" disabled={busy}>
                {t("account.bootstrap_btn")}
              </button>
            </div>
          </form>
        {:else if authRequired || showSwitcher}
          <div class="auth-sheet">
            <div class="seg-pills" role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected={authSubTab === "login"}
                class={["seg-pill", { active: authSubTab === "login" }]}
                onclick={() => (authSubTab = "login")}
              >
                {t("account.auth_tab_login")}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={authSubTab === "register"}
                class={["seg-pill", { active: authSubTab === "register" }]}
                onclick={() => (authSubTab = "register")}
              >
                {t("account.register_tab")}
              </button>
            </div>

            {#if authSubTab === "login"}
              <form class="inner-form" onsubmit={handleLogin}>
                <div class="sec-kicker">{t("account.login_title")}</div>
                <div class="grid-2">
                  <label class="f-field">
                    <span>{t("account.username")}</span>
                    <input type="text" required autocomplete="username" bind:value={loginUser} />
                  </label>
                  <label class="f-field">
                    <span>{t("account.password")}</span>
                    <input type="password" required autocomplete="current-password" bind:value={loginPass} />
                  </label>
                </div>
                <div class="form-end">
                  <button type="submit" class="btn primary sm" disabled={busy}>
                    {t("account.login_btn")}
                  </button>
                </div>
                <details class="forgot-box">
                  <summary>{t("account.forgot_password_q")}</summary>
                  <p class="muted small">{t("account.forgot_password_body")}</p>
                  <code class="mono cli-hint">keyplate-spooler --data-dir /var/lib/keyplate-spooler --reset-password admin --new-password NuovaPass123</code>
                </details>
              </form>
            {:else}
              <form class="inner-form" onsubmit={handleRegister}>
                <div class="sec-kicker">{t("account.register_title")}</div>
                <p class="muted small no-m">{t("account.register_desc")}</p>

                <div class="avatar-picker-row">
                  <div class="mini-avatar">
                    {#if regAvatar}
                      <img src={regAvatar} alt="" class="hero-avatar-img" />
                    {:else}
                      <span>{initialsFor(regDisplay || regUser || "?")}</span>
                    {/if}
                  </div>
                  <label class="btn secondary sm file-btn">
                    <span>{t("account.avatar_pick")}</span>
                    <input
                      type="file"
                      accept="image/png,image/jpeg,image/webp"
                      class="sr-input"
                      onchange={(e) => onPickAvatarFile(e, "register")}
                    />
                  </label>
                  {#if regAvatar}
                    <button type="button" class="link-btn small" onclick={() => (regAvatar = null)}>
                      {t("account.avatar_remove")}
                    </button>
                  {/if}
                </div>

                <div class="grid-2">
                  <label class="f-field">
                    <span>{t("account.username")}</span>
                    <input type="text" required bind:value={regUser} />
                  </label>
                  <label class="f-field">
                    <span>{t("account.display_name")}</span>
                    <input type="text" bind:value={regDisplay} />
                  </label>
                  <label class="f-field span-2">
                    <span>{t("account.password")}</span>
                    <input type="password" minlength="6" required bind:value={regPass} />
                  </label>
                </div>
                <div class="form-end">
                  <button type="submit" class="btn primary sm" disabled={busy}>
                    {t("account.register_btn")}
                  </button>
                </div>
              </form>
            {/if}
          </div>
        {/if}
      {:else if tab === "users"}
        {#if generatedKey}
          <div class="key-box">
            <div class="small">{t("account.users_key_generated", { user: generatedKey.user })}</div>
            <div class="key-row">
              <code class="mono">{generatedKey.key}</code>
              <button type="button" class="btn secondary sm" onclick={handleCopyKey}>
                {keyCopied ? t("account.users_key_copied") : t("common.copy")}
              </button>
            </div>
          </div>
        {/if}

        {#if generatedTempPass}
          <div class="key-box temp-pass-box">
            <div class="small">{t("account.reset_pass_generated", { user: generatedTempPass.user })}</div>
            <div class="key-row">
              <code class="mono">{generatedTempPass.pass}</code>
              <button type="button" class="btn secondary sm" onclick={handleCopyTempPass}>
                {tempPassCopied ? t("account.users_key_copied") : t("common.copy")}
              </button>
            </div>
          </div>
        {/if}

        {#if pendingUsers.length > 0}
          <div class="pending-block">
            <div class="sec-kicker warn-kicker">{t("account.pending_title", { count: pendingUsers.length })}</div>
            <div class="user-list">
              {#each pendingUsers as u (u.id)}
                <div class="user-row pending-row">
                  <div class="user-lead">
                    <div class="mini-avatar sm">
                      {#if u.avatar_data_url}
                        <img src={u.avatar_data_url} alt="" class="hero-avatar-img" />
                      {:else}
                        <span>{initialsFor(u.display_name || u.username)}</span>
                      {/if}
                    </div>
                    <div class="user-info">
                      <strong>{u.display_name}</strong>
                      <span class="mono muted small">@{u.username} · {t("account.pending_badge")}</span>
                    </div>
                  </div>
                  <div class="user-actions">
                    <select
                      class="role-select"
                      aria-label={t("account.role")}
                      value={pendingRoles[u.id] ?? "operator"}
                      onchange={(e) => {
                        pendingRoles = {
                          ...pendingRoles,
                          [u.id]: e.currentTarget.value as SpoolRole,
                        };
                      }}
                    >
                      <option value="admin">{t("account.role_admin")}</option>
                      <option value="operator">{t("account.role_operator")}</option>
                      <option value="submitter">{t("account.role_submitter")}</option>
                      <option value="viewer">{t("account.role_viewer")}</option>
                    </select>
                    <button type="button" class="btn primary sm" disabled={busy} onclick={() => handleApprove(u)}>
                      {t("account.approve_btn")}
                    </button>
                    <button type="button" class="link-btn err-link" disabled={busy} onclick={() => handleDeleteUser(u)}>
                      {t("account.reject_btn")}
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          </div>
        {/if}

        <div class="list-block">
          <div class="sec-kicker">{t("account.users_list_title", { count: activeUsers.length })}</div>
          {#if activeUsers.length === 0}
            <p class="muted small">{t("account.users_empty")}</p>
          {:else}
            <div class="user-list">
              {#each activeUsers as u (u.id)}
                <div class="user-row">
                  <div class="user-lead">
                    <div class="mini-avatar sm">
                      {#if u.avatar_data_url}
                        <img src={u.avatar_data_url} alt="" class="hero-avatar-img" />
                      {:else}
                        <span>{initialsFor(u.display_name || u.username)}</span>
                      {/if}
                    </div>
                    <div class="user-info">
                      <strong>{u.display_name}</strong>
                      <span class="mono muted small">@{u.username}</span>
                    </div>
                  </div>
                  <div class="user-actions">
                    <select
                      class="role-select"
                      aria-label={t("account.role")}
                      disabled={busy}
                      value={u.role}
                      onchange={(e) => handleRoleChange(u, e.currentTarget.value as SpoolRole)}
                    >
                      <option value="admin">{t("account.role_admin")}</option>
                      <option value="operator">{t("account.role_operator")}</option>
                      <option value="submitter">{t("account.role_submitter")}</option>
                      <option value="viewer">{t("account.role_viewer")}</option>
                    </select>
                    <button type="button" class="btn secondary sm" disabled={busy} onclick={() => handleAdminResetPass(u)}>
                      {t("account.reset_pass_btn")}
                    </button>
                    <button type="button" class="btn secondary sm" disabled={busy} onclick={() => handleRotateKey(u)}>
                      {t("account.users_rotate_key")}
                    </button>
                    <button type="button" class="link-btn err-link" disabled={busy} onclick={() => handleDeleteUser(u)}>
                      {t("common.delete")}
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>

        <form class="pane-form" onsubmit={handleCreateUser}>
          <div class="sec-kicker">{t("account.users_create_title")}</div>
          <div class="grid-2">
            <label class="f-field">
              <span>{t("account.username")}</span>
              <input type="text" required bind:value={newUser} />
            </label>
            <label class="f-field">
              <span>{t("account.display_name")}</span>
              <input type="text" bind:value={newDisplay} />
            </label>
            <label class="f-field">
              <span>{t("account.password")}</span>
              <input type="password" minlength="6" required bind:value={newPass} />
            </label>
            <label class="f-field">
              <span>{t("account.role")}</span>
              <select bind:value={newRole}>
                <option value="admin">{t("account.role_admin")}</option>
                <option value="operator">{t("account.role_operator")}</option>
                <option value="submitter">{t("account.role_submitter")}</option>
                <option value="viewer">{t("account.role_viewer")}</option>
              </select>
            </label>
          </div>
          <div class="form-end">
            <button type="submit" class="btn primary sm" disabled={busy}>
              {t("account.users_create_btn")}
            </button>
          </div>
        </form>
      {:else}
        <div class="acct-head-bar">
          <button type="button" class="btn secondary sm" disabled={acctLoading} onclick={loadAccounting}>
            {t("common.refresh")}
          </button>
          <button type="button" class="btn primary sm" disabled={busy || !report} onclick={handleExportCsv}>
            {t("account.acct_export_csv")}
          </button>
        </div>

        {#if report}
          <div class="kpi-grid">
            <div class="kpi-box">
              <span class="sec-kicker">{t("account.acct_total_jobs")}</span>
              <strong class="mono">{report.total_jobs}</strong>
            </div>
            <div class="kpi-box">
              <span class="sec-kicker">{t("account.acct_color_pages")}</span>
              <strong class="mono">{report.color_pages}</strong>
            </div>
            <div class="kpi-box">
              <span class="sec-kicker">{t("account.acct_mono_pages")}</span>
              <strong class="mono">{report.mono_pages}</strong>
            </div>
            <div class="kpi-box">
              <span class="sec-kicker">{t("account.acct_total_copies")}</span>
              <strong class="mono">{report.total_copies}</strong>
            </div>
          </div>

          {#if report.entries.length === 0}
            <p class="muted small">{t("account.acct_empty")}</p>
          {:else}
            <div class="acct-table-wrap">
              <table class="acct-table">
                <thead>
                  <tr>
                    <th>{t("settings.system.col_date")}</th>
                    <th>{t("account.acct_col_user")}</th>
                    <th>{t("settings.system.col_doc")}</th>
                    <th>{t("account.acct_col_project")}</th>
                    <th>{t("account.acct_col_mode")}</th>
                    <th>{t("dashboard.col_copies")}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each report.entries.slice(0, 50) as row (row.id)}
                    <tr>
                      <td class="mono muted nowrap">{fmtDate(row.timestamp)}</td>
                      <td class="mono nowrap">{row.username}</td>
                      <td class="doc-td" title={row.file_name}>{row.file_name}</td>
                      <td class="mono muted">{row.project_tag ?? "—"}</td>
                      <td>
                        <span class={["mode-tag", row.color_mode === "mono" ? "mono-m" : "color-m"]}>
                          {row.color_mode === "mono" ? t("account.acct_mode_mono") : t("account.acct_mode_color")}
                        </span>
                      </td>
                      <td class="mono">{row.copies}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        {/if}
      {/if}
    </div>
  </div>
</div>

<style>
  .modal-backdrop-layer {
    position: fixed;
    inset: 0;
    z-index: 8500;
    display: grid;
    place-items: center;
    padding: 18px;
  }

  .modal-scrim {
    position: fixed;
    inset: 0;
    border: 0;
    background: rgba(15, 16, 18, 0.42);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
    cursor: default;
  }

  .acct-dialog {
    position: relative;
    z-index: 1;
    width: min(740px, 100%);
    max-height: min(88vh, 780px);
    background: rgba(255, 255, 255, 0.93);
    backdrop-filter: blur(26px) saturate(160%);
    -webkit-backdrop-filter: blur(26px) saturate(160%);
    border: 1px solid rgba(24, 24, 27, 0.12);
    border-radius: 16px;
    box-shadow:
      0 30px 76px -16px rgba(15, 23, 42, 0.34),
      0 6px 20px -6px rgba(15, 23, 42, 0.12),
      inset 0 1px 0 rgba(255, 255, 255, 0.8);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    animation: dlg-in 0.2s cubic-bezier(0.22, 1, 0.36, 1);
  }

  @keyframes dlg-in {
    from { opacity: 0; transform: translateY(8px) scale(0.985); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }

  .dlg-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 18px;
    background: rgba(250, 249, 246, 0.72);
    border-bottom: 1px solid rgba(24, 24, 27, 0.08);
  }

  .dlg-title-group {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 0.92rem;
  }

  .dlg-cmyk { display: inline-flex; gap: 2.5px; }
  .dlg-cmyk i { width: 4px; height: 14px; border-radius: 2px; }
  .dlg-cmyk .c { background: #00a8e8; }
  .dlg-cmyk .m { background: #e6007e; }
  .dlg-cmyk .y { background: #f7dc00; }
  .dlg-cmyk .k { background: #152033; }

  .dlg-close-btn {
    appearance: none;
    border: 1px solid rgba(24, 24, 27, 0.1);
    background: rgba(255, 255, 255, 0.7);
    color: var(--muted);
    width: 30px;
    height: 30px;
    border-radius: 8px;
    cursor: pointer;
    font-size: 0.82rem;
    display: grid;
    place-items: center;
  }
  .dlg-close-btn:hover { background: #ffffff; color: var(--text); }

  .dlg-tabs {
    display: flex;
    gap: 4px;
    padding: 0 16px;
    border-bottom: 1px solid rgba(24, 24, 27, 0.08);
    background: rgba(255, 255, 255, 0.6);
    overflow-x: auto;
  }

  .dlg-tab {
    appearance: none;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
    padding: 10px 10px;
    cursor: pointer;
    white-space: nowrap;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .dlg-tab.active {
    color: var(--ink);
    border-bottom-color: var(--ink);
  }

  .tab-badge {
    font-size: 0.64rem;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 999px;
  }
  .tab-badge.warn { background: #fffbeb; color: #92400e; border: 1px solid #fde68a; }
  .tab-badge.err { background: #fef2f2; color: #991b1b; border: 1px solid #fecaca; }

  .dlg-banner {
    padding: 9px 18px;
    font-size: 0.78rem;
    border-bottom: 1px solid rgba(24, 24, 27, 0.08);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .dlg-banner.ok { background: rgba(240, 253, 244, 0.9); color: #166534; }
  .dlg-banner.err { background: rgba(254, 242, 242, 0.92); color: #991b1b; }

  .banner-link {
    appearance: none;
    border: 1px solid rgba(153, 27, 27, 0.25);
    background: #ffffff;
    color: #991b1b;
    border-radius: 6px;
    padding: 3px 8px;
    font-size: 0.72rem;
    font-weight: 600;
    cursor: pointer;
    flex-shrink: 0;
  }

  .dlg-body {
    padding: 18px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .profile-hero {
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 18px;
    border-radius: 14px;
    background: linear-gradient(135deg, rgba(245, 244, 240, 0.9) 0%, rgba(255, 255, 255, 0.85) 100%);
    border: 1px solid rgba(24, 24, 27, 0.09);
    box-shadow: 0 8px 24px -14px rgba(15, 23, 42, 0.14);
  }

  .hero-avatar-wrap { flex-shrink: 0; }

  .hero-avatar-btn {
    position: relative;
    width: 72px;
    height: 72px;
    border-radius: 50%;
    padding: 0;
    border: 2px solid #ffffff;
    background: linear-gradient(135deg, #272930 0%, #151618 100%);
    color: #fafaf9;
    display: grid;
    place-items: center;
    overflow: hidden;
    box-shadow: 0 8px 20px -6px rgba(15, 23, 42, 0.28);
  }
  .hero-avatar-btn.editable { cursor: pointer; }
  .hero-avatar-img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .hero-avatar-init { font-size: 1.4rem; font-weight: 700; letter-spacing: 0.02em; }

  .avatar-edit-overlay {
    position: absolute;
    inset: 0;
    background: rgba(15, 16, 18, 0.58);
    color: #ffffff;
    font-size: 0.65rem;
    font-weight: 600;
    display: grid;
    place-items: center;
    text-align: center;
    padding: 4px;
    opacity: 0;
    transition: opacity 0.16s ease;
  }
  .hero-avatar-btn.editable:hover .avatar-edit-overlay { opacity: 1; }

  .hero-identity {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .hero-identity h2 { margin: 0; font-size: 1.08rem; letter-spacing: -0.02em; }
  .hero-sub { font-size: 0.76rem; color: var(--text); font-weight: 600; }
  .hero-server { font-size: 0.7rem; }

  .hero-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 8px;
  }

  .auth-sheet,
  .pane-form,
  .list-block,
  .pending-block {
    border: 1px solid rgba(24, 24, 27, 0.09);
    border-radius: 12px;
    background: rgba(250, 249, 246, 0.75);
    padding: 15px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .pending-block {
    border-color: #fde68a;
    background: rgba(255, 251, 235, 0.85);
  }
  .warn-kicker { color: #92400e !important; }

  .seg-pills {
    display: inline-grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    background: rgba(24, 24, 27, 0.06);
    padding: 3px;
    border-radius: 9px;
    gap: 3px;
    align-self: flex-start;
  }
  .seg-pill {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 0.76rem;
    font-weight: 600;
    padding: 6px 14px;
    border-radius: 7px;
    cursor: pointer;
    transition: background 0.14s ease, color 0.14s ease, box-shadow 0.14s ease;
  }
  .seg-pill.active {
    background: #ffffff;
    color: var(--ink);
    box-shadow: 0 2px 6px rgba(15, 23, 42, 0.08);
  }

  .inner-form { display: flex; flex-direction: column; gap: 10px; }

  .avatar-picker-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .mini-avatar {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: linear-gradient(135deg, #272930 0%, #151618 100%);
    color: #fafaf9;
    display: grid;
    place-items: center;
    font-size: 0.78rem;
    font-weight: 700;
    overflow: hidden;
    flex-shrink: 0;
  }
  .mini-avatar.sm { width: 32px; height: 32px; font-size: 0.7rem; }

  .file-btn { display: inline-flex; align-items: center; cursor: pointer; }
  .sr-input { display: none; }

  .sec-kicker {
    font-size: 0.67rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .grid-2 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .span-2 { grid-column: 1 / -1; }

  .f-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .f-field span { font-size: 0.73rem; color: var(--muted); font-weight: 500; }
  .f-field input,
  .f-field select,
  .role-select {
    width: 100%;
    border: 1px solid rgba(24, 24, 27, 0.16);
    border-radius: 8px;
    padding: 7px 10px;
    font-size: 0.82rem;
    background: #ffffff;
    color: var(--text);
  }
  .role-select { width: auto; padding: 4px 8px; font-size: 0.75rem; }

  .form-end { display: flex; justify-content: flex-end; }
  .no-m { margin: 0; }

  .empty-block {
    text-align: center;
    padding: 24px 12px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    font-size: 0.84rem;
    color: var(--muted);
  }

  .key-box {
    border: 1px solid #bbf7d0;
    background: #f0fdf4;
    border-radius: 10px;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .key-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .key-row code {
    flex: 1;
    word-break: break-all;
    font-size: 0.76rem;
    background: #ffffff;
    border: 1px solid #bbf7d0;
    border-radius: 6px;
    padding: 5px 8px;
  }

  .user-list { display: flex; flex-direction: column; gap: 7px; }
  .user-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 9px 11px;
    border: 1px solid rgba(24, 24, 27, 0.08);
    border-radius: 10px;
    background: #ffffff;
  }
  .user-lead { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .user-info { display: flex; flex-direction: column; gap: 1px; font-size: 0.82rem; }
  .user-actions { display: inline-flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .err-link { color: var(--err); }
  .temp-pass-box { border-color: #fde68a; background: #fffbeb; }
  .temp-pass-box code { border-color: #fde68a; }
  .forgot-box {
    border-top: 1px solid rgba(24, 24, 27, 0.08);
    padding-top: 8px;
    font-size: 0.75rem;
  }
  .forgot-box summary { color: var(--muted); font-weight: 600; cursor: pointer; }
  .forgot-box p { margin: 6px 0; line-height: 1.42; }
  .cli-hint {
    display: block;
    font-size: 0.69rem;
    padding: 6px 8px;
    border-radius: 6px;
    background: #ffffff;
    border: 1px solid var(--border);
    word-break: break-all;
  }

  .acct-head-bar { display: flex; justify-content: space-between; align-items: center; gap: 8px; }

  .kpi-grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; }
  .kpi-box {
    border: 1px solid rgba(24, 24, 27, 0.08);
    border-radius: 10px;
    background: rgba(250, 249, 246, 0.8);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .kpi-box strong { font-size: 1.15rem; }

  .acct-table-wrap { border: 1px solid var(--border); border-radius: 10px; overflow: auto; max-height: 280px; }
  .acct-table { width: 100%; border-collapse: collapse; font-size: 0.76rem; }
  .acct-table th, .acct-table td { text-align: left; padding: 7px 10px; border-bottom: 1px solid var(--border); }
  .acct-table th { background: var(--surface-alt); font-size: 0.66rem; text-transform: uppercase; letter-spacing: 0.05em; color: var(--muted); white-space: nowrap; }
  .doc-td { max-width: 180px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
  .nowrap { white-space: nowrap; }

  .mode-tag { font-size: 0.68rem; font-weight: 700; padding: 2px 6px; border-radius: 4px; }
  .mode-tag.color-m { background: #e0f2fe; color: #0369a1; }
  .mode-tag.mono-m { background: #f4f4f5; color: #3f3f46; }

  .err-list { display: flex; flex-direction: column; gap: 8px; }
  .err-card {
    border: 1px solid rgba(24, 24, 27, 0.1);
    border-radius: 10px;
    background: #ffffff;
    padding: 11px 13px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .err-card-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .err-src {
    font-size: 0.66rem;
    font-weight: 700;
    text-transform: uppercase;
    padding: 1px 6px;
    border-radius: 4px;
    background: #fef2f2;
    color: #991b1b;
  }
  .err-summary { font-size: 0.82rem; font-weight: 600; color: var(--text); }
  .err-tech summary { font-size: 0.73rem; color: var(--muted); cursor: pointer; }
  .err-tech pre {
    margin: 7px 0;
    padding: 8px 10px;
    border-radius: 7px;
    background: var(--surface-alt);
    border: 1px solid var(--border);
    font-size: 0.71rem;
    white-space: pre-wrap;
    word-break: break-word;
    color: var(--text);
  }

  @media (max-width: 640px) {
    .modal-backdrop-layer { padding: 0; align-items: end; }
    .acct-dialog { width: 100%; max-height: 92vh; border-radius: 18px 18px 0 0; border-bottom: 0; }
    .profile-hero { flex-direction: column; text-align: center; }
    .hero-identity { align-items: center; }
    .hero-actions { justify-content: center; }
    .grid-2, .kpi-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }

  @media (max-width: 440px) {
    .grid-2 { grid-template-columns: 1fr; }
  }
</style>