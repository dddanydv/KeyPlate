mod preview;
mod print_cmd;
mod scan_cmd;
mod settings_cmd;
mod spooler_cmd;
mod state;

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use keyplate_color::{IccProfileInfo, discover_system_profiles};
use keyplate_core::{JobHistory, KeyplateConfig};
use keyplate_net::{
    DiscoveredPrinter, PrinterTelemetry, discover_printers,
    snmp::fetch_printer_telemetry_with_oids,
};

struct PendingOpenFile(Mutex<Option<String>>);
fn extract_supported_file<'a>(args: impl IntoIterator<Item = &'a str>) -> Option<String> {
    const EXTS: &[&str] = &["pdf", "png", "jpg", "jpeg", "tif", "tiff", "webp", "bmp"];
    for arg in args {
        if arg.starts_with('-') {
            continue;
        }
        let p = Path::new(arg);
        if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| EXTS.iter().any(|x| ext.eq_ignore_ascii_case(x)))
        {
            return Some(p.display().to_string());
        }
    }
    None
}

fn detect_cli_open_file() -> Option<String> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    extract_supported_file(raw.iter().map(String::as_str))
}

#[cfg(not(target_os = "android"))]
fn dispatch_open_file(app: &tauri::AppHandle, path: String) {
    use tauri::{Emitter, Manager};
    if let Some(pending) = app.try_state::<PendingOpenFile>()
        && let Ok(mut guard) = pending.0.lock()
    {
        *guard = Some(path.clone());
    }
    let _ = app.emit("keyplate://open-file", path);
    if let Some(win) = app.get_webview_window("main") {
        #[cfg(desktop)]
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn drain_shared_inbox_file(path: &Path) -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let _ = std::fs::remove_file(path);
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| Path::new(p).is_file())
        .collect()
}

#[tauri::command]
fn take_pending_open_file(pending: tauri::State<'_, PendingOpenFile>) -> Option<String> {
    pending.0.lock().ok().and_then(|mut g| g.take())
}

#[tauri::command]
fn take_pending_shared_files(
    app: tauri::AppHandle,
    pending: tauri::State<'_, PendingOpenFile>,
) -> Vec<String> {
    use tauri::Manager;

    let mut out = Vec::new();
    if let Some(p) = pending.0.lock().ok().and_then(|mut g| g.take()) {
        out.push(p);
    }

    let mut dirs = Vec::new();
    if let Ok(d) = app.path().app_data_dir() {
        dirs.push(d);
    }
    if let Ok(d) = app.path().app_config_dir()
        && !dirs.contains(&d)
    {
        dirs.push(d);
    }
    let dd = state::data_dir();
    if !dirs.contains(&dd) {
        dirs.push(dd);
    }

    for dir in dirs {
        let queue_file = dir.join("pending-shared-files.json");
        if queue_file.exists() {
            for f in drain_shared_inbox_file(&queue_file) {
                if !out.contains(&f) {
                    out.push(f);
                }
            }
        }
    }
    out
}

#[tauri::command]
fn request_notification_permission(app: tauri::AppHandle) -> Result<String, String> {
    use tauri::plugin::PermissionState;
    use tauri_plugin_notification::NotificationExt;

    let current = app
        .notification()
        .permission_state()
        .map_err(|e| e.to_string())?;
    let final_state = if matches!(current, PermissionState::Granted) {
        current
    } else {
        app.notification()
            .request_permission()
            .map_err(|e| e.to_string())?
    };

    let label = match final_state {
        PermissionState::Granted => "granted",
        PermissionState::Denied => "denied",
        _ => "prompt",
    };
    Ok(label.to_string())
}

#[tauri::command]
fn send_local_notification(
    app: tauri::AppHandle,
    title: String,
    body: String,
) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;

    let clean_title = title.trim();
    if clean_title.is_empty() {
        return Ok(());
    }
    let mut builder = app.notification().builder().title(clean_title);
    let clean_body = body.trim();
    if !clean_body.is_empty() {
        builder = builder.body(clean_body);
    }
    builder.show().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_config() -> KeyplateConfig {
    state::load_or_create_config()
}

