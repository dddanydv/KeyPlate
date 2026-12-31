use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use keyplate_core::{KeyplateConfig, PrinterProfile};

static APP_CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();
static APP_RESOURCE_DIR: OnceLock<PathBuf> = OnceLock::new();

const EMBEDDED_C224E_PPD: &[u8] = include_bytes!("../../../../tests/fixtures/bizhub-c224e.ppd");

pub fn ensure_starter_ppd() {
    let target = data_dir().join("tests/fixtures/bizhub-c224e.ppd");
    if !target.exists() {
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&target, EMBEDDED_C224E_PPD);
    }
}

pub fn init_app_paths(config_dir: Option<PathBuf>, resource_dir: Option<PathBuf>) {
    if let Some(dir) = config_dir {
        let _ = APP_CONFIG_DIR.set(dir);
    }
    if let Some(dir) = resource_dir {
        let _ = APP_RESOURCE_DIR.set(dir);
    }
    ensure_starter_ppd();
}

/// Restituisce la root del repository solo quando siamo in ambiente di sviluppo.
fn dev_workspace_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    for ancestor in cwd.ancestors() {
        if ancestor.join("Cargo.toml").exists()
            && ancestor.join("tests/fixtures/bizhub-c224e.ppd").exists()
        {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

/// Cartella scrivibile per configurazione (`keyplate.toml`) e storico (`keyplate-history.toml`).
pub fn data_dir() -> PathBuf {
    if let Some(ws) = dev_workspace_root() {
        return ws;
    }
    if let Some(dir) = APP_CONFIG_DIR.get() {
        let _ = std::fs::create_dir_all(dir);
        return dir.clone();
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Cartelle di ricerca per risorse in sola lettura (PPD, profili ICC, librerie).
pub fn resource_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(ws) = dev_workspace_root() {
        roots.push(ws);
    }
    if let Some(res) = APP_RESOURCE_DIR.get() {
        roots.push(res.clone());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        roots.push(dir.to_path_buf());
        roots.push(dir.join("resources"));
    }
    if let Some(cfg) = APP_CONFIG_DIR.get() {
        roots.push(cfg.clone());
    }
    roots
}

pub fn resolve_workspace_root() -> PathBuf {
    data_dir()
}

pub fn resolve_path(raw: &str) -> PathBuf {
    let p = PathBuf::from(raw);
    if p.is_absolute() && p.exists() {
        return p;
    }
    if p.exists() {
        return p;
    }
    for root in resource_roots() {
        let candidate = root.join(&p);
        if candidate.exists() {
            return candidate;
        }
    }
    // Fallback per nome file (es. PPD starter spostato nel bundle)
    if let Some(name) = p.file_name() {
        for root in resource_roots() {
            for sub in [
                PathBuf::from(name),
                PathBuf::from("tests/fixtures").join(name),
                PathBuf::from("profiles/printers/konica-minolta").join(name),
            ] {
                let candidate = root.join(sub);
                if candidate.exists() {
                    return candidate;
                }
            }
        }
    }
    p
}

pub fn config_file_path() -> PathBuf {
    data_dir().join("keyplate.toml")
}

pub fn history_file_path() -> PathBuf {
    data_dir().join("keyplate-history.toml")
}

pub fn save_config(cfg: &KeyplateConfig) -> Result<(), String> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    cfg.save(&path).map_err(|e| e.to_string())
}

pub fn load_or_create_config() -> KeyplateConfig {
    let cfg_path = config_file_path();
    let mut cfg =
        KeyplateConfig::load(&cfg_path).unwrap_or_else(|_| KeyplateConfig::bizhub_c224e_starter());

    for p in &mut cfg.printers {
        if p.ppd_path.is_relative() || !p.ppd_path.exists() {
            let resolved = resolve_path(&p.ppd_path.to_string_lossy());
            if resolved.exists() {
                p.ppd_path = resolved;
            }
        }
    }
    cfg
}

pub fn find_printer(
    cfg: &KeyplateConfig,
    printer_id: Option<&str>,
) -> Result<PrinterProfile, String> {
    let target = printer_id.unwrap_or(&cfg.default_printer);
    cfg.printers
        .iter()
        .find(|p| p.id == target)
        .cloned()
        .ok_or_else(|| format!("stampante '{target}' non trovata nella configurazione"))
}

pub fn existing_path_or_none(raw: Option<&str>) -> Option<PathBuf> {
    let s = raw?.trim();
    if s.is_empty() {
        return None;
    }
    let p = resolve_path(s);
    Path::new(&p).exists().then_some(p)
}
