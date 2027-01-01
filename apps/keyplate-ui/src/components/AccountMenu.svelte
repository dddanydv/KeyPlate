<script lang="ts">
  import {
    availableLocales,
    getLocale,
    setLocalePreference,
    t,
  } from "../lib/i18n.svelte";
  import {
    getExperienceLevel,
    setExperienceLevel,
  } from "../lib/experienceProfile.svelte";
  import type { SpoolAuthMeDto, SpoolerConfigDto, SpoolRole } from "../lib/spoolerApi";

  export type AccountModalTab = "profile" | "users" | "accounting" | "errors";

  let {
    spoolerCfg,
    authMe,
    authRequired = false,
    errorCount = 0,
    compact = false,
    onOpenModal,
    onOpenWizard,
    onOpenTour,
    onLogout,
  }: {
    spoolerCfg: SpoolerConfigDto | null;
    authMe: SpoolAuthMeDto | null;
    authRequired?: boolean;
    errorCount?: number;
    compact?: boolean;
    onOpenModal: (tab: AccountModalTab, switchAccount?: boolean) => void;
    onOpenWizard: () => void;
    onOpenTour?: () => void;
    onLogout: () => void;
  } = $props();

  let open = $state(false);
  let menuEl = $state<HTMLDivElement | null>(null);
  const locales = availableLocales();

  const isSpooler = $derived(Boolean(spoolerCfg?.enabled));
  const user = $derived(authMe?.user ?? null);
  const isAdmin = $derived(user?.role === "admin");
  const avatarUrl = $derived(user?.avatar_data_url ?? null);
  const isSignedSession = $derived(
    authMe?.auth_mode === "multiuser" &&
      (user?.auth_via === "session" || user?.auth_via === "api_key")
  );

  const labelName = $derived.by(() => {
    if (!isSpooler) return t("account.local_user");
    if (authRequired) return t("account.signed_out");
    return user?.display_name || user?.username || t("mode.spooler");
  });

  const initials = $derived.by(() => {
    const raw = (user?.display_name || user?.username || "").trim();
    if (!raw || !isSpooler || authRequired) return "";
    const parts = raw.split(/\s+/).filter(Boolean);
    if (parts.length >= 2) return (parts[0][0] + parts[1][0]).toUpperCase();
    return raw.slice(0, 2).toUpperCase();
  });

  const badgeTone = $derived.by((): "standalone" | "ok" | "warn" => {
    if (!isSpooler) return "standalone";
    if (authRequired || !authMe) return "warn";
    return "ok";
  });

  function roleLabel(role: SpoolRole | undefined): string {
    switch (role) {
      case "admin": return t("account.role_admin");
      case "operator": return t("account.role_operator");
      case "submitter": return t("account.role_submitter");
      case "viewer": return t("account.role_viewer");
      default: return isSpooler ? t("mode.spooler_offline") : t("mode.standalone");
    }
  }

  function handleWindowClick(e: MouseEvent) {
    if (open && menuEl && !menuEl.contains(e.target as Node)) open = false;
  }

  function handleKeydown(e: KeyboardEvent) {
    if (open && e.key === "Escape") open = false;
  }

  function triggerModal(tab: AccountModalTab, switchAccount = false) {
    open = false;
    onOpenModal(tab, switchAccount);
  }
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleKeydown} />