#[tauri::command]
async fn get_printer_status(
    ip: String,
    community: String,
    model_profile: Option<String>,
) -> Result<PrinterTelemetry, String> {
    let sp = state::load_or_create_config().spooler;

    // Su Android instrada subito via proxy SNMP dello Spooler LAN (evita os error 1 e attese UDP)
    #[cfg(target_os = "android")]
    if sp.enabled
        && let Ok(proxied) = spooler_cmd::proxy_snmp_via_spooler(&ip, &community).await
    {
        return Ok(proxied);
    }

    let extra_dir = state::data_dir().join("profiles/printers");
    let catalog = keyplate_core::catalog::load_merged_catalog(Some(&extra_dir));
    let custom_oids = model_profile
        .as_deref()
        .and_then(|id| catalog.iter().find(|spec| spec.id == id))
        .and_then(|spec| spec.snmp_counter_oids());

    match fetch_printer_telemetry_with_oids(&ip, &community, Duration::from_secs(3), custom_oids.as_ref()).await {
        Ok(tel) => Ok(tel),
        Err(direct_err) => {
            #[cfg(not(target_os = "android"))]
            if sp.enabled
                && let Ok(proxied) = spooler_cmd::proxy_snmp_via_spooler(&ip, &community).await
            {
                return Ok(proxied);
            }
            let msg = direct_err.to_string();
            #[cfg(target_os = "android")]
            if msg.contains("os error 1")
                || msg.to_ascii_lowercase().contains("operation not permitted")
            {
                return Err(
                    "SNMP UDP diretto limitato su Android (os error 1): abilita lo Spooler LAN in Impostazioni per leggere la telemetria via proxy."
                        .to_string(),
                );
            }
            Err(msg)
        }
    }
}

#[tauri::command]
async fn discover_lan_printers(community: String) -> Result<Vec<DiscoveredPrinter>, String> {
    let sp = state::load_or_create_config().spooler;

    #[cfg(target_os = "android")]
    if sp.enabled
        && let Ok(found) = spooler_cmd::proxy_discover_via_spooler(None, &community).await
    {
        return Ok(found);
    }

    match discover_printers(None, &community).await {
        Ok(list) => Ok(list),
        Err(direct_err) => {
            #[cfg(not(target_os = "android"))]
            if sp.enabled
                && let Ok(found) = spooler_cmd::proxy_discover_via_spooler(None, &community).await
            {
                return Ok(found);
            }
            Err(direct_err.to_string())
        }
    }
}

#[tauri::command]
fn list_icc_profiles() -> Vec<IccProfileInfo> {
    let mut dirs: Vec<std::path::PathBuf> = state::resource_roots()
        .into_iter()
        .map(|r| r.join("profiles"))
        .collect();
    dirs.push(state::data_dir().join("profiles"));
    discover_system_profiles(&dirs)
}

#[tauri::command]
fn get_job_history() -> JobHistory {
    JobHistory::load_or_empty(&state::history_file_path()).unwrap_or_default()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_str(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn sniff_file_extension(bytes: &[u8], bucket: Option<&str>) -> &'static str {
    if matches!(bucket, Some("ppd")) {
        return "ppd";
    }
    if bytes.starts_with(b"%PDF-") {
        return "pdf";
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return "png";
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return "jpg";
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "webp";
    }
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        return "tif";
    }
    if bytes.starts_with(b"BM") {
        return "bmp";
    }
    if bytes.starts_with(b"*PPD-Adobe") {
        return "ppd";
    }
    "bin"
}

fn extract_import_filename(raw: &str, bucket: Option<&str>, bytes: &[u8]) -> String {
    let decoded = percent_decode_str(raw);
    let without_query = decoded.split(['?', '#']).next().unwrap_or(&decoded);
    let segment = without_query
        .rsplit(['/', '\\', ':'])
        .next()
        .unwrap_or("")
        .trim();

    let clean: String = segment
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim().trim_matches('.').to_string();

    let detected_ext = sniff_file_extension(bytes, bucket);
    let has_known_ext = Path::new(&clean)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "ppd" | "pdf" | "png" | "jpg" | "jpeg" | "tif" | "tiff" | "webp" | "bmp"
            )
        });

    if clean.is_empty() || clean.chars().all(|c| c.is_ascii_digit()) {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("documento_{ts}.{detected_ext}")
    } else if !has_known_ext {
        format!("{clean}.{detected_ext}")
    } else {
        clean
    }
}

