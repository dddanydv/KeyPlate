use axum::http::{HeaderValue, header};
use axum::response::{Html, IntoResponse, Response};

const MOBILE_ICON_PNG: &[u8] = include_bytes!("../../../assets/keyplate-icon-mobile.png");

const MANIFEST_JSON: &str = r###"{
  "name": "Keyplate Studio",
  "short_name": "Keyplate",
  "description": "Job Center e coda prestampa LAN per Keyplate",
  "start_url": "/",
  "display": "standalone",
  "orientation": "any",
  "background_color": "#11141b",
  "theme_color": "#11141b",
  "icons": [
    {
      "src": "/icon-mobile.png",
      "sizes": "512x512",
      "type": "image/png",
      "purpose": "any maskable"
    }
  ],
  "share_target": {
    "action": "/share-target",
    "method": "POST",
    "enctype": "multipart/form-data",
    "params": {
      "title": "summary",
      "files": [
        {
          "name": "file",
          "accept": ["application/pdf", ".pdf", "image/*"]
        }
      ]
    }
  }
}"###;

const MOBILE_HTML: &str = r###"<!doctype html>
<html lang="it">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no, viewport-fit=cover" />
  <meta name="theme-color" content="#11141b" />
  <meta name="apple-mobile-web-app-capable" content="yes" />
  <meta name="apple-mobile-web-app-status-bar-style" content="black-translucent" />
  <meta name="apple-mobile-web-app-title" content="Keyplate" />
  <link rel="manifest" href="/manifest.webmanifest" />
  <link rel="apple-touch-icon" href="/icon-mobile.png" />
  <link rel="icon" type="image/png" href="/icon-mobile.png" />
  <title>Keyplate · Studio Prepress</title>
  <style>
    :root {
      --sidebar-bg: #11141b;
      --sidebar-border: #232836;
      --sidebar-ink: #f8fafc;
      --sidebar-muted: #94a3b8;
      --bg: #f4f3ef;
      --surface: #ffffff;
      --surface-alt: #f9f8f5;
      --border: #dfddd6;
      --border-strong: #cbc8be;
      --ink: #0f172a;
      --text: #1e293b;
      --muted: #64748b;
      --ok: #15803d;
      --ok-bg: #f0fdf4;
      --warn: #b45309;
      --warn-bg: #fffbeb;
      --info: #0369a1;
      --info-bg: #f0f9ff;
      --err: #b91c1c;
      --err-bg: #fef2f2;
      --mono: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
      --sans: -apple-system, BlinkMacSystemFont, "SF Pro Text", "Segoe UI", Roboto, sans-serif;
    }

    * {
      box-sizing: border-box;
      -webkit-tap-highlight-color: transparent;
    }

    html, body {
      margin: 0;
      padding: 0;
      height: 100%;
      background: var(--bg);
      color: var(--ink);
      font-family: var(--sans);
      overscroll-behavior-y: none;
      -webkit-font-smoothing: antialiased;
    }

    button, .nav-btn, .tab-btn, .chip, .filter-pill {
      user-select: none;
      -webkit-user-select: none;
    }

    .mono { font-family: var(--mono); }
    .hidden { display: none !important; }

    /* Shell desktop/iPad-first con sidebar scura come Keyplate Desktop */
    .shell {
      display: flex;
      min-height: 100dvh;
      width: 100%;
    }

    .sidebar {
      width: 248px;
      flex-shrink: 0;
      background: var(--sidebar-bg);
      color: var(--sidebar-ink);
      border-right: 1px solid var(--sidebar-border);
      display: flex;
      flex-direction: column;
      padding: calc(18px + env(safe-area-inset-top)) 14px calc(16px + env(safe-area-inset-bottom));
      position: sticky;
      top: 0;
      height: 100dvh;
    }

    .brand {
      display: flex;
      align-items: center;
      gap: 11px;
      padding: 4px 6px 18px;
      border-bottom: 1px solid var(--sidebar-border);
    }

    .brand img {
      width: 34px;
      height: 34px;
      border-radius: 8px;
      flex-shrink: 0;
    }

    .brand-name {
      display: block;
      font-weight: 700;
      font-size: 0.98rem;
      letter-spacing: -0.01em;
      line-height: 1.15;
    }

    .brand-sub {
      display: block;
      font-size: 0.66rem;
      font-weight: 700;
      letter-spacing: 0.08em;
      text-transform: uppercase;
      color: var(--sidebar-muted);
      margin-top: 2px;
    }

    .nav {
      display: flex;
      flex-direction: column;
      gap: 4px;
      margin-top: 16px;
      flex: 1;
    }

    .nav-btn {
      appearance: none;
      border: 0;
      background: transparent;
      color: var(--sidebar-muted);
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 10px 12px;
      border-radius: 8px;
      font-size: 0.88rem;
      font-weight: 600;
      cursor: pointer;
      text-align: left;
      transition: background 0.15s, color 0.15s;
    }

    .nav-btn svg { width: 17px; height: 17px; flex-shrink: 0; }

    .nav-btn:hover { background: rgba(255, 255, 255, 0.06); color: #ffffff; }

    .nav-btn.active {
      background: rgba(255, 255, 255, 0.13);
      color: #ffffff;
    }

    .nav-count {
      margin-left: auto;
      font-size: 0.72rem;
      font-family: var(--mono);
      padding: 2px 7px;
      border-radius: 999px;
      background: rgba(255, 255, 255, 0.1);
      color: #e2e8f0;
    }

    .sidebar-footer {
      border-top: 1px solid var(--sidebar-border);
      padding-top: 14px;
      display: flex;
      flex-direction: column;
      gap: 8px;
    }

    .conn-row {
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 2px 6px;
    }

    .dot {
      width: 9px;
      height: 9px;
      border-radius: 50%;
      background: #64748b;
      flex-shrink: 0;
    }
    .dot.ok { background: #22c55e; box-shadow: 0 0 0 3px rgba(34, 197, 94, 0.2); }
    .dot.err { background: #ef4444; box-shadow: 0 0 0 3px rgba(239, 68, 68, 0.2); }

    .conn-status { font-size: 0.82rem; font-weight: 600; color: #ffffff; }
    .conn-host { font-size: 0.72rem; color: var(--sidebar-muted); word-break: break-all; }
    .version { font-size: 0.7rem; color: #64748b; padding: 0 6px; }

    /* Header compatto solo su schermi stretti */
    .mobile-header {
      display: none;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      background: var(--sidebar-bg);
      color: var(--sidebar-ink);
      padding: calc(10px + env(safe-area-inset-top)) 14px 10px;
      border-bottom: 1px solid var(--sidebar-border);
      position: sticky;
      top: 0;
      z-index: 20;
    }

    .mobile-brand {
      display: flex;
      align-items: center;
      gap: 9px;
      min-width: 0;
    }
    .mobile-brand img { width: 26px; height: 26px; border-radius: 6px; }
    .mobile-brand strong { font-size: 0.94rem; }
    .mobile-brand span { color: var(--sidebar-muted); font-size: 0.84rem; }

    .mobile-pill {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      font-size: 0.72rem;
      font-weight: 600;
      color: #e2e8f0;
      background: rgba(255, 255, 255, 0.08);
      padding: 4px 9px;
      border-radius: 999px;
    }

    /* Area di lavoro principale */
    .workspace {
      flex: 1;
      min-width: 0;
      padding: calc(20px + env(safe-area-inset-top)) 24px 28px;
      display: flex;
      flex-direction: column;
      gap: 16px;
      max-width: 1120px;
      margin: 0 auto;
      width: 100%;
    }

    .page-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      flex-wrap: wrap;
    }

    .page-title {
      margin: 0;
      font-size: 1.25rem;
      font-weight: 700;
      letter-spacing: -0.02em;
    }

    .page-sub {
      margin: 2px 0 0;
      font-size: 0.82rem;
      color: var(--muted);
    }

    .head-actions {
      display: flex;
      align-items: center;
      gap: 8px;
      flex-wrap: wrap;
    }

    /* KPI Strip */
    .kpi-grid {
      display: grid;
      grid-template-columns: repeat(4, minmax(0, 1fr));
      gap: 10px;
    }

    .kpi {
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 12px 14px;
      display: flex;
      flex-direction: column;
      gap: 4px;
    }

    .kpi-label {
      font-size: 0.69rem;
      font-weight: 700;
      text-transform: uppercase;
      letter-spacing: 0.06em;
      color: var(--muted);
    }

    .kpi-val {
      font-size: 1.3rem;
      font-weight: 700;
      font-family: var(--mono);
      color: var(--ink);
    }
    .kpi-val.warn { color: var(--warn); }
    .kpi-val.ok { color: var(--ok); }
    .kpi-val.info { color: var(--info); }

    /* Card stile Studio */
    .card {
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 10px;
      overflow: hidden;
      display: flex;
      flex-direction: column;
    }

    .card-bar {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      flex-wrap: wrap;
      padding: 10px 14px;
      background: var(--surface-alt);
      border-bottom: 1px solid var(--border);
    }

    .sec-label {
      font-size: 0.72rem;
      font-weight: 700;
      text-transform: uppercase;
      letter-spacing: 0.06em;
      color: var(--muted);
    }

    .card-body {
      padding: 14px;
      display: flex;
      flex-direction: column;
      gap: 12px;
    }

    /* Segmented filter */
    .filters {
      display: flex;
      gap: 4px;
      flex-wrap: wrap;
    }

    .filter-pill {
      appearance: none;
      border: 1px solid transparent;
      background: transparent;
      color: var(--muted);
      border-radius: 7px;
      padding: 6px 10px;
      font-size: 0.78rem;
      font-weight: 600;
      cursor: pointer;
    }
    .filter-pill.active {
      background: var(--surface);
      border-color: var(--border-strong);
      color: var(--ink);
      box-shadow: 0 1px 2px rgba(15, 23, 42, 0.06);
    }

    /* Bottoni */
    .btn {
      appearance: none;
      border: 1px solid var(--border-strong);
      background: var(--surface);
      color: var(--ink);
      border-radius: 8px;
      padding: 8px 13px;
      min-height: 36px;
      font-size: 0.82rem;
      font-weight: 600;
      cursor: pointer;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 6px;
      transition: background 0.12s, opacity 0.12s;
    }
    .btn:active { transform: translateY(0.5px); }
    .btn.primary {
      background: var(--ink);
      border-color: var(--ink);
      color: #ffffff;
    }
    .btn.danger {
      color: var(--err);
      border-color: #fecaca;
      background: #fffafa;
    }
    .btn.sm {
      min-height: 32px;
      padding: 5px 10px;
      font-size: 0.77rem;
    }
    .btn:disabled { opacity: 0.45; cursor: not-allowed; }

    /* Lista Job */
    .job-list {
      display: flex;
      flex-direction: column;
    }

    .job-row {
      display: flex;
      flex-direction: column;
      gap: 8px;
      padding: 13px 14px;
      border-bottom: 1px solid var(--border);
    }
    .job-row:last-child { border-bottom: 0; }
    .job-row.selected { background: #f8fafc; }

    .job-main {
      display: flex;
      align-items: flex-start;
      gap: 10px;
    }

    .job-check {
      width: 18px;
      height: 18px;
      margin-top: 2px;
      accent-color: var(--ink);
      flex-shrink: 0;
    }

    .job-info {
      flex: 1;
      min-width: 0;
    }

    .job-title-line {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      flex-wrap: wrap;
    }

    .job-name {
      font-weight: 700;
      font-size: 0.92rem;
      color: var(--ink);
      word-break: break-word;
    }

    .job-meta {
      font-size: 0.77rem;
      color: var(--muted);
      margin-top: 3px;
      display: flex;
      flex-wrap: wrap;
      gap: 5px;
      align-items: center;
    }

    .job-summary {
      font-size: 0.78rem;
      color: var(--text);
      margin-top: 4px;
    }

    .badge {
      font-size: 0.71rem;
      font-weight: 700;
      padding: 3px 9px;
      border-radius: 999px;
      border: 1px solid var(--border);
      white-space: nowrap;
    }
    .badge.hold { color: var(--warn); background: var(--warn-bg); border-color: #fde68a; }
    .badge.processed { color: var(--ok); background: var(--ok-bg); border-color: #bbf7d0; }
    .badge.queued, .badge.printing { color: var(--info); background: var(--info-bg); border-color: #bae6fd; }
    .badge.printed { color: var(--muted); background: var(--surface-alt); }
    .badge.error { color: var(--err); background: var(--err-bg); border-color: #fecaca; }

    .progress-wrap {
      display: flex;
      flex-direction: column;
      gap: 4px;
    }
    .progress-track {
      height: 7px;
      border-radius: 999px;
      background: var(--border);
      overflow: hidden;
    }
    .progress-fill {
      height: 100%;
      background: var(--ink);
      transition: width 0.25s ease;
    }
    .progress-meta {
      display: flex;
      justify-content: space-between;
      font-size: 0.72rem;
      color: var(--muted);
      font-family: var(--mono);
    }

    .job-actions {
      display: flex;
      gap: 7px;
      flex-wrap: wrap;
      padding-left: 28px;
    }

    .job-err {
      margin-left: 28px;
      font-size: 0.78rem;
      color: var(--err);
      background: var(--err-bg);
      border: 1px solid #fecaca;
      border-radius: 7px;
      padding: 6px 10px;
    }

    /* Dropzone & Form */
    .drop-zone {
      width: 100%;
      border: 2px dashed var(--border-strong);
      border-radius: 10px;
      background: var(--surface-alt);
      padding: 28px 16px;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 8px;
      cursor: pointer;
      color: var(--ink);
      text-align: center;
      transition: border-color 0.15s, background 0.15s;
    }
    .drop-zone:hover, .drop-zone.active {
      border-color: var(--ink);
      background: #efede6;
    }
    .drop-zone svg { width: 28px; height: 28px; color: var(--muted); }
    .drop-zone strong { font-size: 0.96rem; }
    .drop-zone span { font-size: 0.8rem; color: var(--muted); }

    .form-grid {
      display: grid;
      grid-template-columns: 1fr 120px;
      gap: 12px;
    }

    .field {
      display: flex;
      flex-direction: column;
      gap: 5px;
      font-size: 0.76rem;
      font-weight: 600;
      color: var(--muted);
    }

    /* 16px obbligatorio per evitare auto-zoom su Safari iPadOS/iOS */
    input[type="text"], input[type="number"], input[type="password"] {
      width: 100%;
      padding: 9px 11px;
      border-radius: 8px;
      border: 1px solid var(--border-strong);
      background: var(--surface);
      color: var(--ink);
      font-size: 16px;
      font-family: var(--sans);
    }

    .chips {
      display: flex;
      gap: 6px;
      flex-wrap: wrap;
    }

    .chip {
      appearance: none;
      border: 1px solid var(--border-strong);
      background: var(--surface-alt);
      color: var(--text);
      border-radius: 999px;
      padding: 5px 11px;
      font-size: 0.76rem;
      font-weight: 600;
      cursor: pointer;
    }
    .chip:active { background: var(--border); }

    .steps {
      margin: 0;
      padding-left: 18px;
      display: flex;
      flex-direction: column;
      gap: 7px;
      font-size: 0.85rem;
      line-height: 1.45;
      color: var(--text);
    }

    .code-copy-row {
      display: flex;
      gap: 8px;
      align-items: center;
      background: var(--surface-alt);
      border: 1px solid var(--border);
      border-radius: 8px;
      padding: 8px 10px;
    }
    .code-copy-row code {
      flex: 1;
      font-family: var(--mono);
      font-size: 0.78rem;
      word-break: break-all;
      color: var(--ink);
    }

    .empty-box {
      padding: 34px 16px;
      text-align: center;
      color: var(--muted);
      font-size: 0.86rem;
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 10px;
    }

    /* Barra batch flottante */
    .batch-bar {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      flex-wrap: wrap;
      padding: 10px 14px;
      background: var(--ink);
      color: #ffffff;
      border-radius: 10px;
    }
    .batch-bar span { font-size: 0.84rem; font-weight: 600; }

    /* Bottom Tab Bar per smartphone / verticale */
    .bottom-nav {
      display: none;
      position: fixed;
      left: 0;
      right: 0;
      bottom: 0;
      z-index: 30;
      background: rgba(255, 255, 255, 0.96);
      backdrop-filter: blur(12px);
      -webkit-backdrop-filter: blur(12px);
      border-top: 1px solid var(--border);
      padding: 6px 8px calc(6px + env(safe-area-inset-bottom));
      grid-template-columns: repeat(3, 1fr);
      gap: 4px;
    }

    .tab-btn {
      appearance: none;
      border: 0;
      background: transparent;
      color: var(--muted);
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 3px;
      padding: 6px 4px;
      border-radius: 8px;
      font-size: 0.7rem;
      font-weight: 600;
      cursor: pointer;
    }
    .tab-btn svg { width: 20px; height: 20px; }
    .tab-btn.active { color: var(--ink); }

    /* Drag & Drop overlay full-screen (iPad Split View / Desktop) */
    .drop-overlay {
      position: fixed;
      inset: 0;
      z-index: 60;
      background: rgba(15, 23, 42, 0.52);
      backdrop-filter: blur(4px);
      -webkit-backdrop-filter: blur(4px);
      display: grid;
      place-items: center;
      padding: 24px;
      pointer-events: none;
    }
    .drop-overlay-box {
      background: var(--surface);
      border: 2px dashed var(--ink);
      border-radius: 14px;
      padding: 28px 34px;
      text-align: center;
      display: flex;
      flex-direction: column;
      gap: 6px;
      box-shadow: 0 16px 40px rgba(0, 0, 0, 0.22);
    }

    /* Toast */
    .toast {
      position: fixed;
      left: 50%;
      bottom: calc(22px + env(safe-area-inset-bottom));
      transform: translateX(-50%);
      z-index: 70;
      background: #0f172a;
      color: #ffffff;
      padding: 10px 16px;
      border-radius: 999px;
      font-size: 0.82rem;
      font-weight: 600;
      box-shadow: 0 10px 26px rgba(15, 23, 42, 0.28);
      max-width: calc(100vw - 32px);
      text-align: center;
    }
    .toast.err { background: #991b1b; }

    /* Modalità APK Android: nasconde l'header mobile duplicato */
    body.native-android .mobile-header { display: none !important; }

    @media (max-width: 819px) {
      .shell { flex-direction: column; }
      .sidebar { display: none; }
      .mobile-header { display: flex; }
      .bottom-nav { display: grid; }
      .workspace {
        padding: 14px 12px calc(82px + env(safe-area-inset-bottom));
      }
      .kpi-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
      .form-grid { grid-template-columns: 1fr; }
      .job-actions, .job-err { padding-left: 0; margin-left: 0; }
      .toast { bottom: calc(74px + env(safe-area-inset-bottom)); }
    }
  </style>
</head>
<body>
  <div class="shell">
    <!-- Sidebar Desktop / iPad Landscape -->
    <aside class="sidebar">
      <div class="brand">
        <img src="/icon-mobile.png" alt="Keyplate" />
        <div>
          <span class="brand-name">Keyplate</span>
          <span class="brand-sub">Studio Prepress</span>
        </div>
      </div>

      <nav class="nav" aria-label="Menu principale">
        <button type="button" class="nav-btn active" data-tab="jobs">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 9h10M7 13h10M7 17h6"/></svg>
          <span>Job Center</span>
          <span id="sideJobCount" class="nav-count">0</span>
        </button>
        <button type="button" class="nav-btn" data-tab="upload">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 16V4m0 0-4 4m4-4 4 4"/><path d="M4 16v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/></svg>
          <span>Invia File</span>
        </button>
        <button type="button" class="nav-btn" data-tab="setup">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z"/></svg>
          <span>Condividi &amp; Server</span>
        </button>
      </nav>

      <div class="sidebar-footer">
        <div class="conn-row">
          <span id="sideDot" class="dot"></span>
          <div>
            <div id="sideConnTxt" class="conn-status">Connessione…</div>
            <div id="sideHost" class="conn-host mono"></div>
          </div>
        </div>
        <div class="version mono">Keyplate v1.0 · Spooler LAN</div>
      </div>
    </aside>

    <!-- Header compatto Mobile / iPad Portrait -->
    <header class="mobile-header">
      <div class="mobile-brand">
        <img src="/icon-mobile.png" alt="" />
        <strong>Keyplate</strong>
        <span>/</span>
        <span id="mobTabTitle">Job Center</span>
      </div>
      <div class="mobile-pill">
        <span id="mobDot" class="dot"></span>
        <span id="mobConnTxt">…</span>
      </div>
    </header>

    <main class="workspace">
      <!-- Banner autenticazione (Multiutente o Token) -->
      <section id="authCard" class="card hidden">
        <div class="card-bar"><span class="sec-label">Accesso Spooler protetto</span></div>
        <div class="card-body">
          <div class="form-grid" style="grid-template-columns:1fr 1fr;">
            <label class="field">
              <span>Nome utente</span>
              <input id="loginUserAuth" type="text" autocomplete="username" placeholder="admin" />
            </label>
            <label class="field">
              <span>Password</span>
              <input id="loginPassAuth" type="password" autocomplete="current-password" placeholder="••••••••" />
            </label>
          </div>
          <div class="head-actions">
            <button id="loginBtnAuth" type="button" class="btn primary">Accedi</button>
          </div>
          <details style="margin-top:4px;">
            <summary style="font-size:0.76rem;color:#64748b;cursor:pointer;">Oppure usa un Token / API Key</summary>
            <div style="display:flex;flex-direction:column;gap:8px;margin-top:8px;">
              <input id="tokenInputAuth" type="password" placeholder="Inserisci token spooler…" />
              <div>
                <button id="saveTokenAuthBtn" type="button" class="btn">Salva token</button>
              </div>
            </div>
          </details>
        </div>
      </section>

      <!-- TAB 1: JOB CENTER -->
      <section id="view-jobs" class="tab-view" style="display:flex;flex-direction:column;gap:14px;">
        <div class="page-head">
          <div>
            <h1 class="page-title">Job Center</h1>
            <p class="page-sub">Coda condivisa LAN · sincronizzata in tempo reale con Windows, Mac e Fedora</p>
          </div>
          <div class="head-actions">
            <button id="quickUploadBtn" type="button" class="btn primary">+ Invia file</button>
            <button id="clearPrintedBtn" type="button" class="btn">Pulisci stampati</button>
            <button id="refreshBtn" type="button" class="btn">Aggiorna</button>
          </div>
        </div>

        <div class="kpi-grid">
          <div class="kpi">
            <span class="kpi-label">In attesa (Hold)</span>
            <span id="kpiHold" class="kpi-val warn">0</span>
          </div>
          <div class="kpi">
            <span class="kpi-label">Pronti (RIP)</span>
            <span id="kpiReady" class="kpi-val ok">0</span>
          </div>
          <div class="kpi">
            <span class="kpi-label">In coda / Stampa</span>
            <span id="kpiActive" class="kpi-val info">0</span>
          </div>
          <div class="kpi">
            <span class="kpi-label">Stampati</span>
            <span id="kpiPrinted" class="kpi-val">0</span>
          </div>
        </div>

        <div id="batchBar" class="batch-bar hidden">
          <span id="batchCountTxt">0 selezionati</span>
          <div class="head-actions">
            <button id="batchPrintBtn" type="button" class="btn sm" style="background:#ffffff;color:#0f172a;border-color:#ffffff;">Stampa selezionati</button>
            <button id="batchClearSelBtn" type="button" class="btn sm" style="background:transparent;color:#ffffff;border-color:rgba(255,255,255,0.35);">Deseleziona</button>
          </div>
        </div>

        <div class="card">
          <div class="card-bar">
            <div class="filters" role="tablist">
              <button type="button" class="filter-pill active" data-filter="all">Tutti</button>
              <button type="button" class="filter-pill" data-filter="hold">Da configurare</button>
              <button type="button" class="filter-pill" data-filter="ready">Pronti</button>
              <button type="button" class="filter-pill" data-filter="active">In coda</button>
              <button type="button" class="filter-pill" data-filter="printed">Stampati</button>
            </div>
            <span id="jobsCountLabel" class="sec-label mono">0 lavori</span>
          </div>
          <div id="jobsList" class="job-list">
            <div class="empty-box">Caricamento coda…</div>
          </div>
        </div>
      </section>

      <!-- TAB 2: INVIA FILE -->
      <section id="view-upload" class="tab-view hidden" style="display:flex;flex-direction:column;gap:14px;">
        <div class="page-head">
          <div>
            <h1 class="page-title">Invia in Coda (Hold)</h1>
            <p class="page-sub">Carica PDF o immagini da aprire subito in Prepress su Windows, Mac o Fedora</p>
          </div>
        </div>

        <div class="card">
          <div class="card-bar">
            <span class="sec-label">Documento sorgente</span>
            <span class="sec-label mono">PDF · PNG · JPG · TIFF · WebP</span>
          </div>
          <div class="card-body">
            <input id="fileInput" type="file" multiple accept=".pdf,image/*" class="hidden" />
            <button id="pickBtn" type="button" class="drop-zone">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M12 16V4m0 0-4 4m4-4 4 4"/><path d="M4 16v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/></svg>
              <strong>Tocca per scegliere PDF o Immagini</strong>
              <span>Su iPad puoi anche trascinare file da Split View (File, Foto, Adobe, ArtCraft)</span>
            </button>

            <div class="form-grid">
              <label class="field">
                <span>Carta / Nota prestampa (opzionale)</span>
                <input id="noteInput" type="text" placeholder="Es. Martellata 300g, Biglietti VDP…" />
              </label>
              <label class="field">
                <span>Copie</span>
                <input id="copiesInput" type="number" min="1" max="999" value="1" class="mono" />
              </label>
            </div>

            <div class="chips" aria-label="Note rapide">
              <button type="button" class="chip" data-note="A4 80g">A4 80g</button>
              <button type="button" class="chip" data-note="Patinata 170g">Patinata 170g</button>
              <button type="button" class="chip" data-note="Cartoncino 300g">Cartoncino 300g</button>
              <button type="button" class="chip" data-note="SRA3 · Biglietti">SRA3 · Biglietti</button>
              <button type="button" class="chip" data-note="Opuscolo F/R">Opuscolo F/R</button>
            </div>
          </div>
        </div>
      </section>

      <!-- TAB 3: CONDIVIDI & SERVER -->
      <section id="view-setup" class="tab-view hidden" style="display:flex;flex-direction:column;gap:14px;">
        <div class="page-head">
          <div>
            <h1 class="page-title">Condividi &amp; Server</h1>
            <p class="page-sub">Configurazione rapida per il menu Condividi su iPadOS e autenticazione Spooler</p>
          </div>
        </div>

        <div class="card">
          <div class="card-bar"><span class="sec-label">Condividi → Keyplate su iPadOS (non scade mai)</span></div>
          <div class="card-body">
            <div class="code-copy-row">
              <code id="uploadEndpointCode"></code>
              <button id="copyEndpointBtn" type="button" class="btn sm primary">Copia URL</button>
            </div>
            <ol class="steps">
              <li>Apri l'app <strong>Comandi Rapidi</strong> sull'iPad e crea un nuovo comando chiamato <strong>Invia a Keyplate</strong>.</li>
              <li>Tocca la <strong>i</strong> (dettagli) in alto e attiva <strong>Mostra nel foglio di condivisione</strong> (accetta <em>Immagini</em> e <em>File</em>).</li>
              <li>Aggiungi l'azione <strong>Ottieni contenuti di URL</strong>, incolla l'URL copiato qui sopra, imposta Metodo <strong>POST</strong> e Corpo della richiesta su <strong>Modulo</strong>.</li>
              <li>Aggiungi due campi al Modulo: <code>origin</code> (Testo = <code>iPadOS</code>) e <code>file</code> (File = <em>Input comando rapido</em>).</li>
              <li>Aggiungi l'azione <strong>Mostra notifica</strong> con testo <code>Inviato in Hold su Keyplate</code>. Da ora in poi da <em>File</em>, <em>Foto</em>, Adobe e ArtCraft ti basta fare <strong>Condividi → Invia a Keyplate</strong>.</li>
            </ol>
          </div>
        </div>

        <div class="card">
          <div class="card-bar"><span class="sec-label">Autenticazione Spooler (opzionale)</span></div>
          <div class="card-body">
            <label class="field">
              <span>Token X-Keyplate-Token (lascia vuoto se non impostato su Proxmox)</span>
              <input id="tokenInputSettings" type="password" placeholder="Nessun token impostato" />
            </label>
            <div class="head-actions">
              <button id="saveTokenSettingsBtn" type="button" class="btn primary">Salva token</button>
              <button id="clearTokenSettingsBtn" type="button" class="btn">Rimuovi token</button>
            </div>
          </div>
        </div>
      </section>
    </main>

    <!-- Bottom Tab Bar per smartphone / verticale -->
    <nav class="bottom-nav" aria-label="Navigazione mobile">
      <button type="button" class="tab-btn active" data-tab="jobs">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 9h10M7 13h10M7 17h6"/></svg>
        <span>Job Center</span>
      </button>
      <button type="button" class="tab-btn" data-tab="upload">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 16V4m0 0-4 4m4-4 4 4"/><path d="M4 16v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/></svg>
        <span>Invia File</span>
      </button>
      <button type="button" class="tab-btn" data-tab="setup">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z"/></svg>
        <span>Condividi</span>
      </button>
    </nav>
  </div>

  <div id="dropOverlay" class="drop-overlay hidden" aria-hidden="true">
    <div class="drop-overlay-box">
      <strong>Rilascia per inviare in Keyplate</strong>
      <span style="font-size:0.82rem;color:#64748b;">PDF, PNG, JPEG, TIFF, WebP · caricati in Hold</span>
    </div>
  </div>

  <div id="toast" class="toast hidden" role="status"></div>

  <script>
    const TOKEN_KEY = "keyplate_spooler_token";
    const $ = (id) => document.getElementById(id);

    const params = new URLSearchParams(location.search);
    if (params.get("native") === "android") {
      document.body.classList.add("native-android");
    }

    let currentTab = "jobs";
    let currentFilter = "all";
    let allJobs = [];
    const selectedIds = new Set();
    let toastTimer = null;

    $("sideHost").textContent = location.host;
    $("uploadEndpointCode").textContent = `${location.origin}/api/jobs/upload-multipart`;
    $("tokenInputSettings").value = localStorage.getItem(TOKEN_KEY) || "";

    function showToast(msg, isErr = false) {
      const t = $("toast");
      t.textContent = msg;
      t.className = "toast" + (isErr ? " err" : "");
      clearTimeout(toastTimer);
      toastTimer = setTimeout(() => t.classList.add("hidden"), 3200);
    }

    function authHeaders() {
      const tok = localStorage.getItem(TOKEN_KEY) || "";
      return tok ? { "X-Keyplate-Token": tok } : {};
    }

    function fmtSize(b) {
      if (!b) return "0 KB";
      if (b < 1024 * 1024) return Math.max(1, Math.round(b / 1024)) + " KB";
      return (b / (1024 * 1024)).toFixed(1) + " MB";
    }

    function fmtTime(ts) {
      if (!ts) return "";
      const d = new Date(ts * 1000);
      return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    }

    function statusMeta(st) {
      const s = String(st || "").toLowerCase();
      if (s === "hold") return { key: "hold", label: "In attesa (Hold)" };
      if (s === "processed") return { key: "processed", label: "Elaborato" };
      if (s === "queued") return { key: "queued", label: "In coda" };
      if (s === "printing") return { key: "printing", label: "In stampa…" };
      if (s === "printed") return { key: "printed", label: "Stampato" };
      if (s === "error") return { key: "error", label: "Errore" };
      return { key: s, label: st || "?" };
    }

    function setTab(tab) {
      currentTab = tab;
      document.querySelectorAll(".tab-view").forEach((el) => {
        el.classList.toggle("hidden", el.id !== `view-${tab}`);
      });
      document.querySelectorAll("[data-tab]").forEach((btn) => {
        btn.classList.toggle("active", btn.dataset.tab === tab);
      });
      const titles = { jobs: "Job Center", upload: "Invia File", setup: "Condividi & Server" };
      $("mobTabTitle").textContent = titles[tab] || "Keyplate";
    }

    document.querySelectorAll("[data-tab]").forEach((btn) => {
      btn.addEventListener("click", () => setTab(btn.dataset.tab));
    });

    document.querySelectorAll("[data-filter]").forEach((btn) => {
      btn.addEventListener("click", () => {
        currentFilter = btn.dataset.filter;
        document.querySelectorAll("[data-filter]").forEach((b) => {
          b.classList.toggle("active", b.dataset.filter === currentFilter);
        });
        renderJobs();
      });
    });

    document.querySelectorAll("[data-note]").forEach((btn) => {
      btn.addEventListener("click", () => {
        $("noteInput").value = btn.dataset.note;
      });
    });

    async function api(path, opts = {}) {
      const res = await fetch(path, {
        ...opts,
        headers: { ...authHeaders(), ...(opts.headers || {}) },
      });
      if (res.status === 401) {
        $("authCard").classList.remove("hidden");
        throw new Error("Token mancante o non valido");
      }
      if (!res.ok) {
        const txt = await res.text();
        throw new Error(txt || ("HTTP " + res.status));
      }
      if (res.status === 204) return null;
      return res.json();
    }

    function isPrintableNow(j) {
      const k = statusMeta(j.status).key;
      return j.has_payload && (k === "processed" || k === "printed" || k === "error");
    }

    function updateBatchBar() {
      const validIds = new Set(allJobs.filter(isPrintableNow).map((j) => j.id));
      for (const id of [...selectedIds]) {
        if (!validIds.has(id)) selectedIds.delete(id);
      }
      const n = selectedIds.size;
      $("batchBar").classList.toggle("hidden", n === 0);
      $("batchCountTxt").textContent = n === 1 ? "1 lavoro selezionato" : `${n} lavori selezionati`;
    }

    function renderJobs() {
      let cHold = 0, cReady = 0, cActive = 0, cPrinted = 0;
      for (const j of allJobs) {
        const k = statusMeta(j.status).key;
        if (k === "hold") cHold++;
        else if (k === "processed") cReady++;
        else if (k === "queued" || k === "printing") cActive++;
        else if (k === "printed") cPrinted++;
      }
      $("kpiHold").textContent = String(cHold);
      $("kpiReady").textContent = String(cReady);
      $("kpiActive").textContent = String(cActive);
      $("kpiPrinted").textContent = String(cPrinted);
      $("sideJobCount").textContent = String(allJobs.length);

      const filtered = allJobs.filter((j) => {
        const k = statusMeta(j.status).key;
        if (currentFilter === "hold") return k === "hold";
        if (currentFilter === "ready") return k === "processed";
        if (currentFilter === "active") return k === "queued" || k === "printing";
        if (currentFilter === "printed") return k === "printed";
        return true;
      });

      $("jobsCountLabel").textContent = filtered.length === 1 ? "1 lavoro" : `${filtered.length} lavori`;
      updateBatchBar();

      const box = $("jobsList");
      if (!filtered.length) {
        box.innerHTML = "";
        const empty = document.createElement("div");
        empty.className = "empty-box";
        empty.textContent = allJobs.length
          ? "Nessun lavoro corrisponde al filtro selezionato."
          : "La coda dello Spooler è vuota. Invia un PDF o un'immagine per iniziare.";
        box.append(empty);
        return;
      }

      box.innerHTML = "";
      for (const j of filtered) {
        const st = statusMeta(j.status);
        const printable = isPrintableNow(j);
        const row = document.createElement("div");
        row.className = "job-row" + (selectedIds.has(j.id) ? " selected" : "");

        const main = document.createElement("div");
        main.className = "job-main";

        if (printable) {
          const cb = document.createElement("input");
          cb.type = "checkbox";
          cb.className = "job-check";
          cb.checked = selectedIds.has(j.id);
          cb.onchange = () => {
            if (cb.checked) selectedIds.add(j.id);
            else selectedIds.delete(j.id);
            row.classList.toggle("selected", cb.checked);
            updateBatchBar();
          };
          main.append(cb);
        }

        const info = document.createElement("div");
        info.className = "job-info";

        const titleLine = document.createElement("div");
        titleLine.className = "job-title-line";

        const name = document.createElement("span");
        name.className = "job-name";
        name.textContent = j.file_name;

        const badge = document.createElement("span");
        badge.className = "badge " + st.key;
        badge.textContent = st.label;

        titleLine.append(name, badge);
        info.append(titleLine);

        const meta = document.createElement("div");
        meta.className = "job-meta mono";
        const parts = [j.origin || "LAN"];
        if (j.paper_label) parts.push(j.paper_label);
        if (j.copies > 1) parts.push(`${j.copies} copie`);
        parts.push(fmtSize(j.has_payload ? j.payload_bytes : j.source_bytes));
        const t = fmtTime(j.updated_at || j.created_at);
        if (t) parts.push(t);
        meta.textContent = parts.join(" · ");
        info.append(meta);

        if (j.summary) {
          const sum = document.createElement("div");
          sum.className = "job-summary";
          sum.textContent = j.summary;
          info.append(sum);
        }

        main.append(info);
        row.append(main);

        if (st.key === "printing" && j.payload_bytes > 0) {
          const pct = Math.min(100, Math.round((j.bytes_sent / j.payload_bytes) * 100));
          const pw = document.createElement("div");
          pw.className = "progress-wrap";
          pw.innerHTML = `<div class="progress-track"><div class="progress-fill" style="width:${pct}%"></div></div>
            <div class="progress-meta"><span>Invio TCP verso stampante…</span><span>${fmtSize(j.bytes_sent)} / ${fmtSize(j.payload_bytes)} (${pct}%)</span></div>`;
          row.append(pw);
        }

        if (j.last_error) {
          const err = document.createElement("div");
          err.className = "job-err";
          err.textContent = j.last_error;
          row.append(err);
        }

        const acts = document.createElement("div");
        acts.className = "job-actions";
        if (printable) {
          const b = document.createElement("button");
          b.type = "button";
          b.className = "btn primary sm";
          b.textContent = st.key === "printed" ? "Ristampa" : "Stampa ora";
          b.onclick = () => runJobAction(`/api/jobs/${j.id}/print`, "POST", "Inviato in coda di stampa");
          acts.append(b);
        }
        if (st.key === "queued") {
          const b = document.createElement("button");
          b.type = "button";
          b.className = "btn sm";
          b.textContent = "Metti in Hold";
          b.onclick = () => runJobAction(`/api/jobs/${j.id}/hold`, "POST", "Lavoro messo in pausa");
          acts.append(b);
        }
        if (j.has_source) {
          const dl = document.createElement("button");
          dl.type = "button";
          dl.className = "btn sm";
          dl.textContent = "Scarica";
          dl.onclick = () => downloadSource(j);
          acts.append(dl);
        }
        if (st.key !== "printing") {
          const del = document.createElement("button");
          del.type = "button";
          del.className = "btn danger sm";
          del.textContent = "Elimina";
          del.onclick = () => runJobAction(`/api/jobs/${j.id}`, "DELETE", "Lavoro eliminato");
          acts.append(del);
        }
        row.append(acts);
        box.append(row);
      }
    }

    async function downloadSource(job) {
      try {
        const res = await fetch(`/api/jobs/${job.id}/source`, { headers: authHeaders() });
        if (!res.ok) throw new Error("Download fallito (" + res.status + ")");
        const blob = await res.blob();
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = job.file_name || "documento";
        document.body.appendChild(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(url), 4000);
      } catch (e) {
        showToast(String(e.message || e), true);
      }
    }

    async function runJobAction(url, method, okMsg) {
      try {
        await api(url, { method });
        if (okMsg) showToast(okMsg);
        await refresh();
      } catch (e) {
        showToast(String(e.message || e), true);
      }
    }

    function setConnState(online) {
      const cls = "dot " + (online ? "ok" : "err");
      const txt = online ? "Connesso" : "Offline";
      $("sideDot").className = cls;
      $("mobDot").className = cls;
      $("sideConnTxt").textContent = txt;
      $("mobConnTxt").textContent = txt;
    }

    async function refresh() {
      try {
        allJobs = await api("/api/jobs");
        $("authCard").classList.add("hidden");
        setConnState(true);
        renderJobs();
      } catch {
        setConnState(false);
      }
    }

    function detectDeviceOrigin() {
      if (params.get("native") === "android") return "Android";
      const ua = navigator.userAgent || "";
      if (/iPad/i.test(ua) || (/Macintosh/i.test(ua) && navigator.maxTouchPoints > 1)) return "iPadOS";
      if (/Android/i.test(ua)) return "Android";
      if (/iPhone/i.test(ua)) return "iPhone";
      return "Web LAN";
    }

    async function uploadFiles(files) {
      if (!files || !files.length) return;
      showToast(`Caricamento di ${files.length} file…`);

      const fd = new FormData();
      fd.append("origin", detectDeviceOrigin());
      fd.append("paper_label", $("noteInput").value.trim());
      fd.append("copies", String(Math.max(1, Number($("copiesInput").value) || 1)));
      for (const f of files) {
        fd.append("file", f, f.name);
      }

      try {
        const created = await api("/api/jobs/upload-multipart", { method: "POST", body: fd });
        $("noteInput").value = "";
        $("fileInput").value = "";
        showToast(created.length === 1 ? "File inviato in Hold!" : `${created.length} file inviati in Hold!`);
        setTab("jobs");
        await refresh();
      } catch (e) {
        showToast("Errore upload: " + (e.message || e), true);
      }
    }

    $("pickBtn").onclick = () => $("fileInput").click();
    $("quickUploadBtn").onclick = () => setTab("upload");
    $("fileInput").onchange = (e) => uploadFiles(e.target.files);
    $("refreshBtn").onclick = () => { refresh(); showToast("Coda aggiornata"); };
    $("clearPrintedBtn").onclick = () => runJobAction("/api/jobs/clear-printed", "POST", "Lavori stampati rimossi");

    $("batchClearSelBtn").onclick = () => {
      selectedIds.clear();
      renderJobs();
    };

    $("batchPrintBtn").onclick = async () => {
      const ids = [...selectedIds];
      if (!ids.length) return;
      selectedIds.clear();
      let ok = 0;
      for (const id of ids) {
        try {
          await api(`/api/jobs/${id}/print`, { method: "POST" });
          ok++;
        } catch {}
      }
      showToast(`Accodati ${ok} lavori per la stampa`);
      await refresh();
    };

    $("copyEndpointBtn").onclick = async () => {
      const txt = $("uploadEndpointCode").textContent;
      try {
        await navigator.clipboard.writeText(txt);
        showToast("URL copiato negli appunti");
      } catch {
        showToast("Seleziona e copia l'URL manualmente", true);
      }
    };

    function saveToken(val) {
      const clean = val.trim();
      if (clean) localStorage.setItem(TOKEN_KEY, clean);
      else localStorage.removeItem(TOKEN_KEY);
      $("tokenInputSettings").value = clean;
      $("tokenInputAuth").value = clean;
      showToast(clean ? "Token salvato" : "Token rimosso");
      refresh();
    }

    $("saveTokenAuthBtn").onclick = () => saveToken($("tokenInputAuth").value);
    $("saveTokenSettingsBtn").onclick = () => saveToken($("tokenInputSettings").value);
    $("clearTokenSettingsBtn").onclick = () => saveToken("");

    // Drag & Drop globale (iPad Split View e desktop)
    let dragDepth = 0;
    window.addEventListener("dragenter", (e) => {
      if (e.dataTransfer && Array.from(e.dataTransfer.types).includes("Files")) {
        dragDepth++;
        $("dropOverlay").classList.remove("hidden");
      }
    });
    window.addEventListener("dragover", (e) => {
      if (e.dataTransfer && Array.from(e.dataTransfer.types).includes("Files")) {
        e.preventDefault();
      }
    });
    window.addEventListener("dragleave", () => {
      dragDepth = Math.max(0, dragDepth - 1);
      if (dragDepth === 0) $("dropOverlay").classList.add("hidden");
    });
    window.addEventListener("drop", (e) => {
      e.preventDefault();
      dragDepth = 0;
      $("dropOverlay").classList.add("hidden");
      if (e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files.length) {
        uploadFiles(e.dataTransfer.files);
      }
    });

    refresh();
    setInterval(refresh, 2500);
  </script>
</body>
</html>
"###;

pub async fn serve_index() -> Html<&'static str> {
    Html(MOBILE_HTML)
}

pub async fn serve_manifest() -> Response {
    let mut resp = MANIFEST_JSON.into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/manifest+json; charset=utf-8"),
    );
    resp
}

pub async fn serve_icon() -> Response {
    let mut resp = MOBILE_ICON_PNG.into_response();
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
    resp
}