<div class={["acct-wrap", { compact }]} bind:this={menuEl}>
  <button
    type="button"
    class={["acct-trigger", { open, compact }]}
    aria-label={t("account.menu_aria")}
    aria-expanded={open}
    aria-haspopup="menu"
    onclick={(e) => {
      e.stopPropagation();
      open = !open;
    }}
  >
    <span class={["acct-avatar", { hasPhoto: Boolean(avatarUrl), monogram: !avatarUrl && Boolean(initials) }]} aria-hidden="true">
      {#if avatarUrl}
        <img src={avatarUrl} alt="" class="acct-avatar-img" />
      {:else if initials}
        <span class="acct-initials">{initials}</span>
      {:else}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round">
          <circle cx="12" cy="8.5" r="3.6" />
          <path d="M5.2 19.4a6.8 6.8 0 0 1 13.6 0" />
        </svg>
      {/if}
      <i class={["acct-dot", badgeTone]}></i>
    </span>

    {#if !compact}
      <span class="acct-meta">
        <span class="acct-name">{labelName}</span>
        <span class="acct-role mono">
          {#if !isSpooler}
            {t("mode.standalone")}
          {:else if authRequired}
            {t("account.mode_multiuser")}
          {:else}
            {roleLabel(user?.role)}
          {/if}
        </span>
      </span>
      <svg class={["acct-chev", { rotated: open }]} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true">
        <path d="M4.5 6.5 8 10l3.5-3.5" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    {/if}
  </button>

  {#if open}
    <div class={["acct-popover", { "mobile-fixed": compact }]} role="menu">
      <div class="acct-hero">
        <button
          type="button"
          class="acct-hero-avatar"
          title={t("account.open_account")}
          onclick={() => triggerModal("profile", false)}
        >
          {#if avatarUrl}
            <img src={avatarUrl} alt="" class="acct-avatar-img" />
          {:else if initials}
            <span class="acct-hero-initials">{initials}</span>
          {:else}
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
              <circle cx="12" cy="8.5" r="3.6" />
              <path d="M5.2 19.4a6.8 6.8 0 0 1 13.6 0" />
            </svg>
          {/if}
        </button>

        <div class="acct-hero-meta">
          <strong>{labelName}</strong>
          <span class="mono muted">
            {#if !isSpooler}
              {t("mode.standalone")}
            {:else if authRequired}
              {t("account.signed_out")}
            {:else if user}
              @{user.username}
            {/if}
          </span>
          {#if isSpooler && user && !authRequired}
            <span class="acct-role-pill">{roleLabel(user.role)}</span>
          {/if}
        </div>
      </div>

      <div class="acct-pop-list">
        <button type="button" class="acct-item" role="menuitem" onclick={() => triggerModal("profile", false)}>
          <span class="item-left">
            <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
              <circle cx="10" cy="7" r="3" />
              <path d="M4.5 16.2a5.5 5.5 0 0 1 11 0" stroke-linecap="round" />
            </svg>
            <span>{t("account.open_account")}</span>
          </span>
        </button>

        {#if isSpooler}
          <button type="button" class="acct-item" role="menuitem" onclick={() => triggerModal("profile", true)}>
            <span class="item-left">
              <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
                <path d="M4 7h11m-2.5-2.5L15 7l-2.5 2.5M16 13H5m2.5-2.5L5 13l2.5 2.5" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
              <span>{t("account.switch_account")}</span>
            </span>
          </button>
        {/if}

        {#if isSpooler && isAdmin}
          <button type="button" class="acct-item" role="menuitem" onclick={() => triggerModal("users")}>
            <span class="item-left">
              <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
                <circle cx="7.5" cy="7.2" r="2.6" />
                <path d="M3 15.8a4.5 4.5 0 0 1 9 0" stroke-linecap="round" />
                <circle cx="13.8" cy="8.2" r="2" />
                <path d="M13 15.5a3.5 3.5 0 0 1 4.2-2.2" stroke-linecap="round" />
              </svg>
              <span>{t("account.open_users")}</span>
            </span>
          </button>
        {/if}

        {#if isSpooler && authMe && !authRequired}
          <button type="button" class="acct-item" role="menuitem" onclick={() => triggerModal("accounting")}>
            <span class="item-left">
              <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
                <path d="M4 15.5h12M6 12.5v-3M10 12.5v-7M14 12.5v-5" stroke-linecap="round" />
              </svg>
              <span>{t("account.open_accounting")}</span>
            </span>
          </button>
        {/if}

        <button type="button" class="acct-item" role="menuitem" onclick={() => triggerModal("errors")}>
          <span class="item-left">
            <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
              <circle cx="10" cy="10" r="7" />
              <path d="M10 6.7v3.8M10 13.4h.01" stroke-linecap="round" />
            </svg>
            <span>{t("account.open_errors")}</span>
          </span>
          {#if errorCount > 0}
            <span class="err-count mono">{errorCount}</span>
          {/if}
        </button>

        {#if onOpenTour}
          <button
            type="button"
            class="acct-item"
            role="menuitem"
            onclick={() => {
              open = false;
              onOpenTour();
            }}
          >
            <span class="item-left">
              <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
                <circle cx="10" cy="10" r="7" />
                <path d="m12.8 7.2-1.7 4.2-4.2 1.7 1.7-4.2 4.2-1.7Z" stroke-linejoin="round" />
              </svg>
              <span>{t("account.open_tour")}</span>
            </span>
          </button>
        {/if}

        <button
          type="button"
          class="acct-item"
          role="menuitem"
          onclick={() => {
            open = false;
            onOpenWizard();
          }}
        >
          <span class="item-left">
            <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
              <circle cx="10" cy="10" r="6.5" />
              <path d="M10 3.5v2.2M10 14.3v2.2M3.5 10h2.2M14.3 10h2.2" stroke-linecap="round" />
            </svg>
            <span>{t("account.open_wizard")}</span>
          </span>
        </button>
      </div>

      <div class="acct-lang-bar">
        <span class="acct-lang-label">{t("experience.menu_label")}</span>
        <div class="acct-lang-pills">
          <button
            type="button"
            class={["lang-pill", { active: getExperienceLevel() === "basic" }]}
            onclick={() => setExperienceLevel("basic", true)}
          >
            {t("experience.basic_short")}
          </button>
          <button
            type="button"
            class={["lang-pill", { active: getExperienceLevel() === "expert" }]}
            onclick={() => setExperienceLevel("expert", true)}
          >
            {t("experience.expert_short")}
          </button>
        </div>
      </div>

      <div class="acct-lang-bar">
        <span class="acct-lang-label">{t("account.quick_language")}</span>
        <div class="acct-lang-pills">
          {#each locales as loc (loc.code)}
            <button
              type="button"
              class={["lang-pill mono", { active: getLocale() === loc.code }]}
              onclick={() => setLocalePreference(loc.code)}
            >
              {loc.code.toUpperCase()}
            </button>
          {/each}
        </div>
      </div>

      {#if isSignedSession}
        <div class="acct-pop-foot">
          <button
            type="button"
            class="acct-item danger"
            role="menuitem"
            onclick={() => {
              open = false;
              onLogout();
            }}
          >
            <span class="item-left">
              <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
                <path d="M12.5 5.5v-1a1.5 1.5 0 0 0-1.5-1.5H5.5A1.5 1.5 0 0 0 4 4.5v11A1.5 1.5 0 0 0 5.5 17H11a1.5 1.5 0 0 0 1.5-1.5v-1M9 10h7.5m-2.5-2.5L16.5 10 14 12.5" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
              <span>{t("account.sign_out")}</span>
            </span>
          </button>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .acct-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .acct-trigger {
    appearance: none;
    border: 1px solid rgba(24, 24, 27, 0.12);
    background: rgba(255, 255, 255, 0.85);
    backdrop-filter: blur(10px);
    color: var(--text);
    border-radius: 999px;
    padding: 3px 10px 3px 4px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    box-shadow: 0 1px 3px rgba(15, 23, 42, 0.05);
    transition: border-color 0.16s ease, background 0.16s ease, box-shadow 0.16s ease;
    -webkit-tap-highlight-color: transparent;
  }

  .acct-trigger:hover,
  .acct-trigger.open {
    border-color: rgba(24, 24, 27, 0.28);
    background: #ffffff;
    box-shadow: 0 4px 12px rgba(15, 23, 42, 0.09);
  }

  .acct-trigger.compact {
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(255, 255, 255, 0.07);
    color: #f4f4f5;
    padding: 3px;
    width: 34px;
    height: 34px;
    justify-content: center;
    box-shadow: none;
  }

  .acct-avatar {
    position: relative;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--surface-alt);
    border: 1px solid rgba(24, 24, 27, 0.1);
    display: grid;
    place-items: center;
    color: var(--ink);
    flex-shrink: 0;
  }

  .acct-avatar.monogram {
    background: linear-gradient(135deg, #272930 0%, #151618 100%);
    color: #fafaf9;
    border-color: transparent;
  }

  .acct-avatar.hasPhoto {
    border-color: rgba(24, 24, 27, 0.16);
    background: #ffffff;
  }

  .acct-avatar-img {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
    display: block;
  }

  .acct-initials {
    font-size: 0.68rem;
    font-weight: 700;
    letter-spacing: 0.02em;
  }

  .acct-trigger.compact .acct-avatar {
    width: 26px;
    height: 26px;
    border-color: transparent;
    background: transparent;
    color: #f4f4f5;
  }

  .acct-avatar svg {
    width: 15px;
    height: 15px;
  }

  .acct-dot {
    position: absolute;
    right: -1px;
    bottom: -1px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    border: 1.5px solid #ffffff;
    background: #64748b;
  }
  .acct-trigger.compact .acct-dot { border-color: var(--sidebar-bg); }
  .acct-dot.ok { background: #16a34a; }
  .acct-dot.warn { background: #d97706; }

  .acct-meta {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    line-height: 1.15;
    max-width: 138px;
  }

  .acct-name {
    font-size: 0.77rem;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }

  .acct-role {
    font-size: 0.65rem;
    color: var(--muted);
  }

  .acct-chev {
    width: 13px;
    height: 13px;
    color: var(--muted);
    flex-shrink: 0;
    transition: transform 0.18s ease;
  }
  .acct-chev.rotated { transform: rotate(180deg); }

  .acct-popover {
    position: absolute;
    top: calc(100% + 10px);
    right: 0;
    width: min(276px, calc(100vw - 24px));
    max-height: calc(100dvh - 82px);
    overflow-y: auto;
    background: rgba(255, 255, 255, 0.88);
    backdrop-filter: blur(22px) saturate(170%);
    -webkit-backdrop-filter: blur(22px) saturate(170%);
    color: var(--text);
    border: 1px solid rgba(24, 24, 27, 0.12);
    border-radius: 14px;
    box-shadow:
      0 22px 48px -12px rgba(15, 23, 42, 0.22),
      0 4px 14px -4px rgba(15, 23, 42, 0.08),
      inset 0 1px 0 rgba(255, 255, 255, 0.75);
    overflow: hidden;
    z-index: 1200;
    animation: pop-in 0.16s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .acct-popover.mobile-fixed {
    position: fixed;
    top: calc(58px + env(safe-area-inset-top, 0px));
    right: max(10px, env(safe-area-inset-right, 0px));
    z-index: 1500;
  }

  @keyframes pop-in {
    from { opacity: 0; transform: translateY(-5px) scale(0.98); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }

  .acct-hero {
    padding: 14px 14px 12px;
    background: linear-gradient(180deg, rgba(245, 244, 240, 0.75) 0%, rgba(255, 255, 255, 0.45) 100%);
    border-bottom: 1px solid rgba(24, 24, 27, 0.08);
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .acct-hero-avatar {
    appearance: none;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    padding: 0;
    border: 1.5px solid rgba(24, 24, 27, 0.12);
    background: linear-gradient(135deg, #272930 0%, #151618 100%);
    color: #fafaf9;
    display: grid;
    place-items: center;
    cursor: pointer;
    flex-shrink: 0;
    overflow: hidden;
    box-shadow: 0 4px 10px rgba(15, 23, 42, 0.14);
  }
  .acct-hero-avatar svg { width: 20px; height: 20px; }
  .acct-hero-initials { font-size: 0.92rem; font-weight: 700; }

  .acct-hero-meta {
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
  }
  .acct-hero-meta strong {
    font-size: 0.86rem;
    font-weight: 700;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .acct-hero-meta span { font-size: 0.7rem; }

  .acct-role-pill {
    margin-top: 2px;
    font-size: 0.64rem;
    font-weight: 700;
    padding: 1px 7px;
    border-radius: 999px;
    background: rgba(24, 24, 27, 0.07);
    color: var(--ink);
  }

  .acct-pop-list,
  .acct-pop-foot {
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .acct-pop-foot {
    border-top: 1px solid rgba(24, 24, 27, 0.08);
  }

  .acct-item {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--text);
    text-align: left;
    font-size: 0.8rem;
    font-weight: 500;
    padding: 8px 10px;
    border-radius: 9px;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    transition: background 0.14s ease;
  }

  .acct-item:hover {
    background: rgba(24, 24, 27, 0.06);
  }

  .item-left {
    display: inline-flex;
    align-items: center;
    gap: 9px;
  }
  .item-left svg {
    width: 15px;
    height: 15px;
    color: var(--muted);
    flex-shrink: 0;
  }
  .acct-item.danger { color: var(--err); font-weight: 600; }
  .acct-item.danger svg { color: var(--err); }

  .err-count {
    font-size: 0.66rem;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 999px;
    background: #fef2f2;
    color: #b91c1c;
    border: 1px solid #fecaca;
  }

  .acct-lang-bar {
    padding: 8px 12px;
    border-top: 1px solid rgba(24, 24, 27, 0.08);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .acct-lang-label {
    font-size: 0.71rem;
    font-weight: 600;
    color: var(--muted);
  }

  .acct-lang-pills {
    display: inline-flex;
    gap: 4px;
  }

  .lang-pill {
    appearance: none;
    border: 1px solid rgba(24, 24, 27, 0.14);
    background: rgba(255, 255, 255, 0.8);
    color: var(--text);
    font-size: 0.67rem;
    font-weight: 700;
    padding: 2px 7px;
    border-radius: 6px;
    cursor: pointer;
  }
  .lang-pill.active {
    background: var(--ink);
    border-color: var(--ink);
    color: #ffffff;
  }
</style>