#[tauri::command]
fn import_picked_file(
    app: tauri::AppHandle,
    source: tauri_plugin_fs::FilePath,
    bucket: Option<String>,
) -> Result<String, String> {
    use std::io::Read;
    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

    if let FilePath::Path(ref p) = source
        && p.exists()
    {
        return Ok(p.display().to_string());
    }

    let raw_str = match &source {
        FilePath::Path(p) => p.to_string_lossy().into_owned(),
        FilePath::Url(u) => u.as_str().to_string(),
    };

    let mut opts = OpenOptions::new();
    opts.read(true);
    let mut reader = app
        .fs()
        .open(source, opts)
        .map_err(|e| format!("impossibile leggere il file selezionato: {e}"))?;

    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("errore lettura file: {e}"))?;

    let folder = match bucket.as_deref() {
        Some("ppd") => "imported-ppds",
        _ => "imported-files",
    };
    let dest_dir = state::data_dir().join(folder);
    std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;

    let filename = extract_import_filename(&raw_str, bucket.as_deref(), &bytes);
    let dest_path = dest_dir.join(filename);
    std::fs::write(&dest_path, &bytes)
        .map_err(|e| format!("impossibile salvare la copia locale: {e}"))?;

    Ok(dest_path.display().to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_file = detect_cli_open_file();

    #[cfg_attr(not(desktop), allow(unused_mut))]
    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
                use tauri::Manager;
                if let Some(path) = extract_supported_file(args.iter().skip(1).map(String::as_str)) {
                    dispatch_open_file(app, path);
                } else if let Some(win) = app.get_webview_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }))
            .plugin(tauri_plugin_updater::Builder::new().build());
    }

    let app = builder
        .manage(PendingOpenFile(Mutex::new(initial_file)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            use tauri::Manager;
            let cfg_dir = app.path().app_config_dir().ok();
            let res_dir = app.path().resource_dir().ok();
            state::init_app_paths(cfg_dir, res_dir.clone());
            if let Some(res) = res_dir {
                keyplate_doc::set_pdfium_resource_dir(res);
            }
            #[cfg(target_os = "windows")]
            apply_native_windows_icon(app);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            take_pending_open_file,
            take_pending_shared_files,
            import_picked_file,
            request_notification_permission,
            send_local_notification,
            get_config,
            get_printer_status,
            discover_lan_printers,
            list_icc_profiles,
            get_job_history,
            print_cmd::inspect_print_file,
            print_cmd::get_ppd_options,
            print_cmd::validate_ppd_options,
            print_cmd::render_softproof,
            print_cmd::execute_print_job,
            print_cmd::list_print_presets,
            print_cmd::save_print_preset,
            print_cmd::delete_print_preset,
            print_cmd::get_media_aliases,
            print_cmd::save_media_aliases,
            print_cmd::get_custom_papers,
            print_cmd::save_custom_paper,
            print_cmd::delete_custom_paper,
            print_cmd::get_installed_accessories,
            print_cmd::save_installed_accessories,
            print_cmd::get_duplex_calibration,
            print_cmd::save_duplex_calibration,
            print_cmd::print_duplex_calibration_sheet,
            scan_cmd::probe_wsd_scanner,
            scan_cmd::get_scan_session,
            scan_cmd::acquire_scan_pages,
            scan_cmd::rotate_scan_page,
            scan_cmd::reorder_scan_page,
            scan_cmd::delete_scan_page,
            scan_cmd::clear_scan_session,
            scan_cmd::export_scan_session,
            settings_cmd::save_printer_profile,
            settings_cmd::delete_printer_profile,
            settings_cmd::set_default_printer,
            settings_cmd::test_printer_connection,
            settings_cmd::discover_printers_in_subnet,
            settings_cmd::inspect_ppd_meta,
            settings_cmd::list_printer_catalog,
            settings_cmd::get_app_diagnostics,
            settings_cmd::get_virtual_ipp_host_info,
            settings_cmd::install_virtual_ipp_printer,
            settings_cmd::download_and_install_update,
            settings_cmd::clear_job_history,
            spooler_cmd::get_spooler_config,
            spooler_cmd::save_spooler_config,
            spooler_cmd::spooler_health,
            spooler_cmd::discover_lan_spoolers,
            spooler_cmd::spooler_check_update,
            spooler_cmd::spooler_apply_update,
            spooler_cmd::spooler_list_jobs,
            spooler_cmd::spooler_upload_files,
            spooler_cmd::spooler_download_source,
            spooler_cmd::spooler_print_job,
            spooler_cmd::spooler_batch_print,
            spooler_cmd::spooler_hold_job,
            spooler_cmd::spooler_delete_job,
            spooler_cmd::spooler_clear_printed,
            spooler_cmd::spooler_auth_me,
            spooler_cmd::spooler_auth_bootstrap,
            spooler_cmd::spooler_auth_login,
            spooler_cmd::spooler_auth_logout,
            spooler_cmd::spooler_auth_register,
            spooler_cmd::spooler_update_avatar,
            spooler_cmd::spooler_update_profile,
            spooler_cmd::spooler_change_password,
            spooler_cmd::spooler_reset_user_password,
            spooler_cmd::spooler_list_users,
            spooler_cmd::spooler_create_user,
            spooler_cmd::spooler_approve_user,
            spooler_cmd::spooler_update_user_role,
            spooler_cmd::spooler_delete_user,
            spooler_cmd::spooler_rotate_api_key,
            spooler_cmd::spooler_get_accounting,
            spooler_cmd::spooler_export_accounting_csv,
        ])
        .build(tauri::generate_context!())
        .expect("errore build Keyplate UI");

    app.run(|app_handle, event| {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let tauri::RunEvent::Opened { urls } = &event {
            for url in urls {
                if let Ok(path_buf) = url.to_file_path() {
                    let s = path_buf.display().to_string();
                    if extract_supported_file(std::iter::once(s.as_str())).is_some() {
                        dispatch_open_file(app_handle, s);
                        break;
                    }
                }
            }
        }
        let _ = (app_handle, event);
    });
}

