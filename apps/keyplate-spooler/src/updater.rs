use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tracing::info;

const GITHUB_LATEST_URL: &str = "https://api.github.com/repos/dddanydv/KeyPlate/releases/latest";
const MIN_BINARY_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct SpoolerUpdateStatus {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: Option<String>,
    pub release_notes: Option<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: u64,
    pub target_platform: String,
    pub exe_path: String,
    pub can_self_update: bool,
    pub cannot_update_reason: Option<String>,
    pub is_admin: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpoolerUpdateApplyResult {
    pub ok: bool,
    pub previous_version: String,
    pub updated_to: String,
    pub asset_name: String,
    pub restarting: bool,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: Option<String>,
    html_url: Option<String>,
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn target_platform_label() -> String {
    #[cfg(all(target_os = "linux", target_env = "musl"))]
    {
        format!("linux-{}-musl", std::env::consts::ARCH)
    }
    #[cfg(not(all(target_os = "linux", target_env = "musl")))]
    {
        format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
    }
}

pub fn expected_asset_candidates() -> Vec<&'static str> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "musl"))]
    {
        vec!["keyplate-spooler-linux-x64-musl", "keyplate-spooler-linux-x64"]
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64", not(target_env = "musl")))]
    {
        vec!["keyplate-spooler-linux-x64", "keyplate-spooler-linux-x64-musl"]
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        vec!["keyplate-spooler-linux-arm64-musl", "keyplate-spooler-linux-arm64"]
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        vec!["keyplate-spooler-macos-arm64"]
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        vec!["keyplate-spooler-macos-x64", "keyplate-spooler-macos-arm64"]
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        vec!["keyplate-spooler-windows-x64.exe"]
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        vec![
            "keyplate-spooler-windows-arm64.exe",
            "keyplate-spooler-windows-x64.exe",
        ]
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
    )))]
    {
        vec![]
    }
}

pub fn compare_semver(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| -> [u32; 3] {
        let clean = s.trim().trim_start_matches(['v', 'V']);
        let main = clean.split(['-', '+']).next().unwrap_or(clean);
        let mut out = [0u32; 3];
        for (idx, part) in main.split('.').take(3).enumerate() {
            out[idx] = part.parse::<u32>().unwrap_or(0);
        }
        out
    };
    parse(a).cmp(&parse(b))
}

fn build_http_client(timeout_secs: u64) -> Result<Client> {
    Client::builder()
        .user_agent(format!("Keyplate-Spooler/{}", current_version()))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .context("impossibile creare client HTTP per updater")
}

fn check_exe_writable(exe_path: &Path) -> Result<(), String> {
    let Some(dir) = exe_path.parent() else {
        return Err("cartella dell'eseguibile non determinabile".to_string());
    };
    let probe = dir.join(format!(".keyplate-update-probe-{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(format!(
            "Permessi insufficienti in {} ({e}). Rendi scrivibile il binario dall'utente del servizio oppure esegui `keyplate-spooler --self-update` con sudo.",
            dir.display()
        )),
    }
}

fn validate_binary_header(bytes: &[u8]) -> Result<()> {
    if bytes.len() < MIN_BINARY_BYTES {
        bail!(
            "binario scaricato troppo piccolo ({} byte): file corrotto o incompleto",
            bytes.len()
        );
    }

    #[cfg(target_os = "linux")]
    if !bytes.starts_with(b"\x7fELF") {
        bail!("il file scaricato non e' un eseguibile Linux ELF valido");
    }

    #[cfg(target_os = "windows")]
    if !bytes.starts_with(b"MZ") {
        bail!("il file scaricato non e' un eseguibile Windows PE valido");
    }

    #[cfg(target_os = "macos")]
    {
        let valid_macho = bytes.starts_with(&[0xCF, 0xFA, 0xED, 0xFE])
            || bytes.starts_with(&[0xFE, 0xED, 0xFA, 0xCF])
            || bytes.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]);
        if !valid_macho {
            bail!("il file scaricato non e' un eseguibile macOS Mach-O valido");
        }
    }

    Ok(())
}

pub async fn check_update(is_admin: bool) -> Result<SpoolerUpdateStatus> {
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("keyplate-spooler"));
    let writable_res = check_exe_writable(&exe_path);

    let client = build_http_client(12)?;
    let resp = client
        .get(GITHUB_LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("impossibile contattare GitHub Releases")?;

    if resp.status().as_u16() == 404 {
        return Ok(SpoolerUpdateStatus {
            current_version: current_version().to_string(),
            latest_version: None,
            update_available: false,
            release_url: Some("https://github.com/dddanydv/KeyPlate/releases".to_string()),
            release_notes: None,
            asset_name: None,
            asset_url: None,
            asset_size: 0,
            target_platform: target_platform_label(),
            exe_path: exe_path.display().to_string(),
            can_self_update: writable_res.is_ok(),
            cannot_update_reason: writable_res.err(),
            is_admin,
        });
    }

    if !resp.status().is_success() {
        bail!("GitHub Releases API HTTP {}", resp.status());
    }

    let raw_json = resp
        .text()
        .await
        .context("errore lettura risposta GitHub Releases")?;
    let rel: GhRelease =
        serde_json::from_str(&raw_json).context("JSON GitHub Releases non valido")?;

    let latest = rel.tag_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let update_available = latest
        .as_deref()
        .is_some_and(|tag| compare_semver(tag, current_version()).is_gt());

    let candidates = expected_asset_candidates();
    let matched = candidates
        .iter()
        .find_map(|want| rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case(want)));

    let (can_self_update, cannot_update_reason) = match (&writable_res, matched) {
        (Err(reason), _) => (false, Some(reason.clone())),
        (Ok(()), None) => (
            false,
            Some(format!(
                "Nessun binario spooler compatibile con {} trovato nella release.",
                target_platform_label()
            )),
        ),
        (Ok(()), Some(_)) => (true, None),
    };

    Ok(SpoolerUpdateStatus {
        current_version: current_version().to_string(),
        latest_version: latest,
        update_available,
        release_url: rel.html_url,
        release_notes: rel.body,
        asset_name: matched.map(|a| a.name.clone()),
        asset_url: matched.map(|a| a.browser_download_url.clone()),
        asset_size: matched.map_or(0, |a| a.size),
        target_platform: target_platform_label(),
        exe_path: exe_path.display().to_string(),
        can_self_update,
        cannot_update_reason,
        is_admin,
    })
}