#[cfg(target_os = "windows")]
fn apply_native_windows_icon(app: &tauri::App) {
    use tauri::Manager;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> *mut core::ffi::c_void;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn LoadImageW(
            h_inst: *mut core::ffi::c_void,
            name: *const u16,
            r#type: u32,
            cx: i32,
            cy: i32,
            fu_load: u32,
        ) -> *mut core::ffi::c_void;
        fn SendMessageW(
            h_wnd: *mut core::ffi::c_void,
            msg: u32,
            w_param: usize,
            l_param: isize,
        ) -> isize;
    }

    const IMAGE_ICON: u32 = 1;
    const LR_SHARED: u32 = 0x0000_8000;
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;
    const SM_CXICON: i32 = 11;
    const SM_CYICON: i32 = 12;
    const SM_CXSMICON: i32 = 49;
    const SM_CYSMICON: i32 = 50;
    const IDI_APP_ICON: *const u16 = 32512usize as *const u16;

    unsafe {
        let hinst = GetModuleHandleW(core::ptr::null());
        let big = LoadImageW(
            hinst,
            IDI_APP_ICON,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_SHARED,
        );
        let small = LoadImageW(
            hinst,
            IDI_APP_ICON,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        );

        for window in app.webview_windows().values() {
            if let Ok(hwnd) = window.hwnd() {
                if !big.is_null() {
                    SendMessageW(hwnd.0, WM_SETICON, ICON_BIG, big as isize);
                }
                if !small.is_null() {
                    SendMessageW(hwnd.0, WM_SETICON, ICON_SMALL, small as isize);
                }
            }
        }
    }
}