pub async fn download_and_replace_binary(
    force: bool,
) -> Result<(SpoolerUpdateApplyResult, PathBuf)> {
    let status = check_update(true).await?;
    let latest = status
        .latest_version
        .clone()
        .ok_or_else(|| anyhow::anyhow!("nessuna release disponibile su GitHub"))?;

    if !force && !status.update_available {
        bail!("keyplate-spooler e' gia aggiornato alla versione {}", status.current_version);
    }

    if let Some(reason) = status.cannot_update_reason {
        bail!("{reason}");
    }

    let asset_url = status
        .asset_url
        .ok_or_else(|| anyhow::anyhow!("URL binario aggiornamento mancante"))?;
    let asset_name = status
        .asset_name
        .unwrap_or_else(|| "keyplate-spooler".to_string());
    let exe_path = std::env::current_exe().context("impossibile determinare current_exe")?;
    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("cartella eseguibile non valida"))?;

    info!(version = %latest, asset = %asset_name, "Download aggiornamento keyplate-spooler...");
    let client = build_http_client(180)?;
    let resp = client
        .get(&asset_url)
        .send()
        .await
        .context("errore download binario aggiornamento")?;
    if !resp.status().is_success() {
        bail!("download aggiornamento fallito: HTTP {}", resp.status());
    }
    let bytes = resp
        .bytes()
        .await
        .context("errore lettura byte binario aggiornamento")?;
    validate_binary_header(&bytes)?;

    let file_name = exe_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("keyplate-spooler");
    let staging = exe_dir.join(format!(".{file_name}.new-{}", std::process::id()));
    let backup = exe_dir.join(format!("{file_name}.bak"));

    std::fs::write(&staging, &bytes)
        .with_context(|| format!("impossibile scrivere {}", staging.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&staging)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&staging, perms)?;
        let _ = std::fs::copy(&exe_path, &backup);
        std::fs::rename(&staging, &exe_path).with_context(|| {
            let _ = std::fs::remove_file(&staging);
            format!("sostituzione atomica fallita verso {}", exe_path.display())
        })?;
    }

    #[cfg(windows)]
    {
        let _ = std::fs::remove_file(&backup);
        std::fs::rename(&exe_path, &backup)
            .with_context(|| format!("impossibile spostare vecchio eseguibile in {}", backup.display()))?;
        if let Err(e) = std::fs::rename(&staging, &exe_path) {
            let _ = std::fs::rename(&backup, &exe_path);
            let _ = std::fs::remove_file(&staging);
            bail!("sostituzione binario Windows fallita: {e}");
        }
    }

    info!(version = %latest, exe = %exe_path.display(), "Binario keyplate-spooler aggiornato");
    let res = SpoolerUpdateApplyResult {
        ok: true,
        previous_version: status.current_version,
        updated_to: latest.clone(),
        asset_name,
        restarting: true,
        message: format!("Spooler aggiornato a {latest}. Riavvio in corso..."),
    };
    Ok((res, exe_path))
}

pub fn spawn_clean_restart(exe_path: PathBuf) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(650));

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let err = std::process::Command::new(&exe_path).args(&args).exec();
            tracing::error!(error = %err, "exec() fallito durante il riavvio; uscita pulita per systemd");
            std::process::exit(0);
        }

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut cmd = std::process::Command::new("cmd.exe");
            let mut full = format!(
                "ping 127.0.0.1 -n 2 >NUL && start \"\" /B \"{}\"",
                exe_path.display()
            );
            for a in &args {
                full.push_str(&format!(" \"{}\"", a.replace('"', "\\\"")));
            }
            cmd.creation_flags(0x0800_0000).args(["/C", &full]);
            let _ = cmd.spawn();
            std::process::exit(0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn compares_semver_tags_correctly() {
        assert_eq!(compare_semver("v1.1.1", "1.1.0"), Ordering::Greater);
        assert_eq!(compare_semver("1.2.0", "v1.1.9"), Ordering::Greater);
        assert_eq!(compare_semver("v1.1.0", "1.1.0"), Ordering::Equal);
        assert_eq!(compare_semver("1.0.9", "1.1.0"), Ordering::Less);
    }

    #[test]
    fn rejects_tiny_or_invalid_binaries() {
        assert!(validate_binary_header(b"tiny").is_err());
        let bad = vec![0u8; MIN_BINARY_BYTES + 16];
        assert!(validate_binary_header(&bad).is_err());
    }

    #[tokio::test]
    async fn spooler_http_client_supports_https_scheme() {
        let client = build_http_client(1).expect("build client");
        let err = client
            .get("https://127.0.0.1:1/")
            .send()
            .await
            .expect_err("loopback port 1 deve fallire");
        let mut chain = err.to_string();
        let mut src = std::error::Error::source(&err);
        while let Some(s) = src {
            chain.push_str(" | ");
            chain.push_str(&s.to_string());
            src = s.source();
        }
        assert!(
            !chain.to_ascii_lowercase().contains("scheme is not http"),
            "Backend TLS mancante in keyplate-spooler: {chain}"
        );
    }
